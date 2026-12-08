use anyhow::{bail, Context, Result};
use id3::frame::Content;
use id3::TagLike;
use std::io::Cursor;
use std::path::Path;

use super::ogg;
use crate::types::{MetadataCategory, MetadataField, RiskLevel, StripOptions};

fn field(
    name: impl Into<String>,
    value: impl Into<String>,
    category: MetadataCategory,
    risk: RiskLevel,
) -> MetadataField {
    MetadataField {
        name: name.into(),
        value: value.into(),
        category,
        risk,
    }
}

fn id3v2_len(d: &[u8], at: usize) -> Option<usize> {
    let h = d.get(at..at + 10)?;
    if &h[..3] != b"ID3" || h[3] == 0xFF || h[4] == 0xFF {
        return None;
    }
    if h[6..10].iter().any(|b| b & 0x80 != 0) {
        return None;
    }
    let size = h[6..10].iter().fold(0usize, |a, b| (a << 7) | *b as usize);
    let footer = if h[5] & 0x10 != 0 { 10 } else { 0 };
    let total = 10 + size + footer;
    if at + total > d.len() {
        return None;
    }
    Some(total)
}

struct Mp3Layout {
    audio_start: usize,
    audio_end: usize,
    v1: Option<usize>,
    ape: Option<(usize, usize)>,
    lyrics: Option<(usize, usize)>,
}

fn mp3_layout(d: &[u8]) -> Mp3Layout {
    let mut start = 0;
    while let Some(n) = id3v2_len(d, start) {
        start += n;
    }
    let mut end = d.len();
    let mut v1 = None;
    if end >= start + 128 && &d[end - 128..end - 125] == b"TAG" {
        v1 = Some(end - 128);
        end -= 128;
        if end >= start + 227 && &d[end - 227..end - 223] == b"TAG+" {
            end -= 227;
            v1 = Some(end);
        }
    }
    let mut lyrics = None;
    if end >= start + 15 && &d[end - 9..end] == b"LYRICS200" {
        if let Some(n) = std::str::from_utf8(&d[end - 15..end - 9])
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
        {
            if end >= start + n + 15 {
                lyrics = Some((end - n - 15, end));
                end -= n + 15;
            }
        }
    }
    let mut ape = None;
    if end >= start + 32 && &d[end - 32..end - 24] == b"APETAGEX" {
        let size = u32::from_le_bytes(d[end - 20..end - 16].try_into().unwrap()) as usize;
        let flags = u32::from_le_bytes(d[end - 12..end - 8].try_into().unwrap());
        let total = size + if flags & 0x8000_0000 != 0 { 32 } else { 0 };
        if total >= 32 && end >= start + total {
            ape = Some((end - total, end));
            end -= total;
        }
    }
    Mp3Layout {
        audio_start: start,
        audio_end: end,
        v1,
        ape,
        lyrics,
    }
}

pub fn classify_id3(id: &str) -> (MetadataCategory, RiskLevel) {
    use MetadataCategory as C;
    use RiskLevel as R;
    match id {
        "TPE1" | "TPE2" | "TPE3" | "TPE4" | "TCOM" | "TEXT" | "TOLY" | "TOPE" | "TCOP" | "TPUB"
        | "TOWN" | "TIPL" | "TMCL" | "IPLS" | "WOAR" | "WCOP" | "WPUB" | "TRSN" | "TRSO"
        | "WORS" => (C::Author, R::High),
        "TYER" | "TDAT" | "TIME" | "TDRC" | "TDRL" | "TDEN" | "TDTG" | "TORY" | "TDOR" | "TRDA" => {
            (C::Timestamps, R::Low)
        }
        "TENC" | "TSSE" | "TFLT" => (C::Software, R::Medium),
        "PRIV" | "UFID" | "GEOB" => (C::Other, R::High),
        "COMM" | "USLT" | "SYLT" | "TXXX" | "WXXX" => (C::Other, R::Medium),
        _ => (C::Other, R::Low),
    }
}

fn id3_label(id: &str) -> &str {
    match id {
        "TPE1" => "Artist",
        "TPE2" => "Album artist",
        "TCOM" => "Composer",
        "TIT2" => "Title",
        "TALB" => "Album",
        "TCON" => "Genre",
        "TRCK" => "Track",
        "TYER" | "TDRC" => "Year",
        "TCOP" => "Copyright",
        "TPUB" => "Publisher",
        "TENC" => "Encoded by",
        "TSSE" => "Encoder settings",
        "COMM" => "Comment",
        "APIC" => "Cover art",
        "PRIV" => "Private frame",
        "TXXX" => "Custom text",
        _ => id,
    }
}

fn frame_value(c: &Content) -> String {
    match c {
        Content::Text(s) | Content::Link(s) => s.replace('\0', ", "),
        Content::ExtendedText(e) => format!("{}: {}", e.description, e.value),
        Content::Comment(c) => c.text.clone(),
        Content::Lyrics(l) => format!("{} characters", l.text.len()),
        Content::Picture(p) => format!("{} image, {} bytes", p.mime_type, p.data.len()),
        Content::Private(p) => format!("{}, {} bytes", p.owner_identifier, p.private_data.len()),
        _ => "present".into(),
    }
}

fn v1_fields(d: &[u8], at: usize) -> Vec<MetadataField> {
    let t = &d[at..at + 128];
    let s = |r: std::ops::Range<usize>| {
        String::from_utf8_lossy(&t[r])
            .trim_matches(|c: char| c == '\0' || c.is_whitespace())
            .to_string()
    };
    let mut out = Vec::new();
    for (name, r, cat, risk) in [
        (
            "ID3v1 title",
            3..33,
            MetadataCategory::Other,
            RiskLevel::Low,
        ),
        (
            "ID3v1 artist",
            33..63,
            MetadataCategory::Author,
            RiskLevel::High,
        ),
        (
            "ID3v1 album",
            63..93,
            MetadataCategory::Other,
            RiskLevel::Low,
        ),
        (
            "ID3v1 year",
            93..97,
            MetadataCategory::Timestamps,
            RiskLevel::Low,
        ),
        (
            "ID3v1 comment",
            97..127,
            MetadataCategory::Other,
            RiskLevel::Medium,
        ),
    ] {
        let v = s(r);
        if !v.is_empty() {
            out.push(field(name, v, cat, risk));
        }
    }
    if out.is_empty() {
        out.push(field(
            "ID3v1 tag",
            "empty",
            MetadataCategory::Other,
            RiskLevel::Low,
        ));
    }
    out
}

pub fn inspect_mp3(d: &[u8]) -> Result<Vec<MetadataField>> {
    let mut fields = Vec::new();
    let layout = mp3_layout(d);
    if layout.audio_start > 0 {
        if let Ok(tag) = id3::Tag::read_from2(Cursor::new(d)) {
            for f in tag.frames() {
                let (cat, risk) = classify_id3(f.id());
                fields.push(field(
                    id3_label(f.id()),
                    frame_value(f.content()),
                    cat,
                    risk,
                ));
            }
        }
    }
    if let Some(at) = layout.v1 {
        fields.extend(v1_fields(d, at));
    }
    if let Some((s, e)) = layout.ape {
        fields.push(field(
            "APE tag",
            format!("{} bytes", e - s),
            MetadataCategory::Other,
            RiskLevel::Medium,
        ));
    }
    if let Some((s, e)) = layout.lyrics {
        fields.push(field(
            "Lyrics3 tag",
            format!("{} bytes", e - s),
            MetadataCategory::Other,
            RiskLevel::Low,
        ));
    }
    Ok(fields)
}

pub fn strip_mp3(d: Vec<u8>, opts: &StripOptions) -> Result<Vec<u8>> {
    let layout = mp3_layout(&d);
    let mut out = Vec::with_capacity(d.len());

    if layout.audio_start > 0 {
        if let Ok(tag) = id3::Tag::read_from2(Cursor::new(&d)) {
            let mut kept = id3::Tag::new();
            for f in tag.frames() {
                if !opts.strips(classify_id3(f.id()).0) {
                    kept.add_frame(f.clone());
                }
            }
            if kept.frames().next().is_some() {
                kept.write_to(&mut out, id3::Version::Id3v24)
                    .context("Failed to write the kept ID3 frames")?;
            }
        }
    }

    out.extend_from_slice(&d[layout.audio_start..layout.audio_end]);

    let drop_tails = opts.strip_author || opts.strip_other;
    if !drop_tails {
        out.extend_from_slice(&d[layout.audio_end..]);
    }
    Ok(out)
}

pub fn classify_vorbis(name: &str) -> (MetadataCategory, RiskLevel) {
    match name.to_uppercase().as_str() {
        "ARTIST" | "ALBUMARTIST" | "ALBUM_ARTIST" | "COMPOSER" | "LYRICIST" | "PERFORMER"
        | "CONTACT" | "COPYRIGHT" | "LICENSE" | "ORGANIZATION" | "AUTHOR" => {
            (MetadataCategory::Author, RiskLevel::High)
        }
        "DATE" | "YEAR" | "ORIGINALDATE" | "CREATION_TIME" => {
            (MetadataCategory::Timestamps, RiskLevel::Low)
        }
        "ENCODER" | "ENCODEDBY" | "ENCODED_BY" | "ENCODER_OPTIONS" | "TOOL" => {
            (MetadataCategory::Software, RiskLevel::Medium)
        }
        "LOCATION" => (MetadataCategory::Gps, RiskLevel::High),
        "COMMENT" | "DESCRIPTION" => (MetadataCategory::Other, RiskLevel::Medium),
        _ => (MetadataCategory::Other, RiskLevel::Low),
    }
}

pub fn inspect_flac(path: &Path) -> Result<Vec<MetadataField>> {
    let tag = metaflac::Tag::read_from_path(path).context("Failed to read FLAC tag")?;
    let mut fields = Vec::new();
    if let Some(vc) = tag.vorbis_comments() {
        for (key, values) in &vc.comments {
            for val in values {
                let (cat, risk) = classify_vorbis(key);
                fields.push(field(key.clone(), val.clone(), cat, risk));
            }
        }
    }
    let pics = tag.pictures().count();
    if pics > 0 {
        fields.push(field(
            "Embedded images",
            format!("{pics} picture(s)"),
            MetadataCategory::Other,
            RiskLevel::Low,
        ));
    }
    Ok(fields)
}

pub fn strip_flac(path: &Path, opts: &StripOptions) -> Result<()> {
    let mut tag = metaflac::Tag::read_from_path(path).context("Failed to read FLAC tag")?;
    let kept: Vec<(String, Vec<String>)> = tag
        .vorbis_comments()
        .map(|vc| {
            vc.comments
                .iter()
                .filter(|(k, _)| !opts.strips(classify_vorbis(k).0))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        })
        .unwrap_or_default();
    tag.remove_blocks(metaflac::BlockType::VorbisComment);
    if !kept.is_empty() {
        let vc = tag.vorbis_comments_mut();
        for (k, v) in kept {
            vc.set(k, v);
        }
    }
    if opts.strip_other {
        tag.remove_blocks(metaflac::BlockType::Picture);
    }
    if opts.strip_software {
        tag.remove_blocks(metaflac::BlockType::Application);
    }
    tag.save().context("Failed to save stripped FLAC tag")?;
    Ok(())
}

pub fn inspect_ogg(data: &[u8]) -> Result<Vec<MetadataField>> {
    Ok(ogg::comments(data)?
        .into_iter()
        .map(|(k, v)| {
            let (cat, risk) = classify_vorbis(&k);
            let v = if k.eq_ignore_ascii_case("METADATA_BLOCK_PICTURE") {
                format!("{} bytes", v.len())
            } else {
                v
            };
            field(k, v, cat, risk)
        })
        .collect())
}

pub fn strip_ogg(data: Vec<u8>, opts: &StripOptions) -> Result<Vec<u8>> {
    ogg::strip(&data, |k| !opts.strips(classify_vorbis(k).0))
}

fn aiff_kind(id: &[u8]) -> Option<(&'static str, MetadataCategory, RiskLevel)> {
    Some(match id {
        b"NAME" => ("Name", MetadataCategory::Other, RiskLevel::Low),
        b"AUTH" => ("Author", MetadataCategory::Author, RiskLevel::High),
        b"(c) " => ("Copyright", MetadataCategory::Author, RiskLevel::High),
        b"ANNO" => ("Annotation", MetadataCategory::Other, RiskLevel::Medium),
        b"COMT" => ("Comments", MetadataCategory::Other, RiskLevel::Medium),
        b"ID3 " | b"ID3!" | b"id3 " => ("ID3 tag", MetadataCategory::Other, RiskLevel::Medium),
        b"APPL" => (
            "Application data",
            MetadataCategory::Software,
            RiskLevel::Low,
        ),
        _ => return None,
    })
}

pub fn inspect_aiff(data: &[u8]) -> Result<Vec<MetadataField>> {
    let mut fields = Vec::new();
    if data.len() < 12 {
        return Ok(fields);
    }
    let mut pos = 12usize;
    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let size = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        if let Some((name, cat, risk)) = aiff_kind(id) {
            let end = (pos + 8 + size).min(data.len());
            let value = if matches!(id, b"NAME" | b"AUTH" | b"(c) " | b"ANNO") {
                String::from_utf8_lossy(&data[pos + 8..end])
                    .trim_matches('\0')
                    .to_string()
            } else {
                format!("{size} bytes")
            };
            fields.push(field(name, value, cat, risk));
        }
        pos += 8 + size + (size & 1);
    }
    Ok(fields)
}

pub fn strip_aiff(data: Vec<u8>, opts: &StripOptions) -> Result<Vec<u8>> {
    if data.len() < 12 || &data[..4] != b"FORM" {
        bail!("Not an AIFF file");
    }
    let mut out = data[..12].to_vec();
    let mut pos = 12usize;
    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let size = u32::from_be_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let end = (pos + 8 + size + (size & 1)).min(data.len());
        let skip = aiff_kind(id)
            .map(|(_, cat, _)| opts.strips(cat))
            .unwrap_or(false);
        if !skip {
            out.extend_from_slice(&data[pos..end]);
        }
        pos = end;
    }
    let new_size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&new_size.to_be_bytes());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets;

    #[test]
    fn mp3_loses_v1_and_v2() {
        let src = include_bytes!("../../tests/fixtures/tagged.mp3").to_vec();
        assert_eq!(&src[src.len() - 128..src.len() - 125], b"TAG");
        let before = inspect_mp3(&src).unwrap();
        assert!(before.iter().any(|f| f.name == "Artist"));
        assert!(before.iter().any(|f| f.name == "ID3v1 artist"));
        let out = strip_mp3(src, &presets::max_privacy()).unwrap();
        assert_ne!(&out[out.len() - 128..out.len() - 125], b"TAG");
        assert!(!out.starts_with(b"ID3"));
        assert!(inspect_mp3(&out).unwrap().is_empty());
        assert!(!String::from_utf8_lossy(&out).contains("Jane"));
        if let Some(ok) = crate::formats::testsupport::ffmpeg_decodes(&out, "mp3") {
            assert!(ok);
        }
    }

    #[test]
    fn mp3_keeps_excluded_frames() {
        let src = include_bytes!("../../tests/fixtures/tagged.mp3").to_vec();
        let mut o = presets::max_privacy();
        o.strip_timestamps = false;
        let out = strip_mp3(src, &o).unwrap();
        let after = inspect_mp3(&out).unwrap();
        assert!(
            after
                .iter()
                .any(|f| f.category == MetadataCategory::Timestamps),
            "{after:?}"
        );
        assert!(!after.iter().any(|f| f.category == MetadataCategory::Author));
    }

    #[test]
    fn tagless_mp3_inspects_cleanly() {
        let src = include_bytes!("../../tests/fixtures/tagged.mp3").to_vec();
        let bare = strip_mp3(src, &presets::max_privacy()).unwrap();
        assert!(inspect_mp3(&bare).unwrap().is_empty());
    }

    #[test]
    fn ape_tag_is_found_and_removed() {
        let src = include_bytes!("../../tests/fixtures/tagged.mp3").to_vec();
        let mut body = strip_mp3(src, &presets::max_privacy()).unwrap();
        let mut ape = b"APETAGEX".to_vec();
        ape.extend_from_slice(&2000u32.to_le_bytes());
        ape.extend_from_slice(&32u32.to_le_bytes());
        ape.extend_from_slice(&0u32.to_le_bytes());
        ape.extend_from_slice(&0u32.to_le_bytes());
        ape.extend_from_slice(&[0u8; 8]);
        body.extend_from_slice(&ape);
        assert!(inspect_mp3(&body)
            .unwrap()
            .iter()
            .any(|f| f.name == "APE tag"));
        let out = strip_mp3(body, &presets::max_privacy()).unwrap();
        assert!(!String::from_utf8_lossy(&out).contains("APETAGEX"));
    }

    #[test]
    fn aiff_keeps_excluded_author() {
        let mut d = b"FORM\0\0\0\0AIFF".to_vec();
        for (id, v) in [
            (
                b"COMM",
                &b"\0\x01\0\0\0\0\0\x10\x40\x0E\xAC\x44\0\0\0\0\0\0"[..],
            ),
            (b"AUTH", b"Jane Example"),
            (b"NAME", b"Demo take"),
        ] {
            d.extend_from_slice(id);
            d.extend_from_slice(&(v.len() as u32).to_be_bytes());
            d.extend_from_slice(v);
            if v.len() & 1 == 1 {
                d.push(0);
            }
        }
        let n = (d.len() - 8) as u32;
        d[4..8].copy_from_slice(&n.to_be_bytes());
        let mut o = presets::max_privacy();
        o.strip_author = false;
        let out = strip_aiff(d, &o).unwrap();
        let after = inspect_aiff(&out).unwrap();
        assert!(after.iter().any(|f| f.name == "Author"));
        assert!(!after.iter().any(|f| f.name == "Name"));
        assert_eq!(
            u32::from_be_bytes(out[4..8].try_into().unwrap()) as usize,
            out.len() - 8
        );
    }
}
