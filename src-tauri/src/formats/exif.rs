use anyhow::{bail, Result};
use std::collections::HashSet;
use std::io::Cursor;

use crate::types::{MetadataCategory, MetadataField, RiskLevel, StripOptions};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ifd {
    Primary,
    Exif,
    Gps,
    Interop,
    Thumbnail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    Exif,
    Tiff,
}

const TAG_EXIF_IFD: u16 = 0x8769;
const TAG_GPS_IFD: u16 = 0x8825;
const TAG_INTEROP_IFD: u16 = 0xA005;
const TAG_ICC: u16 = 0x8773;
const TAG_MAKERNOTE: u16 = 0x927C;
const TAG_ORIENTATION: u16 = 0x0112;
const TAG_STRIP_OFFSETS: u16 = 0x0111;
const TAG_STRIP_BYTES: u16 = 0x0117;
const TAG_TILE_OFFSETS: u16 = 0x0144;
const TAG_TILE_BYTES: u16 = 0x0145;
const TAG_JPEG_OFFSET: u16 = 0x0201;
const TAG_JPEG_LENGTH: u16 = 0x0202;

const STRUCTURAL: &[u16] = &[
    0x00FE, 0x00FF, 0x0100, 0x0101, 0x0102, 0x0103, 0x0106, 0x0107, 0x0108, 0x0109, 0x010A, 0x0111,
    0x0112, 0x0115, 0x0116, 0x0117, 0x0118, 0x0119, 0x011A, 0x011B, 0x011C, 0x0122, 0x0123, 0x0124,
    0x0125, 0x0128, 0x0129, 0x012D, 0x013D, 0x013E, 0x013F, 0x0140, 0x0141, 0x0142, 0x0143, 0x0144,
    0x0145, 0x014A, 0x014C, 0x0152, 0x0153, 0x0154, 0x0155, 0x015B, 0x0201, 0x0202, 0x0211, 0x0212,
    0x0213, 0x0214, 0x9000, 0xA000, 0xA001, 0xA002, 0xA003, 0x9101, 0x9102, 0xA500, 0xA005,
];

pub fn classify(ifd: Ifd, tag: u16) -> Option<(MetadataCategory, RiskLevel)> {
    use MetadataCategory as C;
    use RiskLevel as R;
    match ifd {
        Ifd::Gps => return Some((C::Gps, R::Critical)),
        Ifd::Interop => return None,
        Ifd::Thumbnail => return None,
        _ => {}
    }
    if STRUCTURAL.contains(&tag) {
        return None;
    }
    Some(match tag {
        0x013B | 0x8298 | 0x9C9D | 0xA430 | 0xA431 | 0xA435 => (C::Author, R::High),
        0x0131 | 0x013C | 0x000B => (C::Software, R::Medium),
        0x0132 | 0x9003 | 0x9004 | 0x9010 | 0x9011 | 0x9012 | 0x9290 | 0x9291 | 0x9292 => {
            (C::Timestamps, R::Low)
        }
        0xA420 | TAG_MAKERNOTE => (C::Camera, R::High),
        0x010F
        | 0x0110
        | 0x829A
        | 0x829D
        | 0x8822
        | 0x8824
        | 0x8827
        | 0x8828
        | 0x8830
        | 0x8831
        | 0x8832
        | 0x8833
        | 0x8834
        | 0x8835
        | 0x9201..=0x920A
        | 0x9214
        | 0x9400
        | 0x9401
        | 0x9402
        | 0x9403
        | 0x9404
        | 0x9405
        | 0xA20B
        | 0xA20C
        | 0xA20E
        | 0xA20F
        | 0xA210
        | 0xA214
        | 0xA215
        | 0xA217
        | 0xA300
        | 0xA301
        | 0xA302
        | 0xA401..=0xA40C
        | 0xA432
        | 0xA433
        | 0xA434 => (C::Camera, R::Medium),
        0x83BB => (C::Iptc, R::High),
        0x8649 => (C::Iptc, R::Medium),
        0x02BC => (C::Xmp, R::Medium),
        TAG_ICC => (C::Software, R::Low),
        0x010E | 0x010D | 0x011D | 0x9286 | 0x9C9B | 0x9C9C | 0x9C9E | 0x9C9F => {
            (C::Other, R::Medium)
        }
        _ => (C::Other, R::Low),
    })
}

fn type_size(t: u16) -> Option<usize> {
    match t {
        1 | 2 | 6 | 7 => Some(1),
        3 | 8 => Some(2),
        4 | 9 | 11 | 13 => Some(4),
        5 | 10 | 12 => Some(8),
        _ => None,
    }
}

struct Reader {
    le: bool,
}

impl Reader {
    fn u16(&self, b: &[u8], o: usize) -> Result<u16> {
        let s = b
            .get(o..o + 2)
            .ok_or_else(|| anyhow::anyhow!("TIFF read past end"))?;
        Ok(if self.le {
            u16::from_le_bytes([s[0], s[1]])
        } else {
            u16::from_be_bytes([s[0], s[1]])
        })
    }
    fn u32(&self, b: &[u8], o: usize) -> Result<u32> {
        let s = b
            .get(o..o + 4)
            .ok_or_else(|| anyhow::anyhow!("TIFF read past end"))?;
        let a = [s[0], s[1], s[2], s[3]];
        Ok(if self.le {
            u32::from_le_bytes(a)
        } else {
            u32::from_be_bytes(a)
        })
    }
    fn put16(&self, b: &mut [u8], o: usize, v: u16) {
        let a = if self.le {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        };
        b[o..o + 2].copy_from_slice(&a);
    }
    fn put32(&self, b: &mut [u8], o: usize, v: u32) {
        let a = if self.le {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        };
        b[o..o + 4].copy_from_slice(&a);
    }
}

#[derive(Clone)]
struct Entry {
    raw: [u8; 12],
    tag: u16,
    typ: u16,
    count: u32,
    value_off: u32,
    data: Option<(usize, usize)>,
}

fn read_entries(r: &Reader, b: &[u8], off: usize) -> Result<(Vec<Entry>, u32)> {
    let n = r.u16(b, off)? as usize;
    if n > 4096 {
        bail!("TIFF directory too large");
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let e = off + 2 + i * 12;
        let raw: [u8; 12] = b
            .get(e..e + 12)
            .ok_or_else(|| anyhow::anyhow!("TIFF entry past end"))?
            .try_into()
            .unwrap();
        let tag = r.u16(b, e)?;
        let typ = r.u16(b, e + 2)?;
        let count = r.u32(b, e + 4)?;
        let value_off = r.u32(b, e + 8)?;
        let data = type_size(typ).and_then(|s| {
            let len = s.checked_mul(count as usize)?;
            if len > 4 {
                let start = value_off as usize;
                let end = start.checked_add(len)?;
                if end <= b.len() {
                    return Some((start, end));
                }
            }
            None
        });
        out.push(Entry {
            raw,
            tag,
            typ,
            count,
            value_off,
            data,
        });
    }
    let next = r.u32(b, off + 2 + n * 12)?;
    Ok((out, next))
}

fn values_u32(r: &Reader, b: &[u8], e: &Entry) -> Vec<u32> {
    let size = match e.typ {
        3 => 2,
        4 | 13 => 4,
        _ => return vec![],
    };
    let total = size * e.count as usize;
    let base = if total <= 4 {
        None
    } else {
        e.data.map(|d| d.0)
    };
    let mut out = Vec::new();
    for i in 0..e.count as usize {
        let v = match base {
            Some(start) => {
                let o = start + i * size;
                if size == 2 {
                    r.u16(b, o).map(u32::from)
                } else {
                    r.u32(b, o)
                }
            }
            None => {
                let mut slot = [0u8; 4];
                slot.copy_from_slice(&e.raw[8..12]);
                let o = i * size;
                if o + size > 4 {
                    break;
                }
                if size == 2 {
                    Ok(if r.le {
                        u16::from_le_bytes([slot[o], slot[o + 1]]) as u32
                    } else {
                        u16::from_be_bytes([slot[o], slot[o + 1]]) as u32
                    })
                } else {
                    Ok(e.value_off)
                }
            }
        };
        match v {
            Ok(v) => out.push(v),
            Err(_) => break,
        }
    }
    out
}

#[derive(Default)]
struct Plan {
    rewrites: Vec<(usize, Vec<[u8; 12]>, u32, usize)>,
    protect: Vec<(usize, usize)>,
    wipe: Vec<(usize, usize)>,
    kept_metadata: bool,
    orientation: Option<u16>,
    visited: HashSet<usize>,
}

impl Plan {
    fn image_data(&mut self, r: &Reader, b: &[u8], entries: &[Entry], off_tag: u16, len_tag: u16) {
        let offs = entries
            .iter()
            .find(|e| e.tag == off_tag)
            .map(|e| values_u32(r, b, e));
        let lens = entries
            .iter()
            .find(|e| e.tag == len_tag)
            .map(|e| values_u32(r, b, e));
        if let (Some(offs), Some(lens)) = (offs, lens) {
            for (o, l) in offs.iter().zip(lens.iter()) {
                let s = *o as usize;
                let e = s.saturating_add(*l as usize).min(b.len());
                if s < e {
                    self.protect.push((s, e));
                }
            }
        }
    }

    fn image_data_ranges(r: &Reader, b: &[u8], entries: &[Entry]) -> Vec<(usize, usize)> {
        let mut p = Plan::default();
        p.image_data(r, b, entries, TAG_STRIP_OFFSETS, TAG_STRIP_BYTES);
        p.image_data(r, b, entries, TAG_TILE_OFFSETS, TAG_TILE_BYTES);
        p.image_data(r, b, entries, TAG_JPEG_OFFSET, TAG_JPEG_LENGTH);
        p.protect
    }
}

fn wipe_ifd(r: &Reader, b: &[u8], off: usize, plan: &mut Plan, depth: u8) {
    if depth > 4 || !plan.visited.insert(off) {
        return;
    }
    let Ok((entries, _)) = read_entries(r, b, off) else {
        return;
    };
    plan.wipe.push((off, off + 2 + entries.len() * 12 + 4));
    for e in &entries {
        if let Some(d) = e.data {
            plan.wipe.push(d);
        }
        if matches!(e.tag, TAG_EXIF_IFD | TAG_GPS_IFD | TAG_INTEROP_IFD) {
            wipe_ifd(r, b, e.value_off as usize, plan, depth + 1);
        }
    }
    for d in Plan::image_data_ranges(r, b, &entries) {
        plan.wipe.push(d);
    }
}

fn filter_ifd(
    r: &Reader,
    b: &[u8],
    off: usize,
    kind: Ifd,
    opts: &StripOptions,
    plan: &mut Plan,
    depth: u8,
) -> Result<(usize, u32)> {
    if depth > 4 {
        bail!("TIFF directories nested too deep");
    }
    if !plan.visited.insert(off) {
        bail!("TIFF directory loop");
    }
    let (entries, next) = read_entries(r, b, off)?;
    let area = 2 + entries.len() * 12 + 4;
    let mut kept: Vec<[u8; 12]> = Vec::new();

    for e in &entries {
        let keep = match (kind, e.tag) {
            (Ifd::Primary, TAG_EXIF_IFD) => {
                let sub = e.value_off as usize;
                if sub == 0 || sub >= b.len() {
                    false
                } else {
                    let (n, _) = filter_ifd(r, b, sub, Ifd::Exif, opts, plan, depth + 1)?;
                    n > 0
                }
            }
            (Ifd::Primary, TAG_GPS_IFD) => {
                let sub = e.value_off as usize;
                if opts.strip_gps {
                    wipe_ifd(r, b, sub, plan, depth + 1);
                    false
                } else {
                    let (n, _) = filter_ifd(r, b, sub, Ifd::Gps, opts, plan, depth + 1)?;
                    n > 0
                }
            }
            (Ifd::Exif, TAG_INTEROP_IFD) => {
                let sub = e.value_off as usize;
                if sub == 0 || sub >= b.len() {
                    false
                } else {
                    let (n, _) = filter_ifd(r, b, sub, Ifd::Interop, opts, plan, depth + 1)?;
                    n > 0
                }
            }
            (_, TAG_ICC) => {
                let k = !opts.strip_icc;
                plan.kept_metadata |= k;
                k
            }
            (Ifd::Exif, TAG_MAKERNOTE) => {
                let k = !opts.strip_makernotes;
                plan.kept_metadata |= k;
                k
            }
            (_, tag) => match classify(kind, tag) {
                None => true,
                Some((cat, _)) => {
                    let k = !opts.strips(cat);
                    plan.kept_metadata |= k;
                    k
                }
            },
        };
        if e.tag == TAG_ORIENTATION && kind == Ifd::Primary && plan.orientation.is_none() {
            plan.orientation = values_u32(r, b, e).first().map(|v| *v as u16);
        }
        if keep {
            kept.push(e.raw);
            if let Some(d) = e.data {
                plan.protect.push(d);
            }
        } else if let Some(d) = e.data {
            plan.wipe.push(d);
        }
    }

    for d in Plan::image_data_ranges(r, b, &entries) {
        plan.protect.push(d);
    }
    plan.protect.push((off, off + 2 + kept.len() * 12 + 4));
    let n = kept.len();
    plan.rewrites.push((off, kept, next, area));
    Ok((n, next))
}

pub struct Filtered {
    pub kept_metadata: bool,
    pub orientation: Option<u16>,
    pub used_end: usize,
}

pub fn filter_in_place(
    buf: &mut [u8],
    container: Container,
    opts: &StripOptions,
) -> Result<Filtered> {
    if buf.len() < 8 {
        bail!("TIFF header too short");
    }
    let le = match &buf[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => bail!("Not a TIFF header"),
    };
    let r = Reader { le };
    if r.u16(buf, 2)? != 42 {
        bail!("Unsupported TIFF variant");
    }
    let mut plan = Plan::default();
    plan.protect.push((0, 8));

    let first = r.u32(buf, 4)? as usize;
    let mut ifd_off = first;
    let mut index = 0usize;
    let mut last_kept_ifd: Option<usize> = None;

    while ifd_off != 0 && ifd_off < buf.len() && index < 64 {
        let is_thumb = container == Container::Exif && index >= 1;
        if is_thumb {
            if opts.strip_thumbnail || index > 1 {
                wipe_ifd(&r, buf, ifd_off, &mut plan, 0);
                if let Some(prev) = last_kept_ifd {
                    if let Some(rw) = plan.rewrites.iter_mut().find(|rw| rw.0 == prev) {
                        rw.2 = 0;
                    }
                }
                break;
            }
            let (_, next) = filter_ifd(&r, buf, ifd_off, Ifd::Thumbnail, opts, &mut plan, 0)?;
            plan.kept_metadata = true;
            last_kept_ifd = Some(ifd_off);
            ifd_off = next as usize;
        } else {
            let (_, next) = filter_ifd(&r, buf, ifd_off, Ifd::Primary, opts, &mut plan, 0)?;
            last_kept_ifd = Some(ifd_off);
            ifd_off = next as usize;
        }
        index += 1;
    }

    for (off, kept, next, area) in &plan.rewrites {
        let off = *off;
        let end = (off + area).min(buf.len());
        buf[off..end].fill(0);
        r.put16(buf, off, kept.len() as u16);
        for (i, raw) in kept.iter().enumerate() {
            let e = off + 2 + i * 12;
            buf[e..e + 12].copy_from_slice(raw);
        }
        let n_off = off + 2 + kept.len() * 12;
        r.put32(buf, n_off, *next);
    }

    let mut protect = plan.protect.clone();
    protect.sort();
    for (ws, we) in &plan.wipe {
        let (ws, we) = (*ws, (*we).min(buf.len()));
        if ws >= we {
            continue;
        }
        let mut cursor = ws;
        for (ps, pe) in &protect {
            if *pe <= cursor || *ps >= we {
                continue;
            }
            if *ps > cursor {
                buf[cursor..*ps].fill(0);
            }
            cursor = cursor.max(*pe);
            if cursor >= we {
                break;
            }
        }
        if cursor < we {
            buf[cursor..we].fill(0);
        }
    }

    let used_end = protect
        .iter()
        .map(|p| p.1)
        .max()
        .unwrap_or(8)
        .min(buf.len());
    Ok(Filtered {
        kept_metadata: plan.kept_metadata,
        orientation: plan.orientation,
        used_end,
    })
}

pub fn minimal_with_orientation(orientation: u16) -> Vec<u8> {
    let mut t = Vec::with_capacity(26);
    t.extend_from_slice(b"II\x2A\x00\x08\x00\x00\x00");
    t.extend_from_slice(&1u16.to_le_bytes());
    t.extend_from_slice(&TAG_ORIENTATION.to_le_bytes());
    t.extend_from_slice(&3u16.to_le_bytes());
    t.extend_from_slice(&1u32.to_le_bytes());
    t.extend_from_slice(&(orientation as u32).to_le_bytes());
    t.extend_from_slice(&0u32.to_le_bytes());
    t
}

pub fn clean_tiff_block(tiff: &[u8], opts: &StripOptions) -> Option<Vec<u8>> {
    let mut buf = tiff.to_vec();
    match filter_in_place(&mut buf, Container::Exif, opts) {
        Ok(f) if f.kept_metadata => {
            let end = (f.used_end + 1) & !1;
            buf.truncate(end.min(buf.len()));
            Some(buf)
        }
        Ok(f) => match f.orientation {
            Some(o) if o > 1 && o <= 8 => Some(minimal_with_orientation(o)),
            _ => None,
        },
        Err(_) => None,
    }
}

pub fn fields_from_tiff(tiff: &[u8]) -> Vec<MetadataField> {
    match exif::Reader::new().read_raw(tiff.to_vec()) {
        Ok(e) => fields_from_exif(&e),
        Err(_) => vec![],
    }
}

pub fn fields_from_container(data: &[u8]) -> Vec<MetadataField> {
    match exif::Reader::new().read_from_container(&mut Cursor::new(data)) {
        Ok(e) => fields_from_exif(&e),
        Err(_) => vec![],
    }
}

fn ifd_of(f: &exif::Field) -> Ifd {
    match f.tag.context() {
        exif::Context::Gps => Ifd::Gps,
        exif::Context::Interop => Ifd::Interop,
        exif::Context::Exif => Ifd::Exif,
        _ if f.ifd_num == exif::In::THUMBNAIL => Ifd::Thumbnail,
        _ => Ifd::Primary,
    }
}

pub fn fields_from_exif(e: &exif::Exif) -> Vec<MetadataField> {
    let mut out = Vec::new();
    let mut thumb = false;
    for f in e.fields() {
        let ifd = ifd_of(f);
        if ifd == Ifd::Thumbnail {
            thumb = true;
            continue;
        }
        if f.ifd_num != exif::In::PRIMARY && ifd != Ifd::Gps && ifd != Ifd::Exif {
            continue;
        }
        let Some((category, risk)) = classify(ifd, f.tag.number()) else {
            continue;
        };
        let value = match &f.value {
            exif::Value::Undefined(v, _) if v.len() > 48 => format!("{} bytes", v.len()),
            exif::Value::Byte(v) if v.len() > 48 => format!("{} bytes", v.len()),
            _ => {
                let s = f.display_value().with_unit(e).to_string();
                if s.chars().count() > 160 {
                    format!("{}…", s.chars().take(160).collect::<String>())
                } else {
                    s
                }
            }
        };
        let name = match f.tag.number() {
            TAG_MAKERNOTE => "MakerNote".to_string(),
            TAG_ICC => "ICC profile".to_string(),
            _ => f.tag.to_string(),
        };
        out.push(MetadataField {
            name,
            value,
            category,
            risk,
        });
    }
    if thumb {
        out.push(MetadataField {
            name: "Embedded thumbnail".into(),
            value: "Preview image inside the EXIF block".into(),
            category: MetadataCategory::Other,
            risk: RiskLevel::Medium,
        });
    }
    out
}

#[cfg(test)]
pub mod testutil {
    use exif::experimental::Writer;
    use exif::{Field, In, Rational, Tag, Value};

    pub fn sample_tiff() -> Vec<u8> {
        let fields = vec![
            Field {
                tag: Tag::Make,
                ifd_num: In::PRIMARY,
                value: Value::Ascii(vec![b"Google".to_vec()]),
            },
            Field {
                tag: Tag::Model,
                ifd_num: In::PRIMARY,
                value: Value::Ascii(vec![b"Pixel 8 Pro".to_vec()]),
            },
            Field {
                tag: Tag::Orientation,
                ifd_num: In::PRIMARY,
                value: Value::Short(vec![6]),
            },
            Field {
                tag: Tag::Artist,
                ifd_num: In::PRIMARY,
                value: Value::Ascii(vec![b"Jane Example".to_vec()]),
            },
            Field {
                tag: Tag::Software,
                ifd_num: In::PRIMARY,
                value: Value::Ascii(vec![b"HDR+ 1.0.123456".to_vec()]),
            },
            Field {
                tag: Tag::DateTimeOriginal,
                ifd_num: In::PRIMARY,
                value: Value::Ascii(vec![b"2026:06:14 18:30:12".to_vec()]),
            },
            Field {
                tag: Tag::ExposureTime,
                ifd_num: In::PRIMARY,
                value: Value::Rational(vec![Rational { num: 1, denom: 240 }]),
            },
            Field {
                tag: Tag::BodySerialNumber,
                ifd_num: In::PRIMARY,
                value: Value::Ascii(vec![b"SN-8841-2207".to_vec()]),
            },
            Field {
                tag: Tag::GPSLatitudeRef,
                ifd_num: In::PRIMARY,
                value: Value::Ascii(vec![b"N".to_vec()]),
            },
            Field {
                tag: Tag::GPSLatitude,
                ifd_num: In::PRIMARY,
                value: Value::Rational(vec![
                    Rational { num: 52, denom: 1 },
                    Rational { num: 31, denom: 1 },
                    Rational {
                        num: 124,
                        denom: 10,
                    },
                ]),
            },
            Field {
                tag: Tag::GPSLongitudeRef,
                ifd_num: In::PRIMARY,
                value: Value::Ascii(vec![b"E".to_vec()]),
            },
            Field {
                tag: Tag::GPSLongitude,
                ifd_num: In::PRIMARY,
                value: Value::Rational(vec![
                    Rational { num: 13, denom: 1 },
                    Rational { num: 24, denom: 1 },
                    Rational {
                        num: 178,
                        denom: 10,
                    },
                ]),
            },
        ];
        let mut w = Writer::new();
        for f in &fields {
            w.push_field(f);
        }
        let thumb: &[u8] = b"\xFF\xD8\xFF\xD9THUMBNAILDATA";
        w.set_jpeg(thumb, In::THUMBNAIL);
        let mut out = std::io::Cursor::new(Vec::new());
        w.write(&mut out, true).unwrap();
        out.into_inner()
    }
}

#[cfg(test)]
mod tests {
    use super::testutil::sample_tiff;
    use super::*;
    use crate::presets;

    fn names(fields: &[MetadataField]) -> Vec<String> {
        fields.iter().map(|f| f.name.clone()).collect()
    }

    #[test]
    fn sample_has_everything() {
        let n = names(&fields_from_tiff(&sample_tiff()));
        for want in [
            "Make",
            "Artist",
            "GPSLatitude",
            "ExposureTime",
            "BodySerialNumber",
            "Embedded thumbnail",
        ] {
            assert!(n.iter().any(|x| x == want), "missing {want} in {n:?}");
        }
    }

    #[test]
    fn max_privacy_keeps_only_orientation() {
        let out = clean_tiff_block(&sample_tiff(), &presets::max_privacy()).unwrap();
        assert!(fields_from_tiff(&out).is_empty());
        let e = exif::Reader::new().read_raw(out.clone()).unwrap();
        let o = e
            .get_field(exif::Tag::Orientation, exif::In::PRIMARY)
            .unwrap();
        assert_eq!(o.value.get_uint(0), Some(6));
        let text = String::from_utf8_lossy(&out);
        assert!(!text.contains("Jane"));
        assert!(!text.contains("SN-8841"));
    }

    #[test]
    fn keep_quality_keeps_exposure_and_loses_gps() {
        let src = sample_tiff();
        let out = clean_tiff_block(&src, &presets::keep_quality()).unwrap();
        let n = names(&fields_from_tiff(&out));
        assert!(n.contains(&"ExposureTime".to_string()), "{n:?}");
        assert!(n.contains(&"Make".to_string()));
        assert!(n.contains(&"DateTimeOriginal".to_string()));
        assert!(!n.iter().any(|x| x.starts_with("GPS")), "{n:?}");
        assert!(!n.contains(&"Artist".to_string()));
        assert!(!n.contains(&"Embedded thumbnail".to_string()));
        let text = String::from_utf8_lossy(&out);
        assert!(!text.contains("Jane Example"));
        assert!(!text.contains("THUMBNAILDATA"));
        assert!(out.len() < src.len());
    }

    #[test]
    fn excluded_gps_is_kept() {
        let mut o = presets::max_privacy();
        o.strip_gps = false;
        let out = clean_tiff_block(&sample_tiff(), &o).unwrap();
        let n = names(&fields_from_tiff(&out));
        assert!(n.contains(&"GPSLatitude".to_string()), "{n:?}");
        assert!(!n.contains(&"Make".to_string()));
    }

    #[test]
    fn garbage_is_rejected() {
        let mut junk = b"II\x2A\x00\xFF\xFF\xFF\x7F".to_vec();
        junk.extend_from_slice(&[0u8; 32]);
        assert!(filter_in_place(&mut junk, Container::Exif, &presets::max_privacy()).is_ok());
        let mut bad = b"XX\x2A\x00\x08\x00\x00\x00".to_vec();
        assert!(filter_in_place(&mut bad, Container::Exif, &presets::max_privacy()).is_err());
    }
}
