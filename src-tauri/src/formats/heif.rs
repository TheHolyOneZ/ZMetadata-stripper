use anyhow::{bail, Result};

use super::exif::{self, Container};
use super::image::xmp_fields;
use crate::types::{MetadataField, StripOptions};

pub const HEIF_BRANDS: &[&[u8; 4]] = &[
    b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"hevm", b"hevs", b"mif1", b"msf1",
    b"miaf", b"avif", b"avis", b"avio", b"MiHE", b"MiHB",
];

fn be(b: &[u8], o: usize, n: usize) -> Result<u64> {
    let s = b
        .get(o..o + n)
        .ok_or_else(|| anyhow::anyhow!("HEIF box runs past the end"))?;
    Ok(s.iter().fold(0u64, |acc, x| (acc << 8) | *x as u64))
}

#[derive(Clone, Copy)]
struct BoxRef {
    kind: [u8; 4],
    body: usize,
    end: usize,
}

fn boxes(b: &[u8], from: usize, to: usize) -> Result<Vec<BoxRef>> {
    let mut out = Vec::new();
    let mut p = from;
    while p + 8 <= to {
        let size32 = be(b, p, 4)? as usize;
        let kind: [u8; 4] = b[p + 4..p + 8].try_into().unwrap();
        let (hdr, size) = match size32 {
            1 => (16, be(b, p + 8, 8)? as usize),
            0 => (8, to - p),
            s => (8, s),
        };
        if size < hdr || p + size > to {
            bail!("HEIF box size is invalid");
        }
        out.push(BoxRef {
            kind,
            body: p + hdr,
            end: p + size,
        });
        p += size;
    }
    Ok(out)
}

pub fn brand_is_heif(major: &[u8], compat: &[u8]) -> bool {
    let is = |x: &[u8]| HEIF_BRANDS.iter().any(|b| &b[..] == x);
    is(major) || compat.chunks(4).filter(|c| c.len() == 4).any(is)
}

pub fn brand_is_avif(major: &[u8], compat: &[u8]) -> bool {
    let avif = |x: &[u8]| x == b"avif" || x == b"avis";
    avif(major) || compat.chunks(4).filter(|c| c.len() == 4).any(avif)
}

struct Item {
    id: u32,
    kind: [u8; 4],
    content_type: String,
}

struct Location {
    id: u32,
    method: u8,
    base: u64,
    extents: Vec<(u64, u64)>,
}

fn cstr(b: &[u8], p: usize, end: usize) -> (String, usize) {
    let stop = b[p..end]
        .iter()
        .position(|&x| x == 0)
        .map(|i| p + i)
        .unwrap_or(end);
    (
        String::from_utf8_lossy(&b[p..stop]).to_string(),
        (stop + 1).min(end),
    )
}

fn parse_iinf(b: &[u8], bx: BoxRef) -> Result<Vec<Item>> {
    let version = b[bx.body];
    let mut p = bx.body + 4;
    p += if version == 0 { 2 } else { 4 };
    let mut items = Vec::new();
    for infe in boxes(b, p, bx.end)? {
        if &infe.kind != b"infe" {
            continue;
        }
        let v = b[infe.body];
        let mut q = infe.body + 4;
        if v >= 2 {
            let id = if v == 2 {
                be(b, q, 2)? as u32
            } else {
                be(b, q, 4)? as u32
            };
            q += if v == 2 { 2 } else { 4 };
            q += 2;
            let kind: [u8; 4] = b
                .get(q..q + 4)
                .ok_or_else(|| anyhow::anyhow!("infe too short"))?
                .try_into()
                .unwrap();
            q += 4;
            let (_, after_name) = cstr(b, q, infe.end);
            let content_type = if &kind == b"mime" {
                cstr(b, after_name, infe.end).0
            } else {
                String::new()
            };
            items.push(Item {
                id,
                kind,
                content_type,
            });
        } else {
            let id = be(b, q, 2)? as u32;
            q += 4;
            let (_, after_name) = cstr(b, q, infe.end);
            let content_type = cstr(b, after_name, infe.end).0;
            items.push(Item {
                id,
                kind: *b"mime",
                content_type,
            });
        }
    }
    Ok(items)
}

fn parse_iloc(b: &[u8], bx: BoxRef) -> Result<Vec<Location>> {
    let version = b[bx.body];
    let mut p = bx.body + 4;
    let s1 = be(b, p, 1)? as u8;
    let s2 = be(b, p + 1, 1)? as u8;
    p += 2;
    let (off_sz, len_sz, base_sz) = ((s1 >> 4) as usize, (s1 & 0xF) as usize, (s2 >> 4) as usize);
    let idx_sz = if version >= 1 { (s2 & 0xF) as usize } else { 0 };
    let count = if version < 2 {
        let c = be(b, p, 2)?;
        p += 2;
        c
    } else {
        let c = be(b, p, 4)?;
        p += 4;
        c
    };
    let mut out = Vec::new();
    for _ in 0..count {
        let id = if version < 2 {
            let v = be(b, p, 2)?;
            p += 2;
            v
        } else {
            let v = be(b, p, 4)?;
            p += 4;
            v
        } as u32;
        let method = if version >= 1 {
            let m = be(b, p, 2)? as u8 & 0xF;
            p += 2;
            m
        } else {
            0
        };
        p += 2;
        let base = be(b, p, base_sz)?;
        p += base_sz;
        let n = be(b, p, 2)?;
        p += 2;
        let mut extents = Vec::new();
        for _ in 0..n {
            p += idx_sz;
            let off = be(b, p, off_sz)?;
            p += off_sz;
            let len = be(b, p, len_sz)?;
            p += len_sz;
            extents.push((off, len));
        }
        out.push(Location {
            id,
            method,
            base,
            extents,
        });
    }
    Ok(out)
}

struct MetaItems {
    exif: Vec<Vec<(usize, usize)>>,
    xmp: Vec<Vec<(usize, usize)>>,
}

fn find_items(b: &[u8]) -> Result<MetaItems> {
    let top = boxes(b, 0, b.len())?;
    let meta = top
        .iter()
        .find(|x| &x.kind == b"meta")
        .ok_or_else(|| anyhow::anyhow!("No meta box"))?;
    let children = boxes(b, meta.body + 4, meta.end)?;
    let iinf = children.iter().find(|x| &x.kind == b"iinf").copied();
    let iloc = children.iter().find(|x| &x.kind == b"iloc").copied();
    let idat = children.iter().find(|x| &x.kind == b"idat").copied();
    let (Some(iinf), Some(iloc)) = (iinf, iloc) else {
        return Ok(MetaItems {
            exif: vec![],
            xmp: vec![],
        });
    };
    let items = parse_iinf(b, iinf)?;
    let locs = parse_iloc(b, iloc)?;

    let ranges = |id: u32| -> Result<Vec<(usize, usize)>> {
        let loc = locs
            .iter()
            .find(|l| l.id == id)
            .ok_or_else(|| anyhow::anyhow!("Item has no location"))?;
        let origin = match loc.method {
            0 => 0u64,
            1 => idat
                .map(|d| d.body as u64)
                .ok_or_else(|| anyhow::anyhow!("Item points into a missing idat"))?,
            _ => bail!("This HEIF item layout is not supported"),
        };
        let mut out = Vec::new();
        for (off, len) in &loc.extents {
            if *len == 0 {
                bail!("HEIF item with open length is not supported");
            }
            let s = (origin + loc.base + off) as usize;
            let e = s + *len as usize;
            if e > b.len() {
                bail!("HEIF item runs past the end of the file");
            }
            out.push((s, e));
        }
        Ok(out)
    };

    let mut exif_items = Vec::new();
    let mut xmp_items = Vec::new();
    for it in &items {
        if &it.kind == b"Exif" {
            exif_items.push(ranges(it.id)?);
        } else if &it.kind == b"mime"
            && (it.content_type.contains("rdf+xml") || it.content_type.contains("xmp"))
        {
            xmp_items.push(ranges(it.id)?);
        }
    }
    Ok(MetaItems {
        exif: exif_items,
        xmp: xmp_items,
    })
}

fn gather(b: &[u8], r: &[(usize, usize)]) -> Vec<u8> {
    r.iter()
        .flat_map(|(s, e)| b[*s..*e].iter().copied())
        .collect()
}

fn scatter(b: &mut [u8], r: &[(usize, usize)], data: &[u8]) {
    let mut p = 0;
    for (s, e) in r {
        let n = e - s;
        b[*s..*e].copy_from_slice(&data[p..p + n]);
        p += n;
    }
}

fn tiff_start(payload: &[u8]) -> Option<usize> {
    let off = u32::from_be_bytes(payload.get(0..4)?.try_into().ok()?) as usize;
    let s = 4 + off;
    if payload.get(s..s + 2).map(|h| h == b"II" || h == b"MM") == Some(true) {
        return Some(s);
    }
    payload
        .windows(4)
        .position(|w| w == b"II\x2A\x00" || w == b"MM\x00\x2A")
}

pub fn inspect_heif(data: &[u8]) -> Result<Vec<MetadataField>> {
    let items = find_items(data)?;
    let mut fields = Vec::new();
    for r in &items.exif {
        let payload = gather(data, r);
        if let Some(s) = tiff_start(&payload) {
            fields.extend(exif::fields_from_tiff(&payload[s..]));
        }
    }
    for r in &items.xmp {
        let payload = gather(data, r);
        fields.extend(xmp_fields(&String::from_utf8_lossy(&payload)));
    }
    Ok(fields)
}

const BLANK_XMP_HEAD: &[u8] = b"<?xpacket begin=\"\xEF\xBB\xBF\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>";
const BLANK_XMP_TAIL: &[u8] = b"<?xpacket end=\"w\"?>";

fn blank_xmp(len: usize) -> Vec<u8> {
    if len < BLANK_XMP_HEAD.len() + BLANK_XMP_TAIL.len() {
        return vec![b' '; len];
    }
    let mut v = BLANK_XMP_HEAD.to_vec();
    v.resize(len - BLANK_XMP_TAIL.len(), b' ');
    v.extend_from_slice(BLANK_XMP_TAIL);
    v
}

pub fn strip_heif(mut data: Vec<u8>, opts: &StripOptions) -> Result<Vec<u8>> {
    let items = find_items(&data)?;
    for r in &items.exif {
        let mut payload = gather(&data, r);
        match tiff_start(&payload) {
            Some(s) => {
                exif::filter_in_place(&mut payload[s..], Container::Exif, opts)?;
            }
            None => payload.fill(0),
        }
        scatter(&mut data, r, &payload);
    }
    if opts.strip_xmp {
        for r in &items.xmp {
            let len = r.iter().map(|(s, e)| e - s).sum();
            scatter(&mut data, r, &blank_xmp(len));
        }
    }
    Ok(data)
}

#[cfg(test)]
pub mod testutil {
    use super::super::exif::testutil::sample_tiff;

    fn bx(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(kind);
        v.extend_from_slice(body);
        v
    }

    fn full(kind: &[u8; 4], version: u8, body: &[u8]) -> Vec<u8> {
        let mut b = vec![version, 0, 0, 0];
        b.extend_from_slice(body);
        bx(kind, &b)
    }

    fn infe(id: u16, kind: &[u8; 4], extra: &[u8]) -> Vec<u8> {
        let mut b = id.to_be_bytes().to_vec();
        b.extend_from_slice(&0u16.to_be_bytes());
        b.extend_from_slice(kind);
        b.push(0);
        b.extend_from_slice(extra);
        full(b"infe", 2, &b)
    }

    pub fn sample_heic(major: &[u8; 4]) -> Vec<u8> {
        let mut exif_payload = 0u32.to_be_bytes().to_vec();
        exif_payload.extend_from_slice(&sample_tiff());
        let xmp = b"<x:xmpmeta><dc:creator>Jane Example</dc:creator></x:xmpmeta>".to_vec();
        let image = vec![0xAAu8; 32];

        let mut ftyp = major.to_vec();
        ftyp.extend_from_slice(&0u32.to_be_bytes());
        ftyp.extend_from_slice(b"mif1");
        ftyp.extend_from_slice(major);
        let ftyp = bx(b"ftyp", &ftyp);

        let hdlr = full(b"hdlr", 0, b"\0\0\0\0pict\0\0\0\0\0\0\0\0\0\0\0\0\0");
        let pitm = full(b"pitm", 0, &1u16.to_be_bytes());
        let mut iinf_body = 3u16.to_be_bytes().to_vec();
        iinf_body.extend(infe(1, b"hvc1", b""));
        iinf_body.extend(infe(2, b"Exif", b""));
        iinf_body.extend(infe(3, b"mime", b"application/rdf+xml\0"));
        let iinf = full(b"iinf", 0, &iinf_body);

        let iloc_len = 8 + 4 + 2 + 2 + 3 * (2 + 2 + 2 + 4 + 4);
        let meta_len_without_iloc = 8 + 4 + hdlr.len() + pitm.len() + iinf.len();
        let meta_len = meta_len_without_iloc + iloc_len;
        let mdat_body_start = ftyp.len() + meta_len + 8;
        let offs = [
            (1u16, mdat_body_start, image.len()),
            (2u16, mdat_body_start + image.len(), exif_payload.len()),
            (
                3u16,
                mdat_body_start + image.len() + exif_payload.len(),
                xmp.len(),
            ),
        ];
        let mut iloc_body = vec![0x44, 0x00];
        iloc_body.extend_from_slice(&3u16.to_be_bytes());
        for (id, off, len) in offs {
            iloc_body.extend_from_slice(&id.to_be_bytes());
            iloc_body.extend_from_slice(&0u16.to_be_bytes());
            iloc_body.extend_from_slice(&1u16.to_be_bytes());
            iloc_body.extend_from_slice(&(off as u32).to_be_bytes());
            iloc_body.extend_from_slice(&(len as u32).to_be_bytes());
        }
        let iloc = full(b"iloc", 0, &iloc_body);
        assert_eq!(iloc.len(), iloc_len);

        let mut meta_body = Vec::new();
        meta_body.extend(hdlr);
        meta_body.extend(pitm);
        meta_body.extend(iinf);
        meta_body.extend(iloc);
        let meta = full(b"meta", 0, &meta_body);
        assert_eq!(meta.len(), meta_len);

        let mut mdat_body = image;
        mdat_body.extend_from_slice(&exif_payload);
        mdat_body.extend_from_slice(&xmp);
        let mdat = bx(b"mdat", &mdat_body);

        let mut out = ftyp;
        out.extend(meta);
        out.extend(mdat);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::testutil::sample_heic;
    use super::*;
    use crate::presets;
    use crate::types::MetadataCategory;

    #[test]
    fn heic_loses_gps_and_keeps_layout() {
        let src = sample_heic(b"heic");
        let before = inspect_heif(&src).unwrap();
        assert!(before.iter().any(|f| f.category == MetadataCategory::Gps));
        assert!(before
            .iter()
            .any(|f| f.category == MetadataCategory::Author));
        let out = strip_heif(src.clone(), &presets::max_privacy()).unwrap();
        assert_eq!(out.len(), src.len());
        assert_eq!(&out[..64], &src[..64]);
        let after = inspect_heif(&out).unwrap();
        assert!(after.is_empty(), "{:?}", after);
        let text = String::from_utf8_lossy(&out);
        assert!(!text.contains("Jane"));
        assert!(!text.contains("Pixel 8"));
        let e = ::exif::Reader::new().read_from_container(&mut std::io::Cursor::new(&out));
        if let Ok(e) = e {
            assert!(e
                .get_field(::exif::Tag::GPSLatitude, ::exif::In::PRIMARY)
                .is_none());
        }
    }

    #[test]
    fn avif_uses_the_same_path() {
        let src = sample_heic(b"avif");
        let out = strip_heif(src, &presets::keep_quality()).unwrap();
        let after = inspect_heif(&out).unwrap();
        assert!(after.iter().any(|f| f.name == "ExposureTime"));
        assert!(!after.iter().any(|f| f.category == MetadataCategory::Gps));
    }
}
