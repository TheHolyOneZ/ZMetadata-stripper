use anyhow::{bail, Result};

use super::crc;
use crate::types::{MetadataCategory, MetadataField, RiskLevel};

const EBML: u32 = 0x1A45_DFA3;
const SEGMENT: u32 = 0x1853_8067;
const SEEK_HEAD: u32 = 0x114D_9B74;
const INFO: u32 = 0x1549_A966;
const TRACKS: u32 = 0x1654_AE6B;
const CLUSTER: u32 = 0x1F43_B675;
const CUES: u32 = 0x1C53_BB6B;
const ATTACHMENTS: u32 = 0x1941_A469;
const CHAPTERS: u32 = 0x1043_A770;
const TAGS: u32 = 0x1254_C367;
const TAG: u32 = 0x7373;
const SIMPLE_TAG: u32 = 0x67C8;
const TAG_NAME: u32 = 0x45A3;
const TAG_STRING: u32 = 0x4487;
const SEEK: u32 = 0x4DBB;
const SEEK_ID: u32 = 0x53AB;
const TITLE: u32 = 0x7BA9;
const DATE_UTC: u32 = 0x4461;
const MUXING_APP: u32 = 0x4D80;
const WRITING_APP: u32 = 0x5741;
const CRC32: u32 = 0xBF;
const VOID: u8 = 0xEC;

const LEVEL1: &[u32] = &[
    SEEK_HEAD,
    INFO,
    TRACKS,
    CLUSTER,
    CUES,
    ATTACHMENTS,
    CHAPTERS,
    TAGS,
];

#[derive(Clone, Copy, Debug)]
struct El {
    id: u32,
    start: usize,
    body: usize,
    end: usize,
}

fn read_id(d: &[u8], p: usize) -> Result<(u32, usize)> {
    let b = *d.get(p).ok_or_else(|| anyhow::anyhow!("EBML ends early"))?;
    let len = b.leading_zeros() as usize + 1;
    if len > 4 {
        bail!("Invalid EBML element ID");
    }
    let s = d
        .get(p..p + len)
        .ok_or_else(|| anyhow::anyhow!("EBML ends early"))?;
    Ok((s.iter().fold(0u32, |a, x| (a << 8) | *x as u32), len))
}

fn read_size(d: &[u8], p: usize) -> Result<(Option<u64>, usize)> {
    let b = *d.get(p).ok_or_else(|| anyhow::anyhow!("EBML ends early"))?;
    let len = b.leading_zeros() as usize + 1;
    if len > 8 {
        bail!("Invalid EBML size");
    }
    let s = d
        .get(p..p + len)
        .ok_or_else(|| anyhow::anyhow!("EBML ends early"))?;
    let mask = if len == 8 { 0 } else { 0xFFu8 >> len };
    let mut v = (s[0] & mask) as u64;
    for x in &s[1..] {
        v = (v << 8) | *x as u64;
    }
    let all_ones = (1u64 << (7 * len)) - 1;
    Ok((if v == all_ones { None } else { Some(v) }, len))
}

fn children(d: &[u8], from: usize, to: usize) -> Result<Vec<El>> {
    let mut out = Vec::new();
    let mut p = from;
    while p < to {
        let (id, il) = read_id(d, p)?;
        let (size, sl) = read_size(d, p + il)?;
        let body = p + il + sl;
        let end = match size {
            Some(s) => body
                .checked_add(s as usize)
                .ok_or_else(|| anyhow::anyhow!("EBML size overflow"))?,
            None => unknown_end(d, body, to)?,
        };
        if end > to {
            bail!("EBML element runs past its parent");
        }
        out.push(El {
            id,
            start: p,
            body,
            end,
        });
        p = end;
    }
    Ok(out)
}

fn unknown_end(d: &[u8], from: usize, to: usize) -> Result<usize> {
    let mut p = from;
    while p < to {
        let (id, il) = read_id(d, p)?;
        if LEVEL1.contains(&id) || id == SEGMENT || id == EBML {
            return Ok(p);
        }
        let (size, sl) = read_size(d, p + il)?;
        let Some(s) = size else {
            bail!("Nested element of unknown size")
        };
        p = p + il + sl + s as usize;
    }
    Ok(to.min(p))
}

fn segments(d: &[u8]) -> Result<Vec<El>> {
    let top = children(d, 0, d.len())?;
    if top.first().map(|e| e.id) != Some(EBML) {
        bail!("Not a Matroska or WebM file");
    }
    Ok(top.into_iter().filter(|e| e.id == SEGMENT).collect())
}

fn void(d: &mut [u8], start: usize, end: usize) {
    let total = end - start;
    if total < 2 {
        return;
    }
    let len = if total >= 9 { 8 } else { total - 1 };
    let payload = (total - 1 - len) as u64;
    d[start] = VOID;
    for i in 0..len {
        d[start + 1 + i] = (payload >> (8 * (len - 1 - i))) as u8;
    }
    d[start + 1] |= 0x80u8 >> (len - 1);
    d[start + 1 + len..end].fill(0);
}

fn fix_crc(d: &mut [u8], parent: El) -> Result<()> {
    let kids = children(d, parent.body, parent.end)?;
    if let Some(first) = kids.first() {
        if first.id == CRC32 && first.end - first.body == 4 {
            let c = crc::ieee(&d[first.end..parent.end]);
            d[first.body..first.end].copy_from_slice(&c.to_le_bytes());
        }
    }
    Ok(())
}

fn text(d: &[u8], e: El) -> String {
    String::from_utf8_lossy(&d[e.body..e.end])
        .trim_end_matches('\0')
        .trim()
        .to_string()
}

struct SimpleTag {
    el: El,
    name: String,
    value: String,
}

fn simple_tags(d: &[u8], tags: El) -> Result<Vec<SimpleTag>> {
    let mut out = Vec::new();
    for tag in children(d, tags.body, tags.end)?
        .into_iter()
        .filter(|e| e.id == TAG)
    {
        for st in children(d, tag.body, tag.end)?
            .into_iter()
            .filter(|e| e.id == SIMPLE_TAG)
        {
            let kids = children(d, st.body, st.end)?;
            let name = kids
                .iter()
                .find(|k| k.id == TAG_NAME)
                .map(|k| text(d, *k))
                .unwrap_or_default();
            let value = kids
                .iter()
                .find(|k| k.id == TAG_STRING)
                .map(|k| text(d, *k))
                .unwrap_or_default();
            out.push(SimpleTag {
                el: st,
                name,
                value,
            });
        }
    }
    Ok(out)
}

pub fn classify_tag(name: &str) -> (MetadataCategory, RiskLevel) {
    match name.to_uppercase().as_str() {
        "ARTIST" | "ALBUM_ARTIST" | "ALBUMARTIST" | "COMPOSER" | "LYRICIST" | "COPYRIGHT"
        | "AUTHOR" | "PERFORMER" | "PUBLISHER" | "DIRECTOR" | "PRODUCER" => {
            (MetadataCategory::Author, RiskLevel::High)
        }
        "DATE" | "DATE_RECORDED" | "DATE_RELEASED" | "DATE_ENCODED" | "DATE_TAGGED"
        | "CREATION_TIME" | "YEAR" => (MetadataCategory::Timestamps, RiskLevel::Low),
        "ENCODER" | "ENCODED_BY" | "ENCODER_SETTINGS" | "WRITING_APP" | "HANDLER_NAME"
        | "VENDOR_ID" => (MetadataCategory::Software, RiskLevel::Medium),
        "LOCATION" | "RECORDING_LOCATION" | "COM.APPLE.QUICKTIME.LOCATION.ISO6709" => {
            (MetadataCategory::Gps, RiskLevel::Critical)
        }
        "COMMENT" | "DESCRIPTION" | "SYNOPSIS" | "KEYWORDS" => {
            (MetadataCategory::Other, RiskLevel::Medium)
        }
        _ => (MetadataCategory::Other, RiskLevel::Low),
    }
}

fn date_utc(d: &[u8], e: El) -> Option<String> {
    let b = d.get(e.body..e.end)?;
    if b.len() != 8 {
        return None;
    }
    let ns = i64::from_be_bytes(b.try_into().ok()?);
    let base = chrono::DateTime::parse_from_rfc3339("2001-01-01T00:00:00Z").ok()?;
    let t = base + chrono::Duration::nanoseconds(ns);
    Some(t.format("%Y-%m-%d %H:%M:%S UTC").to_string())
}

pub fn inspect(d: &[u8]) -> Result<Vec<MetadataField>> {
    let mut fields = Vec::new();
    for seg in segments(d)? {
        for el in children(d, seg.body, seg.end)? {
            match el.id {
                INFO => {
                    for k in children(d, el.body, el.end)? {
                        let (name, cat, risk) = match k.id {
                            TITLE => ("Title", MetadataCategory::Other, RiskLevel::Medium),
                            MUXING_APP => {
                                ("Muxing app", MetadataCategory::Software, RiskLevel::Medium)
                            }
                            WRITING_APP => {
                                ("Writing app", MetadataCategory::Software, RiskLevel::Medium)
                            }
                            DATE_UTC => ("Date", MetadataCategory::Timestamps, RiskLevel::Low),
                            _ => continue,
                        };
                        let value = if k.id == DATE_UTC {
                            date_utc(d, k).unwrap_or_default()
                        } else {
                            text(d, k)
                        };
                        if !value.is_empty() {
                            fields.push(MetadataField {
                                name: name.into(),
                                value,
                                category: cat,
                                risk,
                            });
                        }
                    }
                }
                TAGS => {
                    for st in simple_tags(d, el)? {
                        if st.name.is_empty() {
                            continue;
                        }
                        let (category, risk) = classify_tag(&st.name);
                        fields.push(MetadataField {
                            name: st.name,
                            value: st.value,
                            category,
                            risk,
                        });
                    }
                }
                _ => {}
            }
        }
    }
    Ok(fields)
}

pub fn strip(mut d: Vec<u8>, strips: impl Fn(MetadataCategory) -> bool) -> Result<Vec<u8>> {
    for seg in segments(&d)? {
        let kids = children(&d, seg.body, seg.end)?;
        let mut tags_removed = false;

        for el in kids.iter().filter(|e| e.id == TAGS) {
            let list = simple_tags(&d, *el)?;
            let drop: Vec<&SimpleTag> = list
                .iter()
                .filter(|t| strips(classify_tag(&t.name).0))
                .collect();
            if drop.len() == list.len() {
                void(&mut d, el.start, el.end);
                tags_removed = true;
            } else if !drop.is_empty() {
                let ranges: Vec<(usize, usize)> =
                    drop.iter().map(|t| (t.el.start, t.el.end)).collect();
                for (s, e) in ranges {
                    void(&mut d, s, e);
                }
                fix_crc(&mut d, *el)?;
            }
        }

        for el in kids.iter().filter(|e| e.id == INFO) {
            let mut touched = false;
            for k in children(&d, el.body, el.end)? {
                match k.id {
                    TITLE if strips(MetadataCategory::Other) => {
                        void(&mut d, k.start, k.end);
                        touched = true;
                    }
                    DATE_UTC if strips(MetadataCategory::Timestamps) => {
                        void(&mut d, k.start, k.end);
                        touched = true;
                    }
                    MUXING_APP | WRITING_APP if strips(MetadataCategory::Software) => {
                        d[k.body..k.end].fill(0);
                        touched = true;
                    }
                    _ => {}
                }
            }
            if touched {
                fix_crc(&mut d, *el)?;
            }
        }

        if tags_removed {
            for el in kids.iter().filter(|e| e.id == SEEK_HEAD) {
                let mut touched = false;
                for seek in children(&d, el.body, el.end)?
                    .into_iter()
                    .filter(|e| e.id == SEEK)
                {
                    let points_at_tags = children(&d, seek.body, seek.end)?
                        .iter()
                        .any(|k| k.id == SEEK_ID && d[k.body..k.end] == TAGS.to_be_bytes());
                    if points_at_tags {
                        void(&mut d, seek.start, seek.end);
                        touched = true;
                    }
                }
                if touched {
                    fix_crc(&mut d, *el)?;
                }
            }
        }
    }
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(src: &[u8], ext: &str) {
        let before = inspect(src).unwrap();
        assert!(
            before.iter().any(|f| f.name.eq_ignore_ascii_case("ARTIST")),
            "{before:?}"
        );
        assert!(before.iter().any(|f| f.name == "Muxing app"), "{before:?}");
        let out = strip(src.to_vec(), |_| true).unwrap();
        assert_eq!(out.len(), src.len());
        let after = inspect(&out).unwrap();
        assert!(after.is_empty(), "{after:?}");
        let s = String::from_utf8_lossy(&out);
        assert!(!s.contains("Jane Example"));
        assert!(!s.contains("Secret Demo"));
        assert!(!s.contains("Lavf"));
        if let Some(ok) = crate::formats::testsupport::ffmpeg_decodes(&out, ext) {
            assert!(ok, "ffmpeg rejected the stripped {ext}");
        }
        if let Some(tags) = crate::formats::testsupport::ffprobe_tags(&out, ext) {
            assert!(!tags.contains("Jane"), "{tags}");
        }
    }

    #[test]
    fn mkv_tags_become_void() {
        run(include_bytes!("../../tests/fixtures/tagged.mkv"), "mkv");
    }

    #[test]
    fn webm_tags_become_void() {
        run(include_bytes!("../../tests/fixtures/tagged.webm"), "webm");
    }

    #[test]
    fn void_sizes_are_exact() {
        for total in 2..40 {
            let mut d = vec![0x55u8; total];
            void(&mut d, 0, total);
            let (id, il) = read_id(&d, 0).unwrap();
            let (size, sl) = read_size(&d, il).unwrap();
            assert_eq!(id, VOID as u32);
            assert_eq!(il + sl + size.unwrap() as usize, total);
        }
    }

    #[test]
    fn kept_dates_stay() {
        let src = include_bytes!("../../tests/fixtures/tagged.mkv");
        let out = strip(src.to_vec(), |c| c != MetadataCategory::Timestamps).unwrap();
        let after = inspect(&out).unwrap();
        assert!(
            after.iter().any(|f| f.name.eq_ignore_ascii_case("DATE")),
            "{after:?}"
        );
        assert!(!after.iter().any(|f| f.name.eq_ignore_ascii_case("ARTIST")));
    }
}
