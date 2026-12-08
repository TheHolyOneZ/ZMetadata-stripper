use anyhow::{bail, Result};

use super::crc;

#[derive(Clone)]
struct Page {
    start: usize,
    end: usize,
    flags: u8,
    granule: u64,
    serial: u32,
    seq: u32,
    lacing: Vec<u8>,
    body: usize,
}

fn parse_pages(d: &[u8]) -> Result<Vec<Page>> {
    let mut pages = Vec::new();
    let mut p = 0usize;
    while p < d.len() {
        if d.len() - p < 27 || &d[p..p + 4] != b"OggS" {
            bail!("Ogg page header missing at byte {p}");
        }
        let n = d[p + 26] as usize;
        let lace_end = p + 27 + n;
        if lace_end > d.len() {
            bail!("Ogg page header runs past the end");
        }
        let lacing = d[p + 27..lace_end].to_vec();
        let body_len: usize = lacing.iter().map(|&x| x as usize).sum();
        let end = lace_end + body_len;
        if end > d.len() {
            bail!("Ogg page runs past the end");
        }
        pages.push(Page {
            start: p,
            end,
            flags: d[p + 5],
            granule: u64::from_le_bytes(d[p + 6..p + 14].try_into().unwrap()),
            serial: u32::from_le_bytes(d[p + 14..p + 18].try_into().unwrap()),
            seq: u32::from_le_bytes(d[p + 18..p + 22].try_into().unwrap()),
            lacing,
            body: lace_end,
        });
        p = end;
    }
    Ok(pages)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Codec {
    Vorbis,
    Opus,
}

impl Codec {
    fn headers(self) -> usize {
        match self {
            Codec::Vorbis => 3,
            Codec::Opus => 2,
        }
    }
}

struct Stream {
    serial: u32,
    codec: Codec,
    pages: Vec<usize>,
    header_pages: usize,
    packets: Vec<Vec<u8>>,
}

fn streams(d: &[u8], pages: &[Page]) -> Result<Vec<Stream>> {
    let mut out: Vec<Stream> = Vec::new();
    for (i, pg) in pages.iter().enumerate() {
        if pg.flags & 0x02 != 0 {
            let first = &d[pg.body..pg.end];
            let codec = if first.starts_with(b"\x01vorbis") {
                Some(Codec::Vorbis)
            } else if first.starts_with(b"OpusHead") {
                Some(Codec::Opus)
            } else {
                None
            };
            if let Some(codec) = codec {
                out.push(Stream {
                    serial: pg.serial,
                    codec,
                    pages: vec![i],
                    header_pages: 0,
                    packets: vec![],
                });
            }
        } else if let Some(s) = out.iter_mut().find(|s| s.serial == pg.serial) {
            s.pages.push(i);
        }
    }

    for s in out.iter_mut() {
        let need = s.codec.headers();
        let mut packets: Vec<Vec<u8>> = Vec::new();
        let mut cur: Vec<u8> = Vec::new();
        let mut done_at = None;
        'pages: for (k, &pi) in s.pages.iter().enumerate() {
            let pg = &pages[pi];
            let mut off = pg.body;
            for &l in &pg.lacing {
                cur.extend_from_slice(&d[off..off + l as usize]);
                off += l as usize;
                if l < 255 {
                    packets.push(std::mem::take(&mut cur));
                    if packets.len() == need {
                        if off != pg.end {
                            bail!("Audio data shares a page with the Ogg headers");
                        }
                        done_at = Some(k + 1);
                        break 'pages;
                    }
                }
            }
        }
        let Some(n) = done_at else {
            bail!("Ogg headers are incomplete")
        };
        s.header_pages = n;
        s.packets = packets;
    }
    Ok(out)
}

fn read_comments(packet: &[u8], codec: Codec) -> Option<(Vec<u8>, Vec<String>)> {
    let prefix: &[u8] = match codec {
        Codec::Vorbis => b"\x03vorbis",
        Codec::Opus => b"OpusTags",
    };
    if !packet.starts_with(prefix) {
        return None;
    }
    let mut p = prefix.len();
    let vlen = u32::from_le_bytes(packet.get(p..p + 4)?.try_into().ok()?) as usize;
    p += 4;
    let vendor = packet.get(p..p + vlen)?.to_vec();
    p += vlen;
    let count = u32::from_le_bytes(packet.get(p..p + 4)?.try_into().ok()?) as usize;
    p += 4;
    let mut out = Vec::new();
    for _ in 0..count.min(100_000) {
        let l = u32::from_le_bytes(packet.get(p..p + 4)?.try_into().ok()?) as usize;
        p += 4;
        out.push(String::from_utf8_lossy(packet.get(p..p + l)?).to_string());
        p += l;
    }
    Some((vendor, out))
}

fn write_comments(codec: Codec, vendor: &[u8], comments: &[String]) -> Vec<u8> {
    let mut v = match codec {
        Codec::Vorbis => b"\x03vorbis".to_vec(),
        Codec::Opus => b"OpusTags".to_vec(),
    };
    v.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    v.extend_from_slice(vendor);
    v.extend_from_slice(&(comments.len() as u32).to_le_bytes());
    for c in comments {
        v.extend_from_slice(&(c.len() as u32).to_le_bytes());
        v.extend_from_slice(c.as_bytes());
    }
    if codec == Codec::Vorbis {
        v.push(1);
    }
    v
}

pub fn comments(data: &[u8]) -> Result<Vec<(String, String)>> {
    let pages = parse_pages(data)?;
    let mut out = Vec::new();
    for s in streams(data, &pages)? {
        if let Some((_, list)) = s.packets.get(1).and_then(|p| read_comments(p, s.codec)) {
            for c in list {
                match c.split_once('=') {
                    Some((k, v)) => out.push((k.to_string(), v.to_string())),
                    None => out.push((c.clone(), String::new())),
                }
            }
        }
    }
    Ok(out)
}

fn build_page(
    flags: u8,
    granule: u64,
    serial: u32,
    seq: u32,
    lacing: &[u8],
    body: &[u8],
) -> Vec<u8> {
    let mut v = Vec::with_capacity(27 + lacing.len() + body.len());
    v.extend_from_slice(b"OggS");
    v.push(0);
    v.push(flags);
    v.extend_from_slice(&granule.to_le_bytes());
    v.extend_from_slice(&serial.to_le_bytes());
    v.extend_from_slice(&seq.to_le_bytes());
    v.extend_from_slice(&[0, 0, 0, 0]);
    v.push(lacing.len() as u8);
    v.extend_from_slice(lacing);
    v.extend_from_slice(body);
    let c = crc::ogg(&v);
    v[22..26].copy_from_slice(&c.to_le_bytes());
    v
}

fn paginate(packets: &[Vec<u8>], serial: u32, first_seq: u32) -> Vec<Vec<u8>> {
    let mut segs: Vec<(u8, usize, bool)> = Vec::new();
    let mut offs: Vec<usize> = Vec::new();
    let mut joined = Vec::new();
    for p in packets {
        let base = joined.len();
        joined.extend_from_slice(p);
        let mut left = p.len();
        let mut at = base;
        loop {
            let take = left.min(255);
            let last = take < 255;
            segs.push((take as u8, at, last));
            offs.push(at);
            at += take;
            left -= take;
            if last {
                break;
            }
        }
    }

    let mut pages = Vec::new();
    let mut i = 0;
    let mut seq = first_seq;
    let mut continued = false;
    while i < segs.len() {
        let chunk = &segs[i..(i + 255).min(segs.len())];
        let lacing: Vec<u8> = chunk.iter().map(|s| s.0).collect();
        let start = chunk[0].1;
        let end = chunk.last().map(|s| s.1 + s.0 as usize).unwrap();
        let ends_packet = chunk.iter().any(|s| s.2);
        let granule = if ends_packet { 0 } else { u64::MAX };
        let flags = if continued { 0x01 } else { 0x00 };
        pages.push(build_page(
            flags,
            granule,
            serial,
            seq,
            &lacing,
            &joined[start..end],
        ));
        continued = !chunk.last().unwrap().2;
        seq += 1;
        i += chunk.len();
    }
    pages
}

pub fn strip(data: &[u8], keep: impl Fn(&str) -> bool) -> Result<Vec<u8>> {
    let pages = parse_pages(data)?;
    let streams = streams(data, &pages)?;
    if streams.is_empty() {
        bail!("Only Vorbis and Opus streams are supported");
    }

    struct Plan {
        serial: u32,
        replace_from: usize,
        skip: Vec<usize>,
        new_pages: Vec<Vec<u8>>,
        delta: i64,
        later: Vec<usize>,
    }

    let mut plans = Vec::new();
    for s in &streams {
        let (vendor, list) = read_comments(&s.packets[1], s.codec)
            .ok_or_else(|| anyhow::anyhow!("Comment header is damaged"))?;
        let kept: Vec<String> = list
            .into_iter()
            .filter(|c| keep(c.split_once('=').map(|x| x.0).unwrap_or(c)))
            .collect();
        let mut packets = vec![write_comments(s.codec, &vendor, &kept)];
        if s.codec == Codec::Vorbis {
            packets.push(s.packets[2].clone());
        }
        let first_header = s.pages[1];
        let start_seq = pages[first_header].seq;
        let new_pages = paginate(&packets, s.serial, start_seq);
        let old_count = s.header_pages - 1;
        let delta = new_pages.len() as i64 - old_count as i64;
        plans.push(Plan {
            serial: s.serial,
            replace_from: first_header,
            skip: s.pages[1..s.header_pages].to_vec(),
            new_pages,
            delta,
            later: s.pages[s.header_pages..].to_vec(),
        });
    }

    let mut out = Vec::with_capacity(data.len());
    for (i, pg) in pages.iter().enumerate() {
        if let Some(plan) = plans.iter().find(|p| p.replace_from == i) {
            for np in &plan.new_pages {
                out.extend_from_slice(np);
            }
            continue;
        }
        if plans.iter().any(|p| p.skip.contains(&i)) {
            continue;
        }
        if let Some(plan) = plans
            .iter()
            .find(|p| p.serial == pg.serial && p.later.contains(&i))
        {
            if plan.delta == 0 {
                out.extend_from_slice(&data[pg.start..pg.end]);
            } else {
                let seq = (pg.seq as i64 + plan.delta) as u32;
                out.extend_from_slice(&build_page(
                    pg.flags,
                    pg.granule,
                    pg.serial,
                    seq,
                    &pg.lacing,
                    &data[pg.body..pg.end],
                ));
            }
            continue;
        }
        out.extend_from_slice(&data[pg.start..pg.end]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_crcs(d: &[u8]) {
        for pg in parse_pages(d).unwrap() {
            let mut copy = d[pg.start..pg.end].to_vec();
            let stored = u32::from_le_bytes(copy[22..26].try_into().unwrap());
            copy[22..26].fill(0);
            assert_eq!(crc::ogg(&copy), stored, "bad CRC on page {}", pg.seq);
        }
    }

    fn check_sequence(d: &[u8]) {
        let pages = parse_pages(d).unwrap();
        let mut last: std::collections::HashMap<u32, u32> = Default::default();
        for pg in pages {
            if let Some(prev) = last.get(&pg.serial) {
                assert_eq!(pg.seq, prev + 1);
            }
            last.insert(pg.serial, pg.seq);
        }
    }

    fn run(src: &[u8], ext: &str) {
        let before = comments(src).unwrap();
        assert!(
            before.iter().any(|(k, _)| k.eq_ignore_ascii_case("ARTIST")),
            "{before:?}"
        );
        let out = strip(src, |_| false).unwrap();
        check_crcs(src);
        check_crcs(&out);
        check_sequence(&out);
        assert!(comments(&out).unwrap().is_empty());
        let text = String::from_utf8_lossy(&out);
        assert!(!text.contains("Jane Example"));
        assert!(!text.contains("Secret Demo"));
        if let Some(ok) = crate::formats::testsupport::ffmpeg_decodes(&out, ext) {
            assert!(ok, "ffmpeg rejected the stripped {ext}");
        }
    }

    #[test]
    fn vorbis_is_rebuilt() {
        run(include_bytes!("../../tests/fixtures/tagged.ogg"), "ogg");
    }

    #[test]
    fn opus_is_rebuilt() {
        run(include_bytes!("../../tests/fixtures/tagged.opus"), "opus");
    }

    #[test]
    fn large_comment_spans_pages_and_is_removed() {
        let src = include_bytes!("../../tests/fixtures/tagged.ogg");
        let pages = parse_pages(src).unwrap();
        let s = &streams(src, &pages).unwrap()[0];
        let (vendor, mut list) = read_comments(&s.packets[1], s.codec).unwrap();
        list.push(format!("COMMENT={}", "x".repeat(70_000)));
        let mut packets = vec![
            write_comments(s.codec, &vendor, &list),
            s.packets[2].clone(),
        ];
        let new_pages = paginate(&packets, s.serial, 1);
        assert!(new_pages.len() > 1);
        let mut rebuilt = src[pages[0].start..pages[0].end].to_vec();
        for p in &new_pages {
            rebuilt.extend_from_slice(p);
        }
        let delta = new_pages.len() as i64 - (s.header_pages as i64 - 1);
        for &pi in &s.pages[s.header_pages..] {
            let pg = &pages[pi];
            rebuilt.extend(build_page(
                pg.flags,
                pg.granule,
                pg.serial,
                (pg.seq as i64 + delta) as u32,
                &pg.lacing,
                &src[pg.body..pg.end],
            ));
        }
        packets.clear();
        check_crcs(&rebuilt);
        let out = strip(&rebuilt, |_| false).unwrap();
        check_crcs(&out);
        check_sequence(&out);
        assert!(out.len() < rebuilt.len() - 60_000);
        assert!(comments(&out).unwrap().is_empty());
    }

    #[test]
    fn kept_comments_survive() {
        let src = include_bytes!("../../tests/fixtures/tagged.ogg");
        let out = strip(src, |k| k.eq_ignore_ascii_case("ARTIST")).unwrap();
        let c = comments(&out).unwrap();
        assert_eq!(c.len(), 1);
        assert!(c[0].0.eq_ignore_ascii_case("ARTIST"));
    }
}
