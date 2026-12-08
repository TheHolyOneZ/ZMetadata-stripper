pub mod audio;
pub mod crc;
pub mod document;
pub mod ebml;
pub mod exif;
pub mod heif;
pub mod image;
pub mod ogg;
pub mod video;

use anyhow::{bail, Context, Result};
use std::io::{Cursor, Read};
use std::path::Path;

use crate::types::{MetadataField, StripOptions};

#[derive(Debug, Clone, PartialEq)]
pub enum FileFormat {
    Jpeg,
    Png,
    Webp,
    Tiff,
    Gif,
    Bmp,
    Avif,
    Heic,
    Pdf,
    Docx,
    Xlsx,
    Pptx,
    Odt,
    Ods,
    Odp,
    Rtf,
    Mp3,
    Flac,
    Ogg,
    Wav,
    M4a,
    Aiff,
    Mp4,
    Mov,
    Mkv,
    Webm,
    Avi,
    Svg,
    Eps,
    Unknown,
}

impl FileFormat {
    pub fn label(&self) -> &'static str {
        match self {
            FileFormat::Jpeg => "JPEG",
            FileFormat::Png => "PNG",
            FileFormat::Webp => "WebP",
            FileFormat::Tiff => "TIFF",
            FileFormat::Gif => "GIF",
            FileFormat::Bmp => "BMP",
            FileFormat::Avif => "AVIF",
            FileFormat::Heic => "HEIC",
            FileFormat::Pdf => "PDF",
            FileFormat::Docx => "DOCX",
            FileFormat::Xlsx => "XLSX",
            FileFormat::Pptx => "PPTX",
            FileFormat::Odt => "ODT",
            FileFormat::Ods => "ODS",
            FileFormat::Odp => "ODP",
            FileFormat::Rtf => "RTF",
            FileFormat::Mp3 => "MP3",
            FileFormat::Flac => "FLAC",
            FileFormat::Ogg => "OGG",
            FileFormat::Wav => "WAV",
            FileFormat::M4a => "M4A",
            FileFormat::Aiff => "AIFF",
            FileFormat::Mp4 => "MP4",
            FileFormat::Mov => "MOV",
            FileFormat::Mkv => "MKV",
            FileFormat::Webm => "WebM",
            FileFormat::Avi => "AVI",
            FileFormat::Svg => "SVG",
            FileFormat::Eps => "EPS",
            FileFormat::Unknown => "Unknown",
        }
    }

    pub fn is_supported(&self) -> bool {
        !matches!(
            self,
            FileFormat::Avi | FileFormat::Eps | FileFormat::Unknown
        )
    }
}

pub fn detect_format(path: &Path, header: &[u8]) -> FileFormat {
    let by_magic = detect_by_magic(header);
    if by_magic != FileFormat::Unknown {
        return by_magic;
    }
    detect_by_extension(path)
}

pub fn detect_by_magic(h: &[u8]) -> FileFormat {
    let h32 = &h[..h.len().min(32)];

    if h32.starts_with(b"\xFF\xD8\xFF") {
        return FileFormat::Jpeg;
    }
    if h32.starts_with(b"\x89PNG\r\n\x1A\n") {
        return FileFormat::Png;
    }
    if h32.starts_with(b"II\x2A\x00") || h32.starts_with(b"MM\x00\x2A") {
        return FileFormat::Tiff;
    }
    if h32.starts_with(b"GIF87a") || h32.starts_with(b"GIF89a") {
        return FileFormat::Gif;
    }
    if h32.starts_with(b"BM") && h32.len() >= 14 {
        return FileFormat::Bmp;
    }
    if h32.starts_with(b"%PDF") {
        return FileFormat::Pdf;
    }
    if h32.starts_with(b"fLaC") {
        return FileFormat::Flac;
    }
    if h32.starts_with(b"OggS") {
        return FileFormat::Ogg;
    }
    if h32.starts_with(b"ID3") || (h32.len() >= 2 && h32[0] == 0xFF && (h32[1] & 0xE6) == 0xE2) {
        return FileFormat::Mp3;
    }
    if h32.starts_with(b"{\\rtf") {
        return FileFormat::Rtf;
    }
    if h32.starts_with(b"<?xml") || h32.starts_with(b"<svg") {
        return detect_xml_type(h);
    }
    if h32.starts_with(b"RIFF") {
        return match h32.get(8..12) {
            Some(b"WEBP") => FileFormat::Webp,
            Some(b"WAVE") => FileFormat::Wav,
            Some(b"AVI ") => FileFormat::Avi,
            _ => FileFormat::Unknown,
        };
    }
    if h32.starts_with(b"FORM")
        && (h32.get(8..12) == Some(b"AIFF") || h32.get(8..12) == Some(b"AIFC"))
    {
        return FileFormat::Aiff;
    }
    if h32.starts_with(b"\x1A\x45\xDF\xA3") {
        return detect_ebml_type(h);
    }
    if h32.starts_with(b"PK\x03\x04") {
        return detect_zip_type(h);
    }
    if h32.get(4..8) == Some(b"ftyp") {
        return detect_mp4_type(h);
    }
    FileFormat::Unknown
}

fn detect_xml_type(h: &[u8]) -> FileFormat {
    let snippet = String::from_utf8_lossy(&h[..h.len().min(4096)]);
    if snippet.contains("<svg") {
        return FileFormat::Svg;
    }
    FileFormat::Unknown
}

fn detect_ebml_type(h: &[u8]) -> FileFormat {
    let head = &h[..h.len().min(64)];
    if head.windows(4).any(|w| w == b"webm") {
        FileFormat::Webm
    } else {
        FileFormat::Mkv
    }
}

fn detect_mp4_type(h: &[u8]) -> FileFormat {
    let size = h
        .get(0..4)
        .map(|s| u32::from_be_bytes(s.try_into().unwrap()) as usize)
        .unwrap_or(0);
    let major = h.get(8..12).unwrap_or(&[]);
    let compat = if size > 16 && size <= h.len() {
        &h[16..size]
    } else {
        &[][..]
    };
    if heif::brand_is_avif(major, compat) {
        return FileFormat::Avif;
    }
    let video_brand = |x: &[u8]| {
        matches!(
            x,
            b"isom" | b"iso2" | b"mp41" | b"mp42" | b"avc1" | b"qt  " | b"M4V " | b"M4A "
        )
    };
    if heif::brand_is_heif(major, compat) && !video_brand(major) {
        return FileFormat::Heic;
    }
    match major {
        b"M4A " | b"M4B " | b"M4P " => FileFormat::M4a,
        b"qt  " => FileFormat::Mov,
        _ => FileFormat::Mp4,
    }
}

fn detect_zip_type(h: &[u8]) -> FileFormat {
    let Ok(mut a) = zip::ZipArchive::new(Cursor::new(h)) else {
        return FileFormat::Unknown;
    };
    if let Ok(mut m) = a.by_name("mimetype") {
        let mut s = String::new();
        if m.read_to_string(&mut s).is_ok() {
            if s.contains("opendocument.text") {
                return FileFormat::Odt;
            }
            if s.contains("opendocument.spreadsheet") {
                return FileFormat::Ods;
            }
            if s.contains("opendocument.presentation") {
                return FileFormat::Odp;
            }
        }
    }
    for i in 0..a.len() {
        if let Ok(f) = a.by_index(i) {
            match f.name() {
                "word/document.xml" => return FileFormat::Docx,
                "xl/workbook.xml" => return FileFormat::Xlsx,
                "ppt/presentation.xml" => return FileFormat::Pptx,
                _ => {}
            }
        }
    }
    FileFormat::Unknown
}

fn detect_by_extension(path: &Path) -> FileFormat {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase());
    match ext.as_deref() {
        Some("jpg") | Some("jpeg") => FileFormat::Jpeg,
        Some("png") => FileFormat::Png,
        Some("webp") => FileFormat::Webp,
        Some("tiff") | Some("tif") => FileFormat::Tiff,
        Some("gif") => FileFormat::Gif,
        Some("bmp") => FileFormat::Bmp,
        Some("avif") => FileFormat::Avif,
        Some("heic") | Some("heif") => FileFormat::Heic,
        Some("pdf") => FileFormat::Pdf,
        Some("docx") => FileFormat::Docx,
        Some("xlsx") => FileFormat::Xlsx,
        Some("pptx") => FileFormat::Pptx,
        Some("odt") => FileFormat::Odt,
        Some("ods") => FileFormat::Ods,
        Some("odp") => FileFormat::Odp,
        Some("rtf") => FileFormat::Rtf,
        Some("mp3") => FileFormat::Mp3,
        Some("flac") => FileFormat::Flac,
        Some("ogg") | Some("oga") | Some("opus") => FileFormat::Ogg,
        Some("wav") | Some("wave") => FileFormat::Wav,
        Some("m4a") => FileFormat::M4a,
        Some("aiff") | Some("aif") => FileFormat::Aiff,
        Some("mp4") | Some("m4v") => FileFormat::Mp4,
        Some("mov") => FileFormat::Mov,
        Some("mkv") => FileFormat::Mkv,
        Some("webm") => FileFormat::Webm,
        Some("avi") => FileFormat::Avi,
        Some("svg") => FileFormat::Svg,
        Some("eps") => FileFormat::Eps,
        _ => FileFormat::Unknown,
    }
}

pub fn inspect(fmt: &FileFormat, path: &Path, data: &[u8]) -> Result<Vec<MetadataField>> {
    Ok(match fmt {
        FileFormat::Jpeg => image::inspect_jpeg(data)?,
        FileFormat::Png => image::inspect_png(data)?,
        FileFormat::Webp => image::inspect_webp(data)?,
        FileFormat::Tiff => image::inspect_tiff(data)?,
        FileFormat::Gif => image::inspect_gif(data)?,
        FileFormat::Bmp => vec![],
        FileFormat::Heic | FileFormat::Avif => heif::inspect_heif(data)?,
        FileFormat::Pdf => document::inspect_pdf(data)?,
        FileFormat::Docx
        | FileFormat::Xlsx
        | FileFormat::Pptx
        | FileFormat::Odt
        | FileFormat::Ods
        | FileFormat::Odp => document::inspect_office(data)?,
        FileFormat::Rtf => document::inspect_rtf(data)?,
        FileFormat::Svg => document::inspect_svg(data)?,
        FileFormat::Mp3 => audio::inspect_mp3(data)?,
        FileFormat::Flac => audio::inspect_flac(path)?,
        FileFormat::Ogg => audio::inspect_ogg(data)?,
        FileFormat::Wav => video::inspect_wav(data)?,
        FileFormat::Aiff => audio::inspect_aiff(data)?,
        FileFormat::M4a | FileFormat::Mp4 | FileFormat::Mov => video::inspect_mp4(data)?,
        FileFormat::Mkv | FileFormat::Webm => ebml::inspect(data)?,
        FileFormat::Avi | FileFormat::Eps | FileFormat::Unknown => vec![],
    })
}

pub fn strip(fmt: &FileFormat, path: &Path, data: Vec<u8>, opts: &StripOptions) -> Result<Vec<u8>> {
    Ok(match fmt {
        FileFormat::Jpeg => image::strip_jpeg(data, opts)?,
        FileFormat::Png => image::strip_png(data, opts)?,
        FileFormat::Webp => image::strip_webp(data, opts)?,
        FileFormat::Tiff => image::strip_tiff(data, opts)?,
        FileFormat::Gif => image::strip_gif(data, opts)?,
        FileFormat::Bmp => image::strip_bmp(data)?,
        FileFormat::Heic | FileFormat::Avif => heif::strip_heif(data, opts)?,
        FileFormat::Pdf => document::strip_pdf(data, opts)?,
        FileFormat::Docx
        | FileFormat::Xlsx
        | FileFormat::Pptx
        | FileFormat::Odt
        | FileFormat::Ods
        | FileFormat::Odp => document::strip_office(data, opts)?,
        FileFormat::Rtf => document::strip_rtf(data, opts)?,
        FileFormat::Svg => document::strip_svg(data)?,
        FileFormat::Mp3 => audio::strip_mp3(data, opts)?,
        FileFormat::Flac => {
            let tmp = std::env::temp_dir().join(format!("zms_{}.flac", uuid::Uuid::new_v4()));
            std::fs::write(&tmp, &data).context("Could not write a temporary copy")?;
            let r = audio::strip_flac(&tmp, opts).and_then(|_| Ok(std::fs::read(&tmp)?));
            let _ = std::fs::remove_file(&tmp);
            let _ = path;
            r?
        }
        FileFormat::Ogg => audio::strip_ogg(data, opts)?,
        FileFormat::Wav => video::strip_wav(data)?,
        FileFormat::Aiff => audio::strip_aiff(data, opts)?,
        FileFormat::M4a | FileFormat::Mp4 | FileFormat::Mov => video::strip_mp4(data, opts)?,
        FileFormat::Mkv | FileFormat::Webm => ebml::strip(data, |c| opts.strips(c))?,
        FileFormat::Avi | FileFormat::Eps | FileFormat::Unknown => {
            bail!("{} files are not supported", fmt.label())
        }
    })
}

#[cfg(test)]
pub mod testsupport {
    use std::process::Command;

    fn tool(name: &str) -> bool {
        Command::new(name)
            .arg("-version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    fn temp(bytes: &[u8], ext: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("zms_test_{}.{ext}", uuid::Uuid::new_v4()));
        std::fs::write(&p, bytes).unwrap();
        p
    }

    pub fn ffmpeg_decodes(bytes: &[u8], ext: &str) -> Option<bool> {
        if !tool("ffmpeg") {
            return None;
        }
        let p = temp(bytes, ext);
        let out = Command::new("ffmpeg")
            .args(["-v", "error", "-xerror", "-i"])
            .arg(&p)
            .args(["-f", "null", "-"])
            .output()
            .ok()?;
        let _ = std::fs::remove_file(&p);
        let err = String::from_utf8_lossy(&out.stderr);
        if !err.trim().is_empty() {
            eprintln!("ffmpeg: {err}");
        }
        Some(out.status.success() && err.trim().is_empty())
    }

    pub fn ffprobe_tags(bytes: &[u8], ext: &str) -> Option<String> {
        if !tool("ffprobe") {
            return None;
        }
        let p = temp(bytes, ext);
        let out = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "format_tags:stream_tags",
                "-of",
                "compact",
            ])
            .arg(&p)
            .output()
            .ok()?;
        let _ = std::fs::remove_file(&p);
        Some(String::from_utf8_lossy(&out.stdout).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heic_and_avif_are_not_mp4() {
        let heic = heif::testutil::sample_heic(b"heic");
        assert_eq!(detect_by_magic(&heic), FileFormat::Heic);
        let avif = heif::testutil::sample_heic(b"avif");
        assert_eq!(detect_by_magic(&avif), FileFormat::Avif);
        let mp4 = include_bytes!("../../tests/fixtures/faststart.mp4");
        assert_eq!(detect_by_magic(mp4), FileFormat::Mp4);
        let mov = include_bytes!("../../tests/fixtures/iphone.mov");
        assert_eq!(detect_by_magic(mov), FileFormat::Mov);
        let m4a = include_bytes!("../../tests/fixtures/itunes.m4a");
        assert_eq!(detect_by_magic(m4a), FileFormat::M4a);
    }

    #[test]
    fn webm_is_told_apart_from_mkv() {
        assert_eq!(
            detect_by_magic(include_bytes!("../../tests/fixtures/tagged.webm")),
            FileFormat::Webm
        );
        assert_eq!(
            detect_by_magic(include_bytes!("../../tests/fixtures/tagged.mkv")),
            FileFormat::Mkv
        );
    }

    #[test]
    fn tagless_mp3_frame_sync_is_detected() {
        assert_eq!(detect_by_magic(&[0xFF, 0xFB, 0x90, 0x00]), FileFormat::Mp3);
        assert_eq!(detect_by_magic(&[0xFF, 0xF3, 0x90, 0x00]), FileFormat::Mp3);
        assert_eq!(detect_by_magic(&[0xFF, 0xD8, 0xFF, 0xE0]), FileFormat::Jpeg);
    }
}
