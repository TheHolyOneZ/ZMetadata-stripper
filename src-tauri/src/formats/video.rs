use anyhow::{bail, Result};

use crate::types::{MetadataCategory, MetadataField, RiskLevel, StripOptions};

const XMP_UUID: [u8; 16] = [
    0xBE, 0x7A, 0xCF, 0xCB, 0x97, 0xA9, 0x42, 0xE8, 0x9C, 0x71, 0x99, 0x94, 0x91, 0xE3, 0xAF, 0xAC,
];

#[derive(Clone, Copy)]
struct Atom {
    kind: [u8; 4],
    start: usize,
    body: usize,
    end: usize,
}

fn atoms(d: &[u8], from: usize, to: usize) -> Result<Vec<Atom>> {
    let mut out = Vec::new();
    let mut p = from;
    while p + 8 <= to {
        let raw = u32::from_be_bytes(d[p..p + 4].try_into().unwrap()) as usize;
        let kind: [u8; 4] = d[p + 4..p + 8].try_into().unwrap();
        let (hdr, size) = match raw {
            1 => {
                if p + 16 > to {
                    bail!("MP4 atom header runs past the end");
                }
                (
                    16,
                    u64::from_be_bytes(d[p + 8..p + 16].try_into().unwrap()) as usize,
                )
            }
            0 => (8, to - p),
            s => (8, s),
        };
        if size < hdr || p.checked_add(size).map(|e| e > to).unwrap_or(true) {
            bail!("MP4 atom size is invalid");
        }
        out.push(Atom {
            kind,
            start: p,
            body: p + hdr,
            end: p + size,
        });
        p += size;
    }
    Ok(out)
}

fn free(d: &mut [u8], a: Atom) {
    d[a.start + 4..a.start + 8].copy_from_slice(b"free");
    d[a.body..a.end].fill(0);
}

fn classify_fourcc(k: &[u8; 4]) -> (MetadataCategory, RiskLevel) {
    use MetadataCategory as C;
    use RiskLevel as R;
    match k {
        b"\xA9xyz" | b"loci" => (C::Gps, R::Critical),
        b"\xA9ART" | b"\xA9aut" | b"\xA9wrt" | b"\xA9cpy" | b"cprt" | b"aART" | b"\xA9prd"
        | b"\xA9dir" | b"ownr" | b"auth" | b"perf" => (C::Author, R::High),
        b"\xA9day" | b"\xA9dat" | b"yrrc" => (C::Timestamps, R::Low),
        b"\xA9too" | b"\xA9swr" | b"\xA9enc" | b"\xA9fmt" => (C::Software, R::Medium),
        b"\xA9mak" | b"\xA9mod" => (C::Camera, R::Medium),
        b"XMP_" => (C::Xmp, R::Medium),
        b"\xA9cmt" | b"desc" | b"ldes" | b"\xA9des" => (C::Other, R::Medium),
        _ => (C::Other, R::Low),
    }
}

fn classify_key(name: &str) -> (MetadataCategory, RiskLevel) {
    use MetadataCategory as C;
    use RiskLevel as R;
    let n = name.to_lowercase();
    if n.contains("location") || n.contains("iso6709") || n.contains("gps") {
        (C::Gps, R::Critical)
    } else if n.ends_with(".make")
        || n.ends_with(".model")
        || n.contains("camera")
        || n.contains("lens")
    {
        (C::Camera, R::Medium)
    } else if n.ends_with(".software") || n.contains("encoder") {
        (C::Software, R::Medium)
    } else if n.contains("date") || n.contains("time") {
        (C::Timestamps, R::Low)
    } else if n.contains("author")
        || n.contains("artist")
        || n.contains("copyright")
        || n.contains("owner")
    {
        (C::Author, R::High)
    } else {
        (C::Other, R::Low)
    }
}

fn label_fourcc(k: &[u8; 4]) -> String {
    let named = match k {
        b"\xA9xyz" => "Location",
        b"\xA9ART" => "Artist",
        b"\xA9nam" => "Title",
        b"\xA9alb" => "Album",
        b"\xA9day" => "Date",
        b"\xA9too" => "Encoder",
        b"\xA9swr" => "Software",
        b"\xA9cmt" => "Comment",
        b"\xA9wrt" => "Composer",
        b"\xA9mak" => "Make",
        b"\xA9mod" => "Model",
        b"\xA9gen" | b"gnre" => "Genre",
        b"cprt" | b"\xA9cpy" => "Copyright",
        b"aART" => "Album artist",
        b"covr" => "Cover art",
        b"desc" => "Description",
        b"XMP_" => "XMP metadata",
        _ => "",
    };
    if named.is_empty() {
        k.iter()
            .map(|&c| if c == 0xA9 { '©' } else { c as char })
            .collect()
    } else {
        named.to_string()
    }
}

fn mdta_keys(d: &[u8], meta: Atom) -> Result<Vec<String>> {
    let mut keys = Vec::new();
    for a in atoms(d, meta_children_start(d, meta), meta.end)? {
        if &a.kind == b"keys" && a.body + 8 <= a.end {
            let n = u32::from_be_bytes(d[a.body + 4..a.body + 8].try_into().unwrap()) as usize;
            let mut p = a.body + 8;
            for _ in 0..n {
                if p + 8 > a.end {
                    break;
                }
                let size = u32::from_be_bytes(d[p..p + 4].try_into().unwrap()) as usize;
                if size < 8 || p + size > a.end {
                    break;
                }
                keys.push(String::from_utf8_lossy(&d[p + 8..p + size]).to_string());
                p += size;
            }
        }
    }
    Ok(keys)
}

fn meta_children_start(d: &[u8], meta: Atom) -> usize {
    if meta.body + 8 <= meta.end && &d[meta.body + 4..meta.body + 8] == b"hdlr" {
        meta.body
    } else {
        meta.body + 4
    }
}

struct Item {
    atom: Atom,
    name: String,
    value: String,
    category: MetadataCategory,
    risk: RiskLevel,
}

fn data_value(d: &[u8], item: Atom) -> String {
    let Ok(kids) = atoms(d, item.body, item.end) else {
        return String::new();
    };
    for k in kids {
        if &k.kind == b"data" && k.body + 8 <= k.end {
            let typ = u32::from_be_bytes(d[k.body..k.body + 4].try_into().unwrap()) & 0x00FF_FFFF;
            let v = &d[k.body + 8..k.end];
            return match typ {
                1 => String::from_utf8_lossy(v).to_string(),
                21 | 22 if !v.is_empty() && v.len() <= 8 => {
                    v.iter().fold(0i64, |a, x| (a << 8) | *x as i64).to_string()
                }
                _ => format!("{} bytes", v.len()),
            };
        }
    }
    String::new()
}

fn meta_items(d: &[u8], meta: Atom) -> Result<Vec<Item>> {
    let keys = mdta_keys(d, meta)?;
    let mut out = Vec::new();
    for a in atoms(d, meta_children_start(d, meta), meta.end)? {
        if &a.kind != b"ilst" {
            continue;
        }
        for item in atoms(d, a.body, a.end)? {
            let idx = u32::from_be_bytes(item.kind) as usize;
            let (name, (category, risk)) = if !keys.is_empty() && idx >= 1 && idx <= keys.len() {
                let k = keys[idx - 1].clone();
                let short = k.rsplit('.').next().unwrap_or(&k).to_string();
                (short, classify_key(&k))
            } else if &item.kind == b"----" {
                let mut nm = "Custom tag".to_string();
                if let Ok(kids) = atoms(d, item.body, item.end) {
                    if let Some(n) = kids
                        .iter()
                        .find(|k| &k.kind == b"name" && k.body + 4 <= k.end)
                    {
                        nm = String::from_utf8_lossy(&d[n.body + 4..n.end]).to_string();
                    }
                }
                (nm, (MetadataCategory::Other, RiskLevel::Low))
            } else {
                (label_fourcc(&item.kind), classify_fourcc(&item.kind))
            };
            out.push(Item {
                atom: item,
                name,
                value: data_value(d, item),
                category,
                risk,
            });
        }
    }
    Ok(out)
}

fn qt_text(d: &[u8], a: Atom) -> String {
    if a.body + 4 <= a.end {
        let len = u16::from_be_bytes([d[a.body], d[a.body + 1]]) as usize;
        if a.body + 4 + len <= a.end {
            return String::from_utf8_lossy(&d[a.body + 4..a.body + 4 + len]).to_string();
        }
    }
    String::from_utf8_lossy(&d[a.body..a.end])
        .trim_matches(char::from(0))
        .to_string()
}

fn udta_items(d: &[u8], udta: Atom) -> Result<Vec<Item>> {
    let mut out = Vec::new();
    for a in atoms(d, udta.body, udta.end)? {
        match &a.kind {
            b"meta" => out.extend(meta_items(d, a)?),
            b"free" | b"skip" | b"hnti" | b"hinf" => {}
            k => {
                let (category, risk) = classify_fourcc(k);
                let value = if k[0] == 0xA9 {
                    qt_text(d, a)
                } else {
                    format!("{} bytes", a.end - a.body)
                };
                out.push(Item {
                    atom: a,
                    name: label_fourcc(k),
                    value,
                    category,
                    risk,
                });
            }
        }
    }
    Ok(out)
}

fn mp4_seconds(v: u64) -> Option<String> {
    if v == 0 {
        return None;
    }
    let base = chrono::DateTime::parse_from_rfc3339("1904-01-01T00:00:00Z").ok()?;
    Some(
        (base + chrono::Duration::seconds(v as i64))
            .format("%Y-%m-%d %H:%M:%S UTC")
            .to_string(),
    )
}

fn header_time(d: &[u8], a: Atom) -> Option<u64> {
    let v = *d.get(a.body)?;
    if v == 1 {
        Some(u64::from_be_bytes(
            d.get(a.body + 4..a.body + 12)?.try_into().ok()?,
        ))
    } else {
        Some(u32::from_be_bytes(d.get(a.body + 4..a.body + 8)?.try_into().ok()?) as u64)
    }
}

fn zero_times(d: &mut [u8], a: Atom) {
    let Some(&v) = d.get(a.body) else { return };
    let n = if v == 1 { 16 } else { 8 };
    if a.body + 4 + n <= a.end {
        d[a.body + 4..a.body + 4 + n].fill(0);
    }
}

const CONTAINERS: &[&[u8; 4]] = &[b"moov", b"trak", b"mdia", b"minf", b"stbl", b"edts"];

pub fn inspect_mp4(d: &[u8]) -> Result<Vec<MetadataField>> {
    let mut fields = Vec::new();
    let mut seen_time = false;
    walk(d, 0, d.len(), &mut |d, a| match &a.kind {
        b"mvhd" if !seen_time => {
            if let Some(t) = header_time(d, a).and_then(mp4_seconds) {
                fields.push(MetadataField {
                    name: "Creation time".into(),
                    value: t,
                    category: MetadataCategory::Timestamps,
                    risk: RiskLevel::Low,
                });
            }
            seen_time = true;
        }
        b"udta" => {
            for it in udta_items(d, a).unwrap_or_default() {
                fields.push(MetadataField {
                    name: it.name,
                    value: it.value,
                    category: it.category,
                    risk: it.risk,
                });
            }
        }
        b"meta" => {
            for it in meta_items(d, a).unwrap_or_default() {
                fields.push(MetadataField {
                    name: it.name,
                    value: it.value,
                    category: it.category,
                    risk: it.risk,
                });
            }
        }
        b"uuid" if d.get(a.body..a.body + 16) == Some(&XMP_UUID[..]) => {
            fields.push(MetadataField {
                name: "XMP metadata".into(),
                value: format!("{} bytes", a.end - a.body - 16),
                category: MetadataCategory::Xmp,
                risk: RiskLevel::Medium,
            });
        }
        _ => {}
    })?;
    Ok(fields)
}

fn walk(d: &[u8], from: usize, to: usize, f: &mut dyn FnMut(&[u8], Atom)) -> Result<()> {
    for a in atoms(d, from, to)? {
        f(d, a);
        if CONTAINERS.contains(&&a.kind) {
            walk(d, a.body, a.end, f)?;
        }
    }
    Ok(())
}

fn strip_items(d: &mut [u8], container: Atom, items: Vec<Item>, opts: &StripOptions) {
    let drop: Vec<&Item> = items.iter().filter(|i| opts.strips(i.category)).collect();
    if drop.len() == items.len() {
        free(d, container);
    } else {
        let atoms: Vec<Atom> = drop.iter().map(|i| i.atom).collect();
        for a in atoms {
            free(d, a);
        }
    }
}

pub fn strip_mp4(mut d: Vec<u8>, opts: &StripOptions) -> Result<Vec<u8>> {
    let mut udtas = Vec::new();
    let mut metas = Vec::new();
    let mut times = Vec::new();
    let mut xmps = Vec::new();
    let mut moov_found = false;
    walk(&d, 0, d.len(), &mut |d, a| match &a.kind {
        b"moov" => moov_found = true,
        b"udta" => udtas.push(a),
        b"meta" => metas.push(a),
        b"mvhd" | b"tkhd" | b"mdhd" => times.push(a),
        b"uuid" if d.get(a.body..a.body + 16) == Some(&XMP_UUID[..]) => xmps.push(a),
        _ => {}
    })?;
    if !moov_found {
        bail!("No movie header (moov) found");
    }

    for u in udtas {
        let items = udta_items(&d, u)?;
        strip_items(&mut d, u, items, opts);
    }
    for m in metas {
        if &d[m.start + 4..m.start + 8] != b"meta" {
            continue;
        }
        let items = meta_items(&d, m)?;
        strip_items(&mut d, m, items, opts);
    }
    if opts.strip_timestamps {
        for t in times {
            zero_times(&mut d, t);
        }
    }
    if opts.strip_xmp {
        for x in xmps {
            free(&mut d, x);
        }
    }
    Ok(d)
}

pub fn inspect_wav(data: &[u8]) -> Result<Vec<MetadataField>> {
    let mut fields = Vec::new();
    if data.len() < 12 || &data[..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return Ok(fields);
    }

    let mut pos = 12usize;
    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let size = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let padded = size + (size & 1);

        if id == b"LIST" && pos + 12 <= data.len() && &data[pos + 8..pos + 12] == b"INFO" {
            let mut info_pos = pos + 12;
            let list_end = pos + 8 + padded;
            while info_pos + 8 <= list_end.min(data.len()) {
                let tag = &data[info_pos..info_pos + 4];
                let tag_size =
                    u32::from_le_bytes(data[info_pos + 4..info_pos + 8].try_into().unwrap())
                        as usize;
                let val_end = (info_pos + 8 + tag_size).min(data.len());
                let val = String::from_utf8_lossy(&data[info_pos + 8..val_end])
                    .trim_end_matches('\0')
                    .to_string();
                let name = String::from_utf8_lossy(tag).into_owned();
                let (cat, risk) = wav_field_classify(&name);
                if !val.is_empty() {
                    fields.push(MetadataField {
                        name,
                        value: val,
                        category: cat,
                        risk,
                    });
                }
                info_pos += 8 + tag_size + (tag_size & 1);
            }
        } else if matches!(
            id,
            b"bext" | b"iXML" | b"aXML" | b"_PMX" | b"id3 " | b"ID3 "
        ) {
            let (name, cat) = match id {
                b"bext" => ("Broadcast extension", MetadataCategory::Author),
                b"_PMX" => ("XMP metadata", MetadataCategory::Xmp),
                b"id3 " | b"ID3 " => ("ID3 tag", MetadataCategory::Other),
                _ => ("XML metadata", MetadataCategory::Other),
            };
            fields.push(MetadataField {
                name: name.into(),
                value: format!("{} bytes", size),
                category: cat,
                risk: RiskLevel::Medium,
            });
        }

        pos += 8 + padded;
    }
    Ok(fields)
}

pub fn strip_wav(data: Vec<u8>) -> Result<Vec<u8>> {
    if data.len() < 12 || &data[..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        bail!("Not a WAV file");
    }

    let mut out = data[..12].to_vec();
    let mut pos = 12usize;

    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let size = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let padded = size + (size & 1);
        let end = (pos + 8 + padded).min(data.len());

        let skip = matches!(
            id,
            b"LIST" | b"id3 " | b"ID3 " | b"bext" | b"aXML" | b"iXML" | b"_PMX"
        );
        if !skip {
            out.extend_from_slice(&data[pos..end]);
        }
        pos = end;
    }

    let new_size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&new_size.to_le_bytes());
    Ok(out)
}

fn wav_field_classify(tag: &str) -> (MetadataCategory, RiskLevel) {
    match tag {
        "IART" | "IENG" | "ICOP" | "IMUS" | "ISTR" => (MetadataCategory::Author, RiskLevel::High),
        "ISFT" | "IARL" => (MetadataCategory::Software, RiskLevel::Medium),
        "ICRD" | "IDIT" => (MetadataCategory::Timestamps, RiskLevel::Low),
        _ => (MetadataCategory::Other, RiskLevel::Low),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::testsupport::{ffmpeg_decodes, ffprobe_tags};
    use crate::presets;

    fn run(src: &[u8], ext: &str, must_have: &[&str]) -> Vec<u8> {
        let before = inspect_mp4(src).unwrap();
        for m in must_have {
            assert!(
                before.iter().any(|f| f.name == *m),
                "missing {m} in {before:?}"
            );
        }
        let out = strip_mp4(src.to_vec(), &presets::max_privacy()).unwrap();
        assert_eq!(out.len(), src.len());
        let after = inspect_mp4(&out).unwrap();
        assert!(after.is_empty(), "{after:?}");
        let s = String::from_utf8_lossy(&out);
        for needle in [
            "Jane Example",
            "Secret Demo",
            "Recorded at home",
            "52.5200",
            "iPhone 15",
        ] {
            assert!(!s.contains(needle), "{needle} still in file");
        }
        if let Some(ok) = ffmpeg_decodes(&out, ext) {
            assert!(ok, "ffmpeg rejected the stripped {ext}");
        }
        if let Some(tags) = ffprobe_tags(&out, ext) {
            assert!(
                !tags.contains("Jane") && !tags.contains("ISO6709") && !tags.contains("2026"),
                "{tags}"
            );
        }
        out
    }

    #[test]
    fn faststart_mp4_still_plays() {
        run(
            include_bytes!("../../tests/fixtures/faststart.mp4"),
            "mp4",
            &["Artist", "Date"],
        );
    }

    #[test]
    fn itunes_m4a_still_plays() {
        run(
            include_bytes!("../../tests/fixtures/itunes.m4a"),
            "m4a",
            &["Artist", "Album"],
        );
    }

    #[test]
    fn iphone_mov_loses_location() {
        let src = include_bytes!("../../tests/fixtures/iphone.mov");
        let before = inspect_mp4(src).unwrap();
        assert!(
            before.iter().any(|f| f.category == MetadataCategory::Gps),
            "{before:?}"
        );
        run(src, "mov", &["ISO6709", "model", "Creation time"]);
    }

    #[test]
    fn keep_quality_keeps_camera_keys() {
        let src = include_bytes!("../../tests/fixtures/iphone.mov");
        let out = strip_mp4(src.to_vec(), &presets::keep_quality()).unwrap();
        let after = inspect_mp4(&out).unwrap();
        assert!(after.iter().any(|f| f.name == "model"), "{after:?}");
        assert!(!after.iter().any(|f| f.category == MetadataCategory::Gps));
        if let Some(ok) = ffmpeg_decodes(&out, "mov") {
            assert!(ok);
        }
    }

    #[test]
    fn heic_like_file_without_moov_is_refused() {
        let mut fake = 24u32.to_be_bytes().to_vec();
        fake.extend_from_slice(b"ftypheic\0\0\0\0mif1heic");
        assert!(strip_mp4(fake, &presets::max_privacy()).is_err());
    }
}
