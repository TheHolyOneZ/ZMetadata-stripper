use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use bytes::Bytes;
use img_parts::jpeg::{Jpeg, JpegSegment};
use img_parts::png::{Png, PngChunk};
use std::io::Cursor;

use super::exif::{self, Container};
use crate::types::{MetadataCategory, MetadataField, RiskLevel, StripOptions};

const APP0: u8 = 0xE0;
const APP1: u8 = 0xE1;
const APP2: u8 = 0xE2;
const APP13: u8 = 0xED;
const APP14: u8 = 0xEE;
const COM: u8 = 0xFE;

const EXIF_PREFIX: &[u8] = b"Exif\0\0";
const XMP_PREFIX: &[u8] = b"http://ns.adobe.com/xap/1.0/";
const XMP_EXT_PREFIX: &[u8] = b"http://ns.adobe.com/xmp/extension/";
const ICC_PREFIX: &[u8] = b"ICC_PROFILE\0";

fn field(
    name: &str,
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

fn jpeg_trailer(d: &[u8]) -> Option<(usize, usize)> {
    let mut p = 2usize;
    while p + 4 <= d.len() {
        if d[p] != 0xFF {
            return None;
        }
        let m = d[p + 1];
        if m == 0xFF {
            p += 1;
            continue;
        }
        if m == 0xD8 || (0xD0..=0xD7).contains(&m) || m == 0x01 {
            p += 2;
            continue;
        }
        if m == 0xD9 {
            return None;
        }
        let len = u16::from_be_bytes([d[p + 2], d[p + 3]]) as usize;
        p += 2 + len;
        if m == 0xDA {
            break;
        }
    }
    let mut i = p;
    while i + 1 < d.len() {
        if d[i] == 0xFF && d[i + 1] == 0xD9 {
            let end = i + 2;
            return if end < d.len() {
                Some((end, d.len()))
            } else {
                None
            };
        }
        i += 1;
    }
    None
}

pub fn inspect_jpeg(data: &[u8]) -> Result<Vec<MetadataField>> {
    let mut fields = exif::fields_from_container(data);
    let jpeg = Jpeg::from_bytes(Bytes::from(data.to_vec())).context("Failed to parse JPEG")?;
    let trailer = jpeg_trailer(data);

    for seg in jpeg.segments() {
        let c = seg.contents();
        match seg.marker() {
            APP1 if c.starts_with(XMP_PREFIX) => {
                let xmp = String::from_utf8_lossy(&c[XMP_PREFIX.len()..]).to_string();
                fields.extend(xmp_fields(&xmp));
            }
            APP1 if c.starts_with(XMP_EXT_PREFIX) => {
                fields.push(field(
                    "Extended XMP",
                    format!("{} bytes", c.len()),
                    MetadataCategory::Xmp,
                    RiskLevel::Medium,
                ));
            }
            APP2 if c.starts_with(ICC_PREFIX) => {
                if !fields.iter().any(|f| f.name == "ICC profile") {
                    fields.push(field(
                        "ICC profile",
                        "Colour profile",
                        MetadataCategory::Software,
                        RiskLevel::Low,
                    ));
                }
            }
            APP13 => {
                fields.push(field(
                    "IPTC / Photoshop block",
                    format!("{} bytes", c.len()),
                    MetadataCategory::Iptc,
                    RiskLevel::High,
                ));
            }
            COM => {
                let text = String::from_utf8_lossy(c)
                    .trim_matches(char::from(0))
                    .trim()
                    .to_string();
                if !text.is_empty() {
                    fields.push(field(
                        "Comment",
                        text,
                        MetadataCategory::Other,
                        RiskLevel::Medium,
                    ));
                }
            }
            m if (0xE3..=0xEC).contains(&m) || m == 0xEF => {
                fields.push(field(
                    &format!("APP{} segment", m - 0xE0),
                    format!("{} bytes", c.len()),
                    MetadataCategory::Other,
                    RiskLevel::Low,
                ));
            }
            _ => {}
        }
    }

    if let Some((s, e)) = trailer {
        fields.push(field(
            "Data after the image",
            format!("{} bytes (often extra preview or depth images)", e - s),
            MetadataCategory::Other,
            RiskLevel::Medium,
        ));
    }

    Ok(fields)
}

fn keep_jpeg_segment(seg: &JpegSegment, opts: &StripOptions) -> bool {
    let c = seg.contents();
    match seg.marker() {
        APP0 | APP14 => true,
        APP1 if c.starts_with(XMP_PREFIX) || c.starts_with(XMP_EXT_PREFIX) => !opts.strip_xmp,
        APP1 => false,
        APP2 if c.starts_with(ICC_PREFIX) => !opts.strip_icc,
        APP2 => !opts.strip_other,
        APP13 => !opts.strip_iptc,
        COM => !opts.strip_other,
        m if (0xE3..=0xEC).contains(&m) || m == 0xEF => !opts.strip_other,
        _ => true,
    }
}

pub fn strip_jpeg(data: Vec<u8>, opts: &StripOptions) -> Result<Vec<u8>> {
    let trailer = if opts.strip_other {
        jpeg_trailer(&data)
    } else {
        None
    };
    let mut jpeg = Jpeg::from_bytes(Bytes::from(data)).context("Failed to parse JPEG")?;

    let exif_tiff = jpeg
        .segments()
        .iter()
        .find(|s| s.marker() == APP1 && s.contents().starts_with(EXIF_PREFIX))
        .map(|s| s.contents()[EXIF_PREFIX.len()..].to_vec());

    jpeg.segments_mut()
        .retain(|seg| keep_jpeg_segment(seg, opts));

    if let Some(tiff) = exif_tiff {
        if let Some(clean) = exif::clean_tiff_block(&tiff, opts) {
            let mut contents = EXIF_PREFIX.to_vec();
            contents.extend_from_slice(&clean);
            let pos = jpeg
                .segments()
                .iter()
                .position(|s| s.marker() != APP0)
                .unwrap_or(0);
            jpeg.segments_mut().insert(
                pos,
                JpegSegment::new_with_contents(APP1, Bytes::from(contents)),
            );
        }
    }

    let mut out = Vec::new();
    jpeg.encoder()
        .write_to(&mut out)
        .context("Failed to encode JPEG")?;
    if let Some((s, e)) = trailer {
        let drop = e - s;
        out.truncate(out.len().saturating_sub(drop));
    }
    Ok(out)
}

fn png_text(kind: &[u8; 4], raw: &[u8]) -> Option<(String, String)> {
    let null = raw.iter().position(|&b| b == 0)?;
    let key = String::from_utf8_lossy(&raw[..null]).to_string();
    let rest = &raw[null + 1..];
    let value = match kind {
        b"tEXt" => String::from_utf8_lossy(rest).to_string(),
        b"zTXt" => "compressed text".to_string(),
        _ => {
            if rest.len() < 2 {
                return Some((key, String::new()));
            }
            let compressed = rest[0] == 1;
            let after = &rest[2..];
            let lang_end = after.iter().position(|&b| b == 0).unwrap_or(after.len());
            let after = after.get(lang_end + 1..).unwrap_or(&[]);
            let tr_end = after.iter().position(|&b| b == 0).unwrap_or(after.len());
            let text = after.get(tr_end + 1..).unwrap_or(&[]);
            if compressed {
                "compressed text".to_string()
            } else {
                String::from_utf8_lossy(text).to_string()
            }
        }
    };
    Some((key, value))
}

pub fn classify_png_key(key: &str) -> (MetadataCategory, RiskLevel) {
    let k = key.to_lowercase();
    if k == "xml:com.adobe.xmp" {
        return (MetadataCategory::Xmp, RiskLevel::Medium);
    }
    if k.starts_with("raw profile type") {
        return (MetadataCategory::Other, RiskLevel::High);
    }
    if k.starts_with("date:") || k == "creation time" {
        return (MetadataCategory::Timestamps, RiskLevel::Low);
    }
    classify_field(key, "")
}

fn short(s: &str) -> String {
    let t = s.trim();
    if t.chars().count() > 160 {
        format!("{}…", t.chars().take(160).collect::<String>())
    } else {
        t.to_string()
    }
}

pub fn inspect_png(data: &[u8]) -> Result<Vec<MetadataField>> {
    let mut fields = Vec::new();
    let png = Png::from_bytes(Bytes::from(data.to_vec())).context("Failed to parse PNG")?;

    for chunk in png.chunks() {
        let kind = chunk.kind();
        match &kind {
            b"tEXt" | b"zTXt" | b"iTXt" => {
                if let Some((key, val)) = png_text(&kind, chunk.contents()) {
                    let (cat, risk) = classify_png_key(&key);
                    let value = if cat == MetadataCategory::Xmp {
                        format!("{} bytes", val.len())
                    } else {
                        short(&val)
                    };
                    fields.push(field(&key, value, cat, risk));
                }
            }
            b"eXIf" => fields.extend(exif::fields_from_tiff(chunk.contents())),
            b"iCCP" => fields.push(field(
                "ICC profile",
                "Colour profile",
                MetadataCategory::Software,
                RiskLevel::Low,
            )),
            b"tIME" => {
                let c = chunk.contents();
                if c.len() == 7 {
                    let year = u16::from_be_bytes([c[0], c[1]]);
                    fields.push(field(
                        "Last modified",
                        format!(
                            "{year:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                            c[2], c[3], c[4], c[5], c[6]
                        ),
                        MetadataCategory::Timestamps,
                        RiskLevel::Low,
                    ));
                }
            }
            b"caBX" => fields.push(field(
                "Content credentials",
                "C2PA manifest",
                MetadataCategory::Other,
                RiskLevel::Medium,
            )),
            _ => {}
        }
    }
    Ok(fields)
}

pub fn strip_png(data: Vec<u8>, opts: &StripOptions) -> Result<Vec<u8>> {
    let mut png = Png::from_bytes(Bytes::from(data)).context("Failed to parse PNG")?;

    let mut out_chunks = Vec::with_capacity(png.chunks().len());
    for c in png.chunks().iter() {
        let kind = c.kind();
        match &kind {
            b"tEXt" | b"zTXt" | b"iTXt" => {
                let keep = png_text(&kind, c.contents())
                    .map(|(k, _)| !opts.strips(classify_png_key(&k).0))
                    .unwrap_or(!opts.strip_other);
                if keep {
                    out_chunks.push(c.clone());
                }
            }
            b"eXIf" => {
                if let Some(clean) = exif::clean_tiff_block(c.contents(), opts) {
                    out_chunks.push(PngChunk::new(*b"eXIf", Bytes::from(clean)));
                }
            }
            b"iCCP" => {
                if !opts.strip_icc {
                    out_chunks.push(c.clone());
                }
            }
            b"tIME" => {
                if !opts.strip_timestamps {
                    out_chunks.push(c.clone());
                }
            }
            b"caBX" => {
                if !opts.strip_other {
                    out_chunks.push(c.clone());
                }
            }
            _ => out_chunks.push(c.clone()),
        }
    }
    *png.chunks_mut() = out_chunks;

    let mut out = Vec::new();
    png.encoder()
        .write_to(&mut out)
        .context("Failed to encode PNG")?;
    Ok(out)
}

struct RiffChunk {
    kind: [u8; 4],
    start: usize,
    end: usize,
    payload: (usize, usize),
}

fn riff_chunks(data: &[u8]) -> Result<Vec<RiffChunk>> {
    if data.len() < 12 || &data[..4] != b"RIFF" || &data[8..12] != b"WEBP" {
        bail!("Not a WebP file");
    }
    let mut out = Vec::new();
    let mut pos = 12usize;
    while pos + 8 <= data.len() {
        let kind: [u8; 4] = data[pos..pos + 4].try_into().unwrap();
        let size = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let pend = pos + 8 + size;
        if pend > data.len() {
            bail!("WebP chunk runs past the end of the file");
        }
        let end = (pend + (size & 1)).min(data.len());
        out.push(RiffChunk {
            kind,
            start: pos,
            end,
            payload: (pos + 8, pend),
        });
        pos = end;
    }
    Ok(out)
}

fn webp_exif_tiff(payload: &[u8]) -> &[u8] {
    payload.strip_prefix(EXIF_PREFIX).unwrap_or(payload)
}

pub fn inspect_webp(data: &[u8]) -> Result<Vec<MetadataField>> {
    let mut fields = Vec::new();
    for c in riff_chunks(data)? {
        let payload = &data[c.payload.0..c.payload.1];
        match &c.kind {
            b"EXIF" => fields.extend(exif::fields_from_tiff(webp_exif_tiff(payload))),
            b"XMP " => fields.extend(xmp_fields(&String::from_utf8_lossy(payload))),
            b"ICCP" => fields.push(field(
                "ICC profile",
                "Colour profile",
                MetadataCategory::Software,
                RiskLevel::Low,
            )),
            _ => {}
        }
    }
    Ok(fields)
}

pub fn strip_webp(data: Vec<u8>, opts: &StripOptions) -> Result<Vec<u8>> {
    let chunks = riff_chunks(&data)?;
    let mut output = data[..12].to_vec();
    let mut vp8x_at: Option<usize> = None;
    let (mut has_exif, mut has_xmp, mut has_icc) = (false, false, false);

    for c in &chunks {
        let payload = &data[c.payload.0..c.payload.1];
        match &c.kind {
            b"EXIF" => {
                if let Some(clean) = exif::clean_tiff_block(webp_exif_tiff(payload), opts) {
                    output.extend_from_slice(b"EXIF");
                    output.extend_from_slice(&(clean.len() as u32).to_le_bytes());
                    output.extend_from_slice(&clean);
                    if clean.len() & 1 == 1 {
                        output.push(0);
                    }
                    has_exif = true;
                }
            }
            b"XMP " => {
                if !opts.strip_xmp {
                    output.extend_from_slice(&data[c.start..c.end]);
                    has_xmp = true;
                }
            }
            b"ICCP" => {
                if !opts.strip_icc {
                    output.extend_from_slice(&data[c.start..c.end]);
                    has_icc = true;
                }
            }
            b"VP8X" => {
                vp8x_at = Some(output.len());
                output.extend_from_slice(&data[c.start..c.end]);
            }
            _ => output.extend_from_slice(&data[c.start..c.end]),
        }
    }

    if let Some(at) = vp8x_at {
        let flags = &mut output[at + 8];
        *flags &= !(0x20 | 0x08 | 0x04);
        if has_icc {
            *flags |= 0x20;
        }
        if has_exif {
            *flags |= 0x08;
        }
        if has_xmp {
            *flags |= 0x04;
        }
    }

    let new_size = (output.len() - 8) as u32;
    output[4..8].copy_from_slice(&new_size.to_le_bytes());
    Ok(output)
}

pub fn inspect_tiff(data: &[u8]) -> Result<Vec<MetadataField>> {
    let mut fields = exif::fields_from_container(data);
    fields.retain(|f| f.name != "Embedded thumbnail");
    Ok(fields)
}

pub fn strip_tiff(mut data: Vec<u8>, opts: &StripOptions) -> Result<Vec<u8>> {
    if data.len() >= 4 && (data[2..4] == [0x2B, 0x00] || data[2..4] == [0x00, 0x2B]) {
        bail!("BigTIFF files are not supported yet");
    }
    exif::filter_in_place(&mut data, Container::Tiff, opts)
        .context("Could not read the TIFF directories")?;
    Ok(data)
}

pub fn strip_bmp(data: Vec<u8>) -> Result<Vec<u8>> {
    if data.len() < 14 || &data[..2] != b"BM" {
        bail!("Not a BMP file");
    }
    Ok(data)
}

enum GifBlock {
    Keep(usize, usize),
    Comment(usize, usize, String),
    App(usize, usize, String),
}

fn sub_blocks_end(d: &[u8], mut p: usize) -> Result<usize> {
    loop {
        let n = *d
            .get(p)
            .ok_or_else(|| anyhow::anyhow!("GIF ends inside a block"))? as usize;
        p += 1;
        if n == 0 {
            return Ok(p);
        }
        p += n;
        if p > d.len() {
            bail!("GIF ends inside a block");
        }
    }
}

fn sub_blocks_data(d: &[u8], mut p: usize, end: usize) -> Vec<u8> {
    let mut out = Vec::new();
    while p < end {
        let n = d[p] as usize;
        p += 1;
        if n == 0 || p + n > end {
            break;
        }
        out.extend_from_slice(&d[p..p + n]);
        p += n;
    }
    out
}

fn gif_blocks(d: &[u8]) -> Result<(usize, Vec<GifBlock>)> {
    if d.len() < 13 || !(d.starts_with(b"GIF87a") || d.starts_with(b"GIF89a")) {
        bail!("Not a GIF file");
    }
    let flags = d[10];
    let mut p = 13usize;
    if flags & 0x80 != 0 {
        p += 3 * (1usize << ((flags & 0x07) + 1));
    }
    let header_end = p;
    let mut blocks = Vec::new();
    loop {
        let b = *d
            .get(p)
            .ok_or_else(|| anyhow::anyhow!("GIF has no trailer"))?;
        match b {
            0x3B => {
                blocks.push(GifBlock::Keep(p, p + 1));
                break;
            }
            0x21 => {
                let label = *d
                    .get(p + 1)
                    .ok_or_else(|| anyhow::anyhow!("GIF truncated"))?;
                let end = sub_blocks_end(d, p + 2)?;
                match label {
                    0xFE => {
                        let text =
                            String::from_utf8_lossy(&sub_blocks_data(d, p + 2, end)).to_string();
                        blocks.push(GifBlock::Comment(p, end, text));
                    }
                    0xFF => {
                        let id = d
                            .get(p + 3..p + 14)
                            .map(|s| String::from_utf8_lossy(s).to_string())
                            .unwrap_or_default();
                        blocks.push(GifBlock::App(p, end, id));
                    }
                    _ => blocks.push(GifBlock::Keep(p, end)),
                }
                p = end;
            }
            0x2C => {
                let f = *d
                    .get(p + 9)
                    .ok_or_else(|| anyhow::anyhow!("GIF truncated"))?;
                let mut q = p + 10;
                if f & 0x80 != 0 {
                    q += 3 * (1usize << ((f & 0x07) + 1));
                }
                let end = sub_blocks_end(d, q + 1)?;
                blocks.push(GifBlock::Keep(p, end));
                p = end;
            }
            _ => bail!("Unexpected block in GIF"),
        }
    }
    Ok((header_end, blocks))
}

fn is_animation_app(id: &str) -> bool {
    id.starts_with("NETSCAPE2.0") || id.starts_with("ANIMEXTS1.0")
}

pub fn inspect_gif(data: &[u8]) -> Result<Vec<MetadataField>> {
    let mut fields = Vec::new();
    let (_, blocks) = gif_blocks(data)?;
    for b in blocks {
        match b {
            GifBlock::Comment(_, _, text) => {
                fields.push(field(
                    "GIF comment",
                    short(&text),
                    MetadataCategory::Other,
                    RiskLevel::Medium,
                ));
            }
            GifBlock::App(_, _, id) if id.starts_with("XMP DataXMP") => {
                fields.push(field(
                    "XMP metadata",
                    "present",
                    MetadataCategory::Xmp,
                    RiskLevel::Medium,
                ));
            }
            GifBlock::App(_, _, id) if id.starts_with("ICCRGBG1012") => {
                fields.push(field(
                    "ICC profile",
                    "Colour profile",
                    MetadataCategory::Software,
                    RiskLevel::Low,
                ));
            }
            GifBlock::App(_, _, id) if !is_animation_app(&id) => {
                fields.push(field(
                    "Application data",
                    id.trim().to_string(),
                    MetadataCategory::Software,
                    RiskLevel::Low,
                ));
            }
            _ => {}
        }
    }
    Ok(fields)
}

pub fn strip_gif(data: Vec<u8>, opts: &StripOptions) -> Result<Vec<u8>> {
    let (header_end, blocks) = gif_blocks(&data)?;
    let mut out = data[..header_end].to_vec();
    for b in blocks {
        let (s, e, keep) = match &b {
            GifBlock::Keep(s, e) => (*s, *e, true),
            GifBlock::Comment(s, e, _) => (*s, *e, !opts.strip_other),
            GifBlock::App(s, e, id) => {
                let keep = if is_animation_app(id) {
                    true
                } else if id.starts_with("XMP DataXMP") {
                    !opts.strip_xmp
                } else if id.starts_with("ICCRGBG1012") {
                    !opts.strip_icc
                } else {
                    !opts.strip_software
                };
                (*s, *e, keep)
            }
        };
        if keep {
            out.extend_from_slice(&data[s..e]);
        }
    }
    Ok(out)
}

pub fn thumbnail_b64(data: &[u8]) -> Option<String> {
    if data.len() > 80 * 1024 * 1024 {
        return None;
    }
    let img = image::ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let mut thumb = img.thumbnail(112, 112);
    if let Ok(e) = ::exif::Reader::new().read_from_container(&mut Cursor::new(data)) {
        if let Some(o) = e
            .get_field(::exif::Tag::Orientation, ::exif::In::PRIMARY)
            .and_then(|f| f.value.get_uint(0))
            .and_then(|v| image::metadata::Orientation::from_exif(v as u8))
        {
            thumb.apply_orientation(o);
        }
    }
    let rgb = thumb.to_rgb8();
    let mut out = Cursor::new(Vec::new());
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 78);
    rgb.write_with_encoder(enc).ok()?;
    Some(STANDARD.encode(out.into_inner()))
}

pub fn xmp_fields(xmp: &str) -> Vec<MetadataField> {
    let mut out = Vec::new();
    for (key, label, cat, risk) in [
        (
            "exif:GPSLatitude",
            "XMP GPS latitude",
            MetadataCategory::Gps,
            RiskLevel::Critical,
        ),
        (
            "exif:GPSLongitude",
            "XMP GPS longitude",
            MetadataCategory::Gps,
            RiskLevel::Critical,
        ),
        (
            "dc:creator",
            "XMP creator",
            MetadataCategory::Author,
            RiskLevel::High,
        ),
        (
            "dc:rights",
            "XMP rights",
            MetadataCategory::Author,
            RiskLevel::High,
        ),
        (
            "xmp:CreatorTool",
            "XMP creator tool",
            MetadataCategory::Software,
            RiskLevel::Medium,
        ),
        (
            "xmp:CreateDate",
            "XMP create date",
            MetadataCategory::Timestamps,
            RiskLevel::Low,
        ),
        (
            "xmp:ModifyDate",
            "XMP modify date",
            MetadataCategory::Timestamps,
            RiskLevel::Low,
        ),
        (
            "photoshop:City",
            "XMP city",
            MetadataCategory::Gps,
            RiskLevel::High,
        ),
        (
            "photoshop:Country",
            "XMP country",
            MetadataCategory::Gps,
            RiskLevel::High,
        ),
        (
            "xmpMM:DocumentID",
            "XMP document ID",
            MetadataCategory::Xmp,
            RiskLevel::Medium,
        ),
        (
            "xmpMM:History",
            "XMP edit history",
            MetadataCategory::Xmp,
            RiskLevel::Medium,
        ),
    ] {
        if xmp.contains(key) {
            let value = extract_xmp_value(xmp, key).unwrap_or_else(|| "present".into());
            out.push(field(label, short(&value), cat, risk));
        }
    }
    if out.is_empty() && !xmp.trim().is_empty() {
        out.push(field(
            "XMP metadata",
            format!("{} bytes", xmp.len()),
            MetadataCategory::Xmp,
            RiskLevel::Medium,
        ));
    }
    out
}

fn extract_xmp_value(xmp: &str, key: &str) -> Option<String> {
    if let Some(i) = xmp.find(&format!("{key}=\"")) {
        let start = i + key.len() + 2;
        let end = xmp[start..].find('"')? + start;
        return Some(xmp[start..end].to_string());
    }
    let start = xmp.find(&format!("<{key}"))?;
    let gt = xmp[start..].find('>')? + start;
    let end = xmp[gt + 1..]
        .find(&format!("</{key}"))
        .map(|i| gt + 1 + i)?;
    let inner = &xmp[gt + 1..end];
    let mut text = String::new();
    let mut in_tag = false;
    for ch in inner.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                text.push(' ');
            }
            _ if !in_tag => text.push(ch),
            _ => {}
        }
    }
    let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        None
    } else {
        Some(t)
    }
}

pub fn classify_field(name: &str, value: &str) -> (MetadataCategory, RiskLevel) {
    let n = name.to_lowercase();
    let v = value.to_lowercase();

    if n.contains("gps")
        || n.contains("latitude")
        || n.contains("longitude")
        || n.contains("altitude")
        || n.contains("location")
        || n.contains("geolocation")
    {
        return (MetadataCategory::Gps, RiskLevel::Critical);
    }
    if n.contains("author")
        || n.contains("artist")
        || n.contains("creator")
        || n.contains("copyright")
        || n.contains("byline")
        || n.contains("owner")
        || n.contains("writer")
        || n.contains("contact")
        || n.contains("serial")
    {
        return (MetadataCategory::Author, RiskLevel::High);
    }
    if n.contains("unique")
        || n.contains("device")
        || n.contains("imei")
        || n.contains("uuid")
        || (n.contains("id") && v.len() > 10)
    {
        return (MetadataCategory::Other, RiskLevel::High);
    }
    if n.contains("software")
        || n.contains("processing")
        || n.contains("tool")
        || n.contains("encoder")
        || n.contains("generator")
        || n.contains("application")
    {
        return (MetadataCategory::Software, RiskLevel::Medium);
    }
    if n.contains("model")
        || n.contains("make")
        || n.contains("lens")
        || n.contains("camera")
        || n.contains("flash")
        || n.contains("iso")
        || n.contains("exposure")
        || n.contains("aperture")
        || n.contains("focal")
        || n.contains("shutter")
        || n.contains("f-number")
        || n.contains("fnumber")
    {
        return (MetadataCategory::Camera, RiskLevel::Medium);
    }
    if n.contains("iptc")
        || n.contains("city")
        || n.contains("country")
        || n.contains("province")
        || n.contains("headline")
    {
        return (MetadataCategory::Iptc, RiskLevel::High);
    }
    if n.contains("xmp")
        || n.starts_with("dc:")
        || n.starts_with("xap:")
        || n.starts_with("photoshop:")
        || n.starts_with("lr:")
    {
        return (MetadataCategory::Xmp, RiskLevel::Medium);
    }
    if n.contains("date")
        || n.contains("time")
        || n.contains("modified")
        || n.contains("created")
        || n.contains("digitized")
    {
        return (MetadataCategory::Timestamps, RiskLevel::Low);
    }
    (MetadataCategory::Other, RiskLevel::Low)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::exif::testutil::sample_tiff;
    use crate::presets;

    fn tiny_jpeg() -> Vec<u8> {
        let img = image::RgbImage::from_pixel(8, 8, image::Rgb([120, 160, 90]));
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut out, image::ImageFormat::Jpeg)
            .unwrap();
        out.into_inner()
    }

    fn jpeg_with_metadata() -> Vec<u8> {
        let base = tiny_jpeg();
        let mut jpeg = Jpeg::from_bytes(Bytes::from(base)).unwrap();
        let mut exif_app = EXIF_PREFIX.to_vec();
        exif_app.extend_from_slice(&sample_tiff());
        let mut xmp = XMP_PREFIX.to_vec();
        xmp.push(0);
        xmp.extend_from_slice(b"<x:xmpmeta><dc:creator>Jane Example</dc:creator></x:xmpmeta>");
        let segs = jpeg.segments_mut();
        segs.insert(
            1,
            JpegSegment::new_with_contents(APP1, Bytes::from(exif_app)),
        );
        segs.insert(2, JpegSegment::new_with_contents(APP1, Bytes::from(xmp)));
        segs.insert(
            3,
            JpegSegment::new_with_contents(COM, Bytes::from_static(b"shot at home")),
        );
        let mut out = Vec::new();
        jpeg.encoder().write_to(&mut out).unwrap();
        out.extend_from_slice(b"\xFF\xD8TRAILING-SECOND-IMAGE\xFF\xD9");
        out
    }

    #[test]
    fn jpeg_max_privacy_removes_all_but_orientation() {
        let src = jpeg_with_metadata();
        let before = inspect_jpeg(&src).unwrap();
        assert!(before.iter().any(|f| f.category == MetadataCategory::Gps));
        assert!(before.iter().any(|f| f.name == "Data after the image"));
        let out = strip_jpeg(src, &presets::max_privacy()).unwrap();
        let after = inspect_jpeg(&out).unwrap();
        assert!(after.is_empty(), "{:?}", after);
        let text = String::from_utf8_lossy(&out);
        assert!(!text.contains("Jane"));
        assert!(!text.contains("shot at home"));
        assert!(!text.contains("TRAILING"));
        let e = ::exif::Reader::new()
            .read_from_container(&mut Cursor::new(&out))
            .unwrap();
        assert_eq!(
            e.get_field(::exif::Tag::Orientation, ::exif::In::PRIMARY)
                .unwrap()
                .value
                .get_uint(0),
            Some(6)
        );
        assert!(image::load_from_memory(&out).is_ok());
    }

    #[test]
    fn jpeg_keep_quality_keeps_exposure_and_loses_gps() {
        let out = strip_jpeg(jpeg_with_metadata(), &presets::keep_quality()).unwrap();
        let after = inspect_jpeg(&out).unwrap();
        assert!(
            after.iter().any(|f| f.name == "ExposureTime"),
            "{:?}",
            after
        );
        assert!(
            !after.iter().any(|f| f.category == MetadataCategory::Gps),
            "{:?}",
            after
        );
        assert!(
            !after.iter().any(|f| f.category == MetadataCategory::Author),
            "{:?}",
            after
        );
    }

    #[test]
    fn png_exif_and_text_are_filtered() {
        let img = image::RgbImage::from_pixel(4, 4, image::Rgb([1, 2, 3]));
        let mut buf = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        let mut png = Png::from_bytes(Bytes::from(buf.into_inner())).unwrap();
        let n = png.chunks().len();
        png.chunks_mut()
            .insert(n - 1, PngChunk::new(*b"eXIf", Bytes::from(sample_tiff())));
        png.chunks_mut().insert(
            n - 1,
            PngChunk::new(*b"tEXt", Bytes::from_static(b"Author\0Jane Example")),
        );
        png.chunks_mut().insert(
            n - 1,
            PngChunk::new(*b"tIME", Bytes::from_static(&[7, 234, 6, 14, 18, 30, 12])),
        );
        let mut src = Vec::new();
        png.encoder().write_to(&mut src).unwrap();
        assert!(inspect_png(&src)
            .unwrap()
            .iter()
            .any(|f| f.category == MetadataCategory::Gps));
        let out = strip_png(src, &presets::max_privacy()).unwrap();
        let after = inspect_png(&out).unwrap();
        assert!(after.is_empty(), "{:?}", after);
        assert!(!String::from_utf8_lossy(&out).contains("Jane"));
        assert!(image::load_from_memory(&out).is_ok());
    }

    fn webp_with_exif() -> Vec<u8> {
        let tiff = sample_tiff();
        let mut body = Vec::new();
        body.extend_from_slice(b"VP8X");
        body.extend_from_slice(&10u32.to_le_bytes());
        body.extend_from_slice(&[0x08 | 0x04, 0, 0, 0, 7, 0, 0, 7, 0, 0]);
        body.extend_from_slice(b"VP8L");
        let vp8l = [
            0x2F, 0x07, 0xC0, 0x01, 0x00, 0x07, 0x10, 0x11, 0x11, 0x88, 0x88, 0xFE, 0x07, 0x00,
        ];
        body.extend_from_slice(&(vp8l.len() as u32).to_le_bytes());
        body.extend_from_slice(&vp8l);
        body.extend_from_slice(b"EXIF");
        body.extend_from_slice(&(tiff.len() as u32).to_le_bytes());
        body.extend_from_slice(&tiff);
        if tiff.len() & 1 == 1 {
            body.push(0);
        }
        let xmp = b"<x:xmpmeta><dc:creator>Jane Example</dc:creator></x:xmpmeta>";
        body.extend_from_slice(b"XMP ");
        body.extend_from_slice(&(xmp.len() as u32).to_le_bytes());
        body.extend_from_slice(xmp);
        if xmp.len() & 1 == 1 {
            body.push(0);
        }
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&((body.len() + 4) as u32).to_le_bytes());
        out.extend_from_slice(b"WEBP");
        out.extend_from_slice(&body);
        out
    }

    #[test]
    fn webp_flags_follow_removed_chunks() {
        let src = webp_with_exif();
        assert!(inspect_webp(&src)
            .unwrap()
            .iter()
            .any(|f| f.category == MetadataCategory::Gps));
        let out = strip_webp(src, &presets::max_privacy()).unwrap();
        let after = inspect_webp(&out).unwrap();
        assert!(after.iter().all(|f| f.category != MetadataCategory::Gps));
        assert!(!String::from_utf8_lossy(&out).contains("Jane"));
        let chunks = riff_chunks(&out).unwrap();
        let vp8x = chunks.iter().find(|c| &c.kind == b"VP8X").unwrap();
        let flags = out[vp8x.payload.0];
        assert_eq!(flags & 0x04, 0);
        assert_eq!(flags & 0x08 != 0, chunks.iter().any(|c| &c.kind == b"EXIF"));
        assert_eq!(
            u32::from_le_bytes(out[4..8].try_into().unwrap()) as usize,
            out.len() - 8
        );
    }

    fn animated_gif() -> Vec<u8> {
        use image::codecs::gif::{GifEncoder, Repeat};
        use image::{Delay, Frame, RgbaImage};
        let mut buf = Vec::new();
        {
            let mut enc = GifEncoder::new(&mut buf);
            enc.set_repeat(Repeat::Infinite).unwrap();
            for c in [[255u8, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]] {
                let f = Frame::from_parts(
                    RgbaImage::from_pixel(4, 4, image::Rgba(c)),
                    0,
                    0,
                    Delay::from_numer_denom_ms(100, 1),
                );
                enc.encode_frame(f).unwrap();
            }
        }
        let trailer = buf.len() - 1;
        let mut comment = vec![0x21, 0xFE, 12];
        comment.extend_from_slice(b"Jane Example");
        comment.push(0);
        buf.splice(trailer..trailer, comment);
        buf
    }

    #[test]
    fn gif_keeps_frames_and_loop_but_drops_comment() {
        use image::AnimationDecoder;
        let src = animated_gif();
        assert!(inspect_gif(&src)
            .unwrap()
            .iter()
            .any(|f| f.name == "GIF comment"));
        let out = strip_gif(src, &presets::max_privacy()).unwrap();
        assert!(inspect_gif(&out).unwrap().is_empty());
        assert!(!String::from_utf8_lossy(&out).contains("Jane"));
        assert!(String::from_utf8_lossy(&out).contains("NETSCAPE2.0"));
        let dec = image::codecs::gif::GifDecoder::new(Cursor::new(out)).unwrap();
        assert_eq!(dec.into_frames().count(), 3);
    }

    fn three_page_tiff() -> Vec<u8> {
        let mut pages = Vec::new();
        for shade in [10u8, 120, 240] {
            let img = image::GrayImage::from_pixel(5, 5, image::Luma([shade]));
            let mut b = Cursor::new(Vec::new());
            image::DynamicImage::ImageLuma8(img)
                .write_to(&mut b, image::ImageFormat::Tiff)
                .unwrap();
            pages.push(b.into_inner());
        }
        let mut w = tiff_writer_join(&pages);
        let artist_pos = w.len();
        w.extend_from_slice(b"Jane Example\0");
        add_ascii_tag(&mut w, 0x013B, artist_pos as u32, 13);
        w
    }

    fn rd32(b: &[u8], o: usize) -> u32 {
        u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
    }

    fn tiff_writer_join(pages: &[Vec<u8>]) -> Vec<u8> {
        let mut out = pages[0].clone();
        let mut last_ifd = rd32(&out, 4) as usize;
        for p in &pages[1..] {
            let base = out.len() as u32;
            let ifd = rd32(p, 4) as usize;
            let n = u16::from_le_bytes([p[ifd], p[ifd + 1]]) as usize;
            let mut chunk = p[8..].to_vec();
            let shift = base - 8;
            let ifd_local = ifd - 8;
            for i in 0..n {
                let e = ifd_local + 2 + i * 12;
                let typ = u16::from_le_bytes([chunk[e + 2], chunk[e + 3]]);
                let count = rd32(&chunk, e + 4);
                let tag = u16::from_le_bytes([chunk[e], chunk[e + 1]]);
                let size = match typ {
                    3 => 2,
                    4 => 4,
                    5 => 8,
                    _ => 1,
                } * count as usize;
                if size > 4 || tag == 0x0111 {
                    let v = rd32(&chunk, e + 8) + shift;
                    chunk[e + 8..e + 12].copy_from_slice(&v.to_le_bytes());
                }
            }
            let n_last = u16::from_le_bytes([out[last_ifd], out[last_ifd + 1]]) as usize;
            let next_at = last_ifd + 2 + n_last * 12;
            out[next_at..next_at + 4].copy_from_slice(&(base + ifd_local as u32).to_le_bytes());
            out.extend_from_slice(&chunk);
            last_ifd = base as usize + ifd_local;
        }
        out
    }

    fn add_ascii_tag(buf: &mut Vec<u8>, tag: u16, value_off: u32, count: u32) {
        let ifd = rd32(buf, 4) as usize;
        let n = u16::from_le_bytes([buf[ifd], buf[ifd + 1]]) as usize;
        let next = rd32(buf, ifd + 2 + n * 12);
        let new_ifd = buf.len();
        let mut entries: Vec<[u8; 12]> = (0..n)
            .map(|i| buf[ifd + 2 + i * 12..ifd + 14 + i * 12].try_into().unwrap())
            .collect();
        let mut e = [0u8; 12];
        e[0..2].copy_from_slice(&tag.to_le_bytes());
        e[2..4].copy_from_slice(&2u16.to_le_bytes());
        e[4..8].copy_from_slice(&count.to_le_bytes());
        e[8..12].copy_from_slice(&value_off.to_le_bytes());
        entries.push(e);
        entries.sort_by_key(|x| u16::from_le_bytes([x[0], x[1]]));
        buf.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        for x in &entries {
            buf.extend_from_slice(x);
        }
        buf.extend_from_slice(&next.to_le_bytes());
        buf[4..8].copy_from_slice(&(new_ifd as u32).to_le_bytes());
    }

    #[test]
    fn tiff_keeps_all_pages_and_drops_artist() {
        let src = three_page_tiff();
        assert!(inspect_tiff(&src)
            .unwrap()
            .iter()
            .any(|f| f.name == "Artist"));
        let out = strip_tiff(src.clone(), &presets::max_privacy()).unwrap();
        assert_eq!(out.len(), src.len());
        assert!(!String::from_utf8_lossy(&out).contains("Jane"));
        assert!(inspect_tiff(&out)
            .unwrap()
            .iter()
            .all(|f| f.name != "Artist"));
        assert!(image::load_from_memory(&out).is_ok());
        let mut pages = 0;
        let mut ifd = rd32(&out, 4) as usize;
        while ifd != 0 {
            pages += 1;
            let n = u16::from_le_bytes([out[ifd], out[ifd + 1]]) as usize;
            ifd = rd32(&out, ifd + 2 + n * 12) as usize;
        }
        assert_eq!(pages, 3);
    }

    #[test]
    fn thumbnail_is_a_real_small_jpeg() {
        let img = image::RgbImage::from_pixel(1200, 800, image::Rgb([200, 30, 30]));
        let mut b = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut b, image::ImageFormat::Jpeg)
            .unwrap();
        let t = thumbnail_b64(&b.into_inner()).unwrap();
        let bytes = STANDARD.decode(t).unwrap();
        let back = image::load_from_memory(&bytes).unwrap();
        assert!(back.width() <= 112 && back.height() <= 112);
        assert!(bytes.len() < 16 * 1024);
    }
}
