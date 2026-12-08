use anyhow::{bail, Context, Result};
use lopdf::{Dictionary, Document, Object};
use quick_xml::events::{BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};
use std::collections::BTreeSet;
use std::io::{Cursor, Read, Write};
use zip::{write::FileOptions, ZipArchive, ZipWriter};

use super::exif;
use super::image::{strip_jpeg, strip_png, xmp_fields};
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

const PLACEHOLDER_AUTHOR: &str = "Author";
const NEUTRAL_DATE: &str = "1970-01-01T00:00:00";

fn pdf_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .chunks(2)
            .filter(|c| c.len() == 2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(&bytes[3..]).to_string()
    } else {
        bytes.iter().map(|&b| b as char).collect()
    }
}

fn pdf_date(s: &str) -> String {
    let t = s.trim_start_matches("D:");
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 8 {
        let g = |a: usize, b: usize| digits.get(a..b).unwrap_or("00").to_string();
        let tz = t[digits.len()..].replace('\'', "");
        let tz = if tz == "Z" || tz.is_empty() {
            String::from(" UTC")
        } else {
            format!(" {tz}")
        };
        format!(
            "{}-{}-{} {}:{}:{}{}",
            g(0, 4),
            g(4, 6),
            g(6, 8),
            g(8, 10),
            g(10, 12),
            g(12, 14),
            tz
        )
    } else {
        s.to_string()
    }
}

pub fn classify_pdf_field(name: &str) -> (MetadataCategory, RiskLevel) {
    match name {
        "Author" => (MetadataCategory::Author, RiskLevel::High),
        "Creator" | "Producer" => (MetadataCategory::Software, RiskLevel::Medium),
        "CreationDate" | "ModDate" => (MetadataCategory::Timestamps, RiskLevel::Low),
        "Title" | "Subject" | "Keywords" => (MetadataCategory::Other, RiskLevel::Medium),
        _ => (MetadataCategory::Other, RiskLevel::Low),
    }
}

const MARKUP_ANNOTS: &[&[u8]] = &[
    b"Text",
    b"FreeText",
    b"Line",
    b"Square",
    b"Circle",
    b"Polygon",
    b"PolyLine",
    b"Highlight",
    b"Underline",
    b"Squiggly",
    b"StrikeOut",
    b"Stamp",
    b"Caret",
    b"Ink",
    b"FileAttachment",
    b"Sound",
    b"Redact",
    b"Popup",
];

fn is_markup(d: &Dictionary) -> bool {
    d.get(b"Subtype")
        .and_then(|o| o.as_name())
        .map(|n| MARKUP_ANNOTS.contains(&n))
        .unwrap_or(false)
}

fn is_jpeg_image(d: &Dictionary) -> bool {
    let image = d
        .get(b"Subtype")
        .and_then(|o| o.as_name())
        .map(|n| n == b"Image")
        .unwrap_or(false);
    let dct = match d.get(b"Filter") {
        Ok(Object::Name(n)) => n == b"DCTDecode",
        Ok(Object::Array(a)) => {
            a.len() == 1 && a[0].as_name().map(|n| n == b"DCTDecode").unwrap_or(false)
        }
        _ => false,
    };
    image && dct
}

fn info_dict(doc: &Document) -> Option<Dictionary> {
    match doc.trailer.get(b"Info").ok()? {
        Object::Reference(r) => doc.get_object(*r).ok()?.as_dict().ok().cloned(),
        Object::Dictionary(d) => Some(d.clone()),
        _ => None,
    }
}

fn visit_dicts<F: FnMut(&Dictionary)>(o: &Object, f: &mut F) {
    match o {
        Object::Dictionary(d) => {
            f(d);
            for (_, v) in d.iter() {
                visit_dicts(v, f);
            }
        }
        Object::Stream(s) => {
            f(&s.dict);
        }
        Object::Array(a) => a.iter().for_each(|x| visit_dicts(x, f)),
        _ => {}
    }
}

pub fn inspect_pdf(data: &[u8]) -> Result<Vec<MetadataField>> {
    let doc = Document::load_mem(data).context("Failed to parse PDF")?;
    let mut fields = Vec::new();

    if let Some(info) = info_dict(&doc) {
        for (key, val) in info.iter() {
            let name = String::from_utf8_lossy(key).to_string();
            let mut value = match val {
                Object::String(bytes, _) => pdf_text(bytes),
                Object::Name(n) => String::from_utf8_lossy(n).to_string(),
                _ => continue,
            };
            if value.trim().is_empty() {
                continue;
            }
            if name.ends_with("Date") {
                value = pdf_date(&value);
            }
            let (cat, risk) = classify_pdf_field(&name);
            fields.push(field(name, value, cat, risk));
        }
    }

    if let Ok(cat) = doc.catalog() {
        if let Ok(r) = cat.get(b"Metadata").and_then(|o| o.as_reference()) {
            if let Ok(Object::Stream(s)) = doc.get_object(r) {
                let content = s
                    .decompressed_content()
                    .unwrap_or_else(|_| s.content.clone());
                fields.extend(xmp_fields(&String::from_utf8_lossy(&content)));
            }
        }
    }

    let mut page_xmp = 0usize;
    let mut piece = false;
    let mut authors = BTreeSet::new();
    let mut photo = 0usize;
    for obj in doc.objects.values() {
        visit_dicts(obj, &mut |d| {
            let is_catalog = d
                .get(b"Type")
                .and_then(|t| t.as_name())
                .map(|n| n == b"Catalog")
                .unwrap_or(false);
            if d.has(b"Metadata") && !is_catalog {
                page_xmp += 1;
            }
            if d.has(b"PieceInfo") {
                piece = true;
            }
            if is_markup(d) {
                if let Ok(Object::String(t, _)) = d.get(b"T") {
                    let a = pdf_text(t);
                    if !a.trim().is_empty() && a != PLACEHOLDER_AUTHOR {
                        authors.insert(a);
                    }
                }
            }
        });
        if let Object::Stream(s) = obj {
            if is_jpeg_image(&s.dict) {
                let f = exif::fields_from_container(&s.content);
                if f.is_empty() {
                    continue;
                }
                photo += 1;
                let gps: Vec<String> = f
                    .iter()
                    .filter(|x| x.category == MetadataCategory::Gps)
                    .map(|x| format!("{} {}", x.name, x.value))
                    .collect();
                if !gps.is_empty() {
                    fields.push(field(
                        format!("Embedded photo {photo} location"),
                        gps.join(", "),
                        MetadataCategory::Gps,
                        RiskLevel::Critical,
                    ));
                }
                let cam: Vec<String> = f
                    .iter()
                    .filter(|x| x.name == "Make" || x.name == "Model")
                    .map(|x| x.value.trim_matches('"').to_string())
                    .collect();
                fields.push(field(
                    format!("Embedded photo {photo} EXIF"),
                    if cam.is_empty() {
                        format!("{} fields", f.len())
                    } else {
                        cam.join(" ")
                    },
                    MetadataCategory::Camera,
                    RiskLevel::Medium,
                ));
            }
        }
    }
    if page_xmp > 0 {
        fields.push(field(
            "XMP on pages and images",
            format!("{page_xmp} streams"),
            MetadataCategory::Xmp,
            RiskLevel::Medium,
        ));
    }
    if piece {
        fields.push(field(
            "Application private data",
            "PieceInfo",
            MetadataCategory::Software,
            RiskLevel::Medium,
        ));
    }
    if !authors.is_empty() {
        fields.push(field(
            "Comment authors",
            authors.into_iter().collect::<Vec<_>>().join(", "),
            MetadataCategory::Author,
            RiskLevel::High,
        ));
    }
    Ok(fields)
}

fn scrub_pdf_object(o: &mut Object, opts: &StripOptions) {
    match o {
        Object::Dictionary(d) => scrub_pdf_dict(d, opts),
        Object::Stream(s) => scrub_pdf_dict(&mut s.dict, opts),
        Object::Array(a) => a.iter_mut().for_each(|x| scrub_pdf_object(x, opts)),
        _ => {}
    }
}

fn scrub_pdf_dict(d: &mut Dictionary, opts: &StripOptions) {
    if opts.strip_xmp {
        d.remove(b"Metadata");
    }
    if opts.strip_software {
        d.remove(b"PieceInfo");
    }
    if opts.strip_timestamps {
        d.remove(b"LastModified");
    }
    if is_markup(d) {
        if opts.strip_author {
            d.remove(b"T");
        }
        if opts.strip_timestamps {
            d.remove(b"M");
            d.remove(b"CreationDate");
        }
    }
    for (_, v) in d.iter_mut() {
        scrub_pdf_object(v, opts);
    }
}

pub fn strip_pdf(data: Vec<u8>, opts: &StripOptions) -> Result<Vec<u8>> {
    let mut doc = Document::load_mem(&data).context("Failed to parse PDF")?;
    if doc.is_encrypted() || doc.trailer.has(b"Encrypt") {
        bail!("Encrypted PDFs are not supported");
    }

    let info_ref = doc.trailer.get(b"Info").and_then(|o| o.as_reference()).ok();
    let mut kept_info = Dictionary::new();
    if let Some(info) = info_dict(&doc) {
        for (k, v) in info.iter() {
            let name = String::from_utf8_lossy(k).to_string();
            if !opts.strips(classify_pdf_field(&name).0) {
                kept_info.set(k.clone(), v.clone());
            }
        }
    }
    if let Some(r) = info_ref {
        doc.objects.remove(&r);
    }
    doc.trailer.remove(b"Info");
    if !kept_info.is_empty() {
        let id = doc.add_object(Object::Dictionary(kept_info));
        doc.trailer.set("Info", Object::Reference(id));
    }

    for obj in doc.objects.values_mut() {
        scrub_pdf_object(obj, opts);
        if let Object::Stream(s) = obj {
            if is_jpeg_image(&s.dict) {
                if let Ok(clean) = strip_jpeg(s.content.clone(), opts) {
                    if clean.len() != s.content.len() || clean != s.content {
                        s.set_content(clean);
                    }
                }
            }
        }
    }

    if opts.strip_other {
        doc.trailer.remove(b"ID");
    }

    doc.prune_objects();
    if opts.pdf_full_rewrite {
        doc.renumber_objects();
    }

    let mut out = Vec::new();
    doc.save_to(&mut out).context("Failed to write PDF")?;
    Ok(out)
}

const EMPTY_CUSTOM_XML: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/custom-properties""#,
    r#" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"/>"#
);

pub fn classify_office_element(name: &str) -> (MetadataCategory, RiskLevel) {
    let local = name.rsplit(':').next().unwrap_or(name);
    match (name, local) {
        (_, "creator")
        | (_, "lastModifiedBy")
        | (_, "Company")
        | (_, "Manager")
        | (_, "initial-creator")
        | (_, "author") => (MetadataCategory::Author, RiskLevel::High),
        (_, "created")
        | (_, "modified")
        | (_, "lastPrinted")
        | (_, "creation-date")
        | (_, "print-date")
        | ("dc:date", _) => (MetadataCategory::Timestamps, RiskLevel::Low),
        (_, "Application")
        | (_, "AppVersion")
        | (_, "Template")
        | (_, "generator")
        | (_, "template")
        | (_, "DocSecurity") => (MetadataCategory::Software, RiskLevel::Medium),
        (_, "title")
        | (_, "subject")
        | (_, "description")
        | (_, "keywords")
        | (_, "keyword")
        | (_, "category")
        | (_, "HyperlinkBase")
        | (_, "user-defined") => (MetadataCategory::Other, RiskLevel::Medium),
        _ => (MetadataCategory::Other, RiskLevel::Low),
    }
}

fn office_label(name: &str) -> &str {
    match name.rsplit(':').next().unwrap_or(name) {
        "creator" => "Creator",
        "lastModifiedBy" => "Last modified by",
        "initial-creator" => "Initial creator",
        "created" | "creation-date" => "Created",
        "modified" => "Modified",
        "date" => "Date",
        "lastPrinted" | "print-date" => "Last printed",
        "Application" => "Application",
        "AppVersion" => "Application version",
        "generator" => "Generator",
        "Company" => "Company",
        "Manager" => "Manager",
        "Template" | "template" => "Template",
        "title" => "Title",
        "subject" => "Subject",
        "description" => "Description",
        "keywords" | "keyword" => "Keywords",
        "category" => "Category",
        "revision" => "Revision",
        "editing-cycles" => "Editing cycles",
        "editing-duration" | "TotalTime" => "Editing time",
        "HyperlinkBase" => "Hyperlink base",
        _ => name,
    }
}

const SHOWN_PROPS: &[&str] = &[
    "creator",
    "lastModifiedBy",
    "initial-creator",
    "created",
    "creation-date",
    "modified",
    "date",
    "lastPrinted",
    "print-date",
    "Application",
    "AppVersion",
    "generator",
    "Company",
    "Manager",
    "Template",
    "template",
    "title",
    "subject",
    "description",
    "keywords",
    "keyword",
    "category",
    "revision",
    "editing-cycles",
    "editing-duration",
    "TotalTime",
    "HyperlinkBase",
];

fn local(name: &[u8]) -> &[u8] {
    match name.iter().rposition(|&b| b == b':') {
        Some(i) => &name[i + 1..],
        None => name,
    }
}

fn props_fields(xml: &[u8], part: &str) -> Vec<MetadataField> {
    let mut out = Vec::new();
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut depth = 0usize;
    let mut current: Option<String> = None;
    let mut text = String::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                depth += 1;
                if depth == 2 {
                    current = Some(String::from_utf8_lossy(e.name().as_ref()).to_string());
                    text.clear();
                }
            }
            Ok(Event::Text(t)) if current.is_some() && depth == 2 => {
                text.push_str(&t.decode().map(|c| c.to_string()).unwrap_or_default());
            }
            Ok(Event::GeneralRef(r)) if current.is_some() && depth == 2 => {
                text.push_str(&format!("&{};", String::from_utf8_lossy(&r)));
            }
            Ok(Event::End(_)) => {
                if depth == 2 {
                    if let Some(name) = current.take() {
                        let l = name.rsplit(':').next().unwrap_or(&name).to_string();
                        let v = text.trim().to_string();
                        if SHOWN_PROPS.contains(&l.as_str()) && !v.is_empty() {
                            let (cat, risk) = classify_office_element(&name);
                            out.push(field(office_label(&name).to_string(), v, cat, risk));
                        }
                    }
                }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    let _ = part;
    out
}

fn transform_xml(
    xml: &[u8],
    mut drop: impl FnMut(usize, &BytesStart) -> bool,
    mut edit: impl FnMut(&BytesStart) -> Option<BytesStart<'static>>,
    mut text_for: impl FnMut(&BytesStart) -> Option<&'static str>,
) -> Result<Vec<u8>> {
    let mut reader = Reader::from_reader(xml);
    let mut writer = Writer::new(Vec::with_capacity(xml.len()));
    let mut buf = Vec::new();
    let mut depth = 0usize;
    let mut skip: Option<usize> = None;
    let mut replace_until: Option<usize> = None;
    loop {
        let ev = reader
            .read_event_into(&mut buf)
            .context("Could not read an XML part")?;
        match ev {
            Event::Eof => break,
            Event::Start(e) => {
                depth += 1;
                if skip.is_some() {
                    buf.clear();
                    continue;
                }
                if drop(depth, &e) {
                    skip = Some(depth);
                    buf.clear();
                    continue;
                }
                let replacement = text_for(&e);
                match edit(&e) {
                    Some(ne) => writer.write_event(Event::Start(ne))?,
                    None => writer.write_event(Event::Start(e.borrow()))?,
                }
                if let Some(t) = replacement {
                    writer.write_event(Event::Text(BytesText::new(t)))?;
                    replace_until = Some(depth);
                }
            }
            Event::End(e) => {
                if let Some(s) = skip {
                    if depth == s {
                        skip = None;
                    }
                    depth -= 1;
                    buf.clear();
                    continue;
                }
                if replace_until == Some(depth) {
                    replace_until = None;
                }
                depth -= 1;
                writer.write_event(Event::End(e))?;
            }
            Event::Empty(e) => {
                if skip.is_some() || drop(depth + 1, &e) {
                    buf.clear();
                    continue;
                }
                match edit(&e) {
                    Some(ne) => writer.write_event(Event::Empty(ne))?,
                    None => writer.write_event(Event::Empty(e))?,
                }
            }
            Event::Text(_) | Event::GeneralRef(_) | Event::CData(_)
                if skip.is_some() || replace_until.is_some() => {}
            other => {
                if skip.is_none() {
                    writer.write_event(other)?;
                }
            }
        }
        buf.clear();
    }
    if depth != 0 {
        bail!("An XML part ended early");
    }
    Ok(writer.into_inner())
}

fn filter_props(xml: &[u8], opts: &StripOptions) -> Result<Vec<u8>> {
    transform_xml(
        xml,
        |depth, e| {
            depth == 2 && {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                opts.strips(classify_office_element(&name).0)
            }
        },
        |_| None,
        |_| None,
    )
}

const PERSON_ELEMENTS: &[&[u8]] = &[b"cmAuthor", b"author", b"person", b"presenceInfo"];

fn scrub_people(xml: &[u8], opts: &StripOptions, odf: bool) -> Result<Vec<u8>> {
    let a = opts.strip_author;
    let t = opts.strip_timestamps;
    transform_xml(
        xml,
        |_, _| false,
        |e| {
            let el = local(e.name().as_ref()).to_vec();
            let person = PERSON_ELEMENTS.contains(&el.as_slice());
            let mut changed = false;
            let mut attrs: Vec<(Vec<u8>, Option<String>, Vec<u8>)> = Vec::new();
            for at in e.attributes().flatten() {
                let key = at.key.as_ref().to_vec();
                let l = local(&key).to_vec();
                let action: Option<Option<&str>> = match l.as_slice() {
                    b"author" if a => Some(Some(PLACEHOLDER_AUTHOR)),
                    b"initials" if a => Some(Some("A")),
                    b"name" | b"displayName" if a && person => Some(Some(PLACEHOLDER_AUTHOR)),
                    b"userId" | b"providerId" if a && person => Some(Some("")),
                    b"date" | b"dateUtc" | b"dT" | b"dt" if t => Some(None),
                    b"created" if t && (el == b"cm" || el == b"reply") => Some(None),
                    _ => None,
                };
                match action {
                    Some(Some(v)) => {
                        changed = true;
                        attrs.push((key, Some(v.to_string()), vec![]));
                    }
                    Some(None) => changed = true,
                    None => attrs.push((key, None, at.value.to_vec())),
                }
            }
            if !changed {
                return None;
            }
            let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
            let mut ne = BytesStart::new(name);
            for (k, v, raw) in &attrs {
                match v {
                    Some(v) => ne.push_attribute((String::from_utf8_lossy(k).as_ref(), v.as_str())),
                    None => ne.push_attribute((k.as_slice(), raw.as_slice())),
                }
            }
            Some(ne)
        },
        |e| {
            let name = e.name();
            let n = name.as_ref();
            if odf && a && n == b"dc:creator" {
                Some(PLACEHOLDER_AUTHOR)
            } else if odf && t && n == b"dc:date" {
                Some(NEUTRAL_DATE)
            } else if !odf && a && local(n) == b"author" && n != b"w:author" {
                Some(PLACEHOLDER_AUTHOR)
            } else {
                None
            }
        },
    )
}

fn people_values(xml: &[u8], odf: bool) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut in_text: Option<Vec<u8>> = None;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                let el = local(e.name().as_ref()).to_vec();
                let person = PERSON_ELEMENTS.contains(&el.as_slice());
                for at in e.attributes().flatten() {
                    let l = local(at.key.as_ref()).to_vec();
                    if l == b"author" || ((l == b"name" || l == b"displayName") && person) {
                        let v = at
                            .unescape_value()
                            .map(|c| c.to_string())
                            .unwrap_or_default();
                        if !v.trim().is_empty() && v != PLACEHOLDER_AUTHOR {
                            out.insert(v);
                        }
                    }
                    if (l == b"userId") && person {
                        let v = at
                            .unescape_value()
                            .map(|c| c.to_string())
                            .unwrap_or_default();
                        if !v.trim().is_empty() {
                            out.insert(v);
                        }
                    }
                }
                let n = e.name().as_ref().to_vec();
                if (odf && n == b"dc:creator") || (!odf && el == b"author" && n != b"w:author") {
                    in_text = Some(n);
                }
            }
            Ok(Event::Text(t)) => {
                if in_text.is_some() {
                    let v = t.decode().map(|c| c.trim().to_string()).unwrap_or_default();
                    if !v.is_empty() && v != PLACEHOLDER_AUTHOR {
                        out.insert(v);
                    }
                }
            }
            Ok(Event::End(_)) => in_text = None,
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

fn is_people_part(name: &str) -> Option<bool> {
    let n = name.to_ascii_lowercase();
    if n == "content.xml" || n == "styles.xml" {
        return Some(true);
    }
    let ooxml = (n.starts_with("word/") && n.ends_with(".xml"))
        || (n.starts_with("xl/comments") && n.ends_with(".xml"))
        || n.starts_with("xl/threadedcomments/")
        || n.starts_with("xl/persons/")
        || n == "ppt/commentauthors.xml"
        || n == "ppt/authors.xml"
        || (n.starts_with("ppt/comments/") && n.ends_with(".xml"));
    if ooxml {
        Some(false)
    } else {
        None
    }
}

fn is_media(name: &str) -> Option<&'static str> {
    let n = name.to_ascii_lowercase();
    let in_media = n.starts_with("word/media/")
        || n.starts_with("xl/media/")
        || n.starts_with("ppt/media/")
        || n.starts_with("pictures/");
    if !in_media {
        return None;
    }
    if n.ends_with(".jpg") || n.ends_with(".jpeg") {
        Some("jpeg")
    } else if n.ends_with(".png") {
        Some("png")
    } else {
        None
    }
}

fn is_thumbnail(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("docprops/thumbnail.") || n.starts_with("thumbnails/")
}

pub fn inspect_office(data: &[u8]) -> Result<Vec<MetadataField>> {
    let mut fields = Vec::new();
    let mut archive = ZipArchive::new(Cursor::new(data)).context("Not a valid Office ZIP")?;
    let mut people = BTreeSet::new();
    let mut photo = 0usize;

    for i in 0..archive.len() {
        let mut file = archive.by_index(i)?;
        let name = file.name().to_string();
        let lower = name.to_ascii_lowercase();
        if lower == "docprops/core.xml" || lower == "docprops/app.xml" || lower == "meta.xml" {
            let mut content = Vec::new();
            file.read_to_end(&mut content)?;
            fields.extend(props_fields(&content, &name));
        } else if lower == "docprops/custom.xml" {
            let mut content = String::new();
            file.read_to_string(&mut content).ok();
            let names: Vec<String> = content
                .match_indices(" name=\"")
                .filter_map(|(i, m)| {
                    content[i + m.len()..]
                        .split('"')
                        .next()
                        .map(|s| s.to_string())
                })
                .collect();
            if !names.is_empty() {
                fields.push(field(
                    "Custom properties",
                    names.join(", "),
                    MetadataCategory::Other,
                    RiskLevel::Medium,
                ));
            }
        } else if is_thumbnail(&name) && !name.ends_with('/') {
            fields.push(field(
                "Document thumbnail",
                format!("{} ({} bytes)", name, file.size()),
                MetadataCategory::Other,
                RiskLevel::Medium,
            ));
        } else if let Some(odf) = is_people_part(&name) {
            let mut content = Vec::new();
            file.read_to_end(&mut content)?;
            people.extend(people_values(&content, odf));
        } else if is_media(&name).is_some() {
            let mut content = Vec::new();
            file.read_to_end(&mut content)?;
            let f = exif::fields_from_container(&content);
            if f.is_empty() {
                continue;
            }
            photo += 1;
            let short = name.rsplit('/').next().unwrap_or(&name).to_string();
            let gps: Vec<String> = f
                .iter()
                .filter(|x| x.category == MetadataCategory::Gps)
                .map(|x| format!("{} {}", x.name, x.value))
                .collect();
            if !gps.is_empty() {
                fields.push(field(
                    format!("Photo location ({short})"),
                    gps.join(", "),
                    MetadataCategory::Gps,
                    RiskLevel::Critical,
                ));
            }
            let other = f
                .iter()
                .filter(|x| x.category != MetadataCategory::Gps)
                .count();
            if other > 0 {
                fields.push(field(
                    format!("Photo EXIF ({short})"),
                    format!("{other} fields"),
                    MetadataCategory::Camera,
                    RiskLevel::Medium,
                ));
            }
        }
    }
    let _ = photo;
    if !people.is_empty() {
        fields.push(field(
            "Comment and revision authors",
            people.into_iter().collect::<Vec<_>>().join(", "),
            MetadataCategory::Author,
            RiskLevel::High,
        ));
    }
    Ok(fields)
}

fn drop_thumbnail_refs(name: &str, content: &[u8]) -> Result<Option<Vec<u8>>> {
    let lower = name.to_ascii_lowercase();
    let pred: Box<dyn Fn(&BytesStart) -> bool> = if lower == "_rels/.rels" {
        Box::new(|e: &BytesStart| {
            local(e.name().as_ref()) == b"Relationship"
                && e.attributes().flatten().any(|a| {
                    local(a.key.as_ref()) == b"Target"
                        && a.value
                            .to_ascii_lowercase()
                            .windows(9)
                            .any(|w| w == b"thumbnail")
                })
        })
    } else if lower == "[content_types].xml" {
        Box::new(|e: &BytesStart| {
            local(e.name().as_ref()) == b"Override"
                && e.attributes().flatten().any(|a| {
                    local(a.key.as_ref()) == b"PartName"
                        && a.value
                            .to_ascii_lowercase()
                            .starts_with(b"/docprops/thumbnail")
                })
        })
    } else if lower == "meta-inf/manifest.xml" {
        Box::new(|e: &BytesStart| {
            local(e.name().as_ref()) == b"file-entry"
                && e.attributes().flatten().any(|a| {
                    local(a.key.as_ref()) == b"full-path"
                        && a.value.to_ascii_lowercase().starts_with(b"thumbnails/")
                })
        })
    } else {
        return Ok(None);
    };
    Ok(Some(transform_xml(
        content,
        |_, e| pred(e),
        |_| None,
        |_| None,
    )?))
}

pub fn strip_office(data: Vec<u8>, opts: &StripOptions) -> Result<Vec<u8>> {
    let mut archive = ZipArchive::new(Cursor::new(data)).context("Not a valid Office ZIP")?;
    let mut buf = Vec::new();
    {
        let mut writer = ZipWriter::new(Cursor::new(&mut buf));
        for i in 0..archive.len() {
            let mut file = archive.by_index(i)?;
            let name = file.name().to_string();
            let lower = name.to_ascii_lowercase();
            if opts.strip_thumbnail && is_thumbnail(&name) {
                continue;
            }
            let options: FileOptions<'_, ()> =
                FileOptions::default().compression_method(file.compression());
            if file.is_dir() {
                writer.add_directory(name.as_str(), options)?;
                continue;
            }
            let mut content = Vec::new();
            file.read_to_end(&mut content)?;

            let out: Vec<u8> = if lower == "docprops/core.xml"
                || lower == "docprops/app.xml"
                || lower == "meta.xml"
            {
                filter_props(&content, opts).with_context(|| format!("Could not clean {name}"))?
            } else if lower == "docprops/custom.xml" {
                if opts.strip_other {
                    EMPTY_CUSTOM_XML.as_bytes().to_vec()
                } else {
                    content
                }
            } else if let Some(odf) = is_people_part(&name) {
                if opts.strip_author || opts.strip_timestamps {
                    scrub_people(&content, opts, odf)
                        .with_context(|| format!("Could not clean {name}"))?
                } else {
                    content
                }
            } else if let Some(kind) = is_media(&name) {
                let r = if kind == "jpeg" {
                    strip_jpeg(content.clone(), opts)
                } else {
                    strip_png(content.clone(), opts)
                };
                r.unwrap_or(content)
            } else if opts.strip_thumbnail {
                match drop_thumbnail_refs(&name, &content)? {
                    Some(v) => v,
                    None => content,
                }
            } else {
                content
            };

            writer.start_file(name.as_str(), options)?;
            writer.write_all(&out)?;
        }
        writer.finish()?;
    }
    Ok(buf)
}

pub fn inspect_svg(data: &[u8]) -> Result<Vec<MetadataField>> {
    let mut fields = Vec::new();
    let text = String::from_utf8_lossy(data);
    for (needle, name, cat, risk) in [
        ("<title", "Title", MetadataCategory::Other, RiskLevel::Low),
        (
            "<desc",
            "Description",
            MetadataCategory::Other,
            RiskLevel::Low,
        ),
        (
            "<metadata",
            "Metadata block",
            MetadataCategory::Xmp,
            RiskLevel::Medium,
        ),
        (
            "dc:creator",
            "Creator",
            MetadataCategory::Author,
            RiskLevel::High,
        ),
        (
            "inkscape:version",
            "Inkscape version",
            MetadataCategory::Software,
            RiskLevel::Medium,
        ),
        (
            "sodipodi:docname",
            "Original file name",
            MetadataCategory::Other,
            RiskLevel::Medium,
        ),
        (
            "inkscape:export-filename",
            "Export path",
            MetadataCategory::Author,
            RiskLevel::High,
        ),
        (
            "sodipodi:absref",
            "Linked file path",
            MetadataCategory::Author,
            RiskLevel::High,
        ),
    ] {
        if text.contains(needle) {
            let value = text
                .find(&format!("{needle}=\""))
                .and_then(|i| {
                    text[i + needle.len() + 2..]
                        .split('"')
                        .next()
                        .map(|s| s.to_string())
                })
                .unwrap_or_else(|| "present".into());
            fields.push(field(name, value, cat, risk));
        }
    }
    Ok(fields)
}

pub fn strip_svg(data: Vec<u8>) -> Result<Vec<u8>> {
    const DROP: &[&[u8]] = &[
        b"metadata",
        b"rdf:RDF",
        b"title",
        b"desc",
        b"dc:title",
        b"dc:description",
        b"sodipodi:namedview",
    ];
    let editor_attr = |k: &[u8]| k.starts_with(b"inkscape:") || k.starts_with(b"sodipodi:");
    let root_attr = |k: &[u8]| {
        editor_attr(k) || k.starts_with(b"dc:") || k.starts_with(b"cc:") || k.starts_with(b"rdf:")
    };
    transform_xml(
        &data,
        |_, e| DROP.contains(&e.name().as_ref()),
        |e| {
            let is_root = e.name().as_ref() == b"svg";
            let attrs: Vec<_> = e.attributes().flatten().collect();
            let bad = |k: &[u8]| {
                if is_root {
                    root_attr(k)
                } else {
                    editor_attr(k)
                }
            };
            if !attrs.iter().any(|a| bad(a.key.as_ref())) {
                return None;
            }
            let mut ne = BytesStart::new(String::from_utf8_lossy(e.name().as_ref()).to_string());
            for a in attrs.iter().filter(|a| !bad(a.key.as_ref())) {
                ne.push_attribute((a.key.as_ref(), a.value.as_ref()));
            }
            Some(ne)
        },
        |_| None,
    )
    .context("The SVG could not be read, so it was left untouched")
}

#[derive(Clone, Copy)]
struct RtfGroup {
    start: usize,
    end: usize,
    word_start: usize,
    word_end: usize,
}

fn rtf_word(d: &[u8], mut p: usize) -> (usize, usize) {
    while p < d.len() && (d[p] == b' ' || d[p] == b'\r' || d[p] == b'\n') {
        p += 1;
    }
    if d.get(p..p + 3) == Some(b"\\*\\") {
        p += 2;
    }
    if d.get(p) != Some(&b'\\') {
        return (p, p);
    }
    let s = p + 1;
    let mut e = s;
    while e < d.len() && d[e].is_ascii_alphabetic() {
        e += 1;
    }
    (s, e)
}

fn rtf_group_end(d: &[u8], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut p = start;
    while p < d.len() {
        match d[p] {
            b'\\' => {
                if d.get(p + 1..p + 4) == Some(b"bin") {
                    let mut q = p + 4;
                    let ns = q;
                    while q < d.len() && d[q].is_ascii_digit() {
                        q += 1;
                    }
                    let n: usize = std::str::from_utf8(&d[ns..q]).ok()?.parse().unwrap_or(0);
                    if d.get(q) == Some(&b' ') {
                        q += 1;
                    }
                    p = q + n;
                    continue;
                }
                p += 2;
                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(p + 1);
                }
            }
            _ => {}
        }
        p += 1;
    }
    None
}

fn rtf_children(d: &[u8], from: usize, to: usize) -> Vec<RtfGroup> {
    let mut out = Vec::new();
    let mut p = from;
    while p < to {
        match d[p] {
            b'\\' => {
                if d.get(p + 1..p + 4) == Some(b"bin") {
                    let mut q = p + 4;
                    let ns = q;
                    while q < to && d[q].is_ascii_digit() {
                        q += 1;
                    }
                    let n: usize = std::str::from_utf8(&d[ns..q])
                        .ok()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                    p = q + 1 + n;
                } else {
                    p += 2;
                }
            }
            b'{' => {
                let Some(end) = rtf_group_end(d, p) else {
                    break;
                };
                let (ws, we) = rtf_word(d, p + 1);
                out.push(RtfGroup {
                    start: p,
                    end: end.min(to),
                    word_start: ws,
                    word_end: we,
                });
                p = end;
            }
            _ => p += 1,
        }
    }
    out
}

pub fn classify_rtf(word: &[u8]) -> Option<(&'static str, MetadataCategory, RiskLevel)> {
    use MetadataCategory as C;
    use RiskLevel as R;
    Some(match word {
        b"author" => ("Author", C::Author, R::High),
        b"operator" => ("Last saved by", C::Author, R::High),
        b"company" => ("Company", C::Author, R::High),
        b"manager" => ("Manager", C::Author, R::High),
        b"creatim" => ("Created", C::Timestamps, R::Low),
        b"revtim" => ("Revised", C::Timestamps, R::Low),
        b"printim" => ("Printed", C::Timestamps, R::Low),
        b"buptim" => ("Backed up", C::Timestamps, R::Low),
        b"title" => ("Title", C::Other, R::Medium),
        b"subject" => ("Subject", C::Other, R::Medium),
        b"keywords" => ("Keywords", C::Other, R::Medium),
        b"doccomm" => ("Comments", C::Other, R::Medium),
        b"category" => ("Category", C::Other, R::Medium),
        b"hlinkbase" => ("Hyperlink base", C::Other, R::Medium),
        b"comment" => ("Comment", C::Other, R::Medium),
        b"vern" | b"version" | b"edmins" => ("Editing info", C::Software, R::Low),
        b"generator" => ("Generator", C::Software, R::Medium),
        b"userprops" => ("Custom properties", C::Other, R::Medium),
        _ => return None,
    })
}

fn rtf_value(d: &[u8], g: RtfGroup) -> String {
    let body = &d[g.word_end..g.end.saturating_sub(1)];
    let word = &d[g.word_start..g.word_end];
    if word.ends_with(b"tim") {
        let s = String::from_utf8_lossy(body);
        let num = |k: &str| {
            s.find(&format!("\\{k}"))
                .map(|i| {
                    s[i + k.len() + 1..]
                        .chars()
                        .take_while(|c| c.is_ascii_digit())
                        .collect::<String>()
                })
                .unwrap_or_default()
        };
        return format!(
            "{}-{:0>2}-{:0>2} {:0>2}:{:0>2}",
            num("yr"),
            num("mo"),
            num("dy"),
            num("hr"),
            num("min")
        );
    }
    let mut out = String::new();
    let mut p = 0;
    while p < body.len() {
        match body[p] {
            b'\\' => {
                if body.get(p + 1) == Some(&b'\'') && p + 3 < body.len() {
                    if let Ok(v) =
                        u8::from_str_radix(&String::from_utf8_lossy(&body[p + 2..p + 4]), 16)
                    {
                        out.push(v as char);
                    }
                    p += 4;
                    continue;
                }
                if matches!(body.get(p + 1), Some(b'\\') | Some(b'{') | Some(b'}')) {
                    out.push(body[p + 1] as char);
                    p += 2;
                    continue;
                }
                p += 1;
                while p < body.len() && (body[p].is_ascii_alphanumeric() || body[p] == b'-') {
                    p += 1;
                }
                if body.get(p) == Some(&b' ') {
                    p += 1;
                }
            }
            b'{' | b'}' | b'\r' | b'\n' => p += 1,
            c => {
                out.push(c as char);
                p += 1;
            }
        }
    }
    let t = out.trim().to_string();
    if t.chars().count() > 160 {
        format!("{}…", t.chars().take(160).collect::<String>())
    } else {
        t
    }
}

fn rtf_targets(d: &[u8]) -> Vec<RtfGroup> {
    let mut out = Vec::new();
    let Some(root) = rtf_children(d, 0, d.len()).into_iter().next() else {
        return out;
    };
    for g in rtf_children(d, root.start + 1, root.end - 1) {
        let w = &d[g.word_start..g.word_end];
        if w == b"info" {
            for c in rtf_children(d, g.word_end, g.end - 1) {
                if classify_rtf(&d[c.word_start..c.word_end]).is_some() {
                    out.push(c);
                }
            }
        } else if w == b"generator" || w == b"userprops" {
            out.push(g);
        }
    }
    out
}

pub fn inspect_rtf(data: &[u8]) -> Result<Vec<MetadataField>> {
    let mut fields = Vec::new();
    for g in rtf_targets(data) {
        let (label, cat, risk) = classify_rtf(&data[g.word_start..g.word_end]).unwrap();
        if cat == MetadataCategory::Software && label == "Editing info" {
            continue;
        }
        let v = rtf_value(data, g);
        if !v.is_empty() {
            fields.push(field(label, v, cat, risk));
        }
    }
    Ok(fields)
}

pub fn strip_rtf(data: Vec<u8>, opts: &StripOptions) -> Result<Vec<u8>> {
    if !data.starts_with(b"{\\rtf") {
        bail!("Not an RTF file");
    }
    let mut drop: Vec<(usize, usize)> = rtf_targets(&data)
        .into_iter()
        .filter(|g| {
            classify_rtf(&data[g.word_start..g.word_end])
                .map(|(_, c, _)| opts.strips(c))
                .unwrap_or(false)
        })
        .map(|g| (g.start, g.end))
        .collect();
    drop.sort();
    let mut out = Vec::with_capacity(data.len());
    let mut p = 0;
    for (s, e) in drop {
        if s < p {
            continue;
        }
        out.extend_from_slice(&data[p..s]);
        p = e;
    }
    out.extend_from_slice(&data[p..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets;
    use std::time::{Duration, Instant};

    const RTF: &[u8] = b"{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Times;}}{\\*\\generator Riched20 10.0.19041}{\\info{\\title Q3 plan}{\\author Jane Example}{\\operator Jane Example}{\\*\\company Example GmbH}{\\creatim\\yr2026\\mo3\\dy1\\hr10\\min5}{\\revtim\\yr2026\\mo3\\dy2\\hr9\\min0}{\\version2}}\\f0\\fs24 Hello caf\\'e9 \\{world\\}.\\par}";

    #[test]
    fn rtf_strip_finishes_and_keeps_body() {
        let before = inspect_rtf(RTF).unwrap();
        assert!(before
            .iter()
            .any(|f| f.name == "Author" && f.value == "Jane Example"));
        assert!(before
            .iter()
            .any(|f| f.name == "Company" && f.value == "Example GmbH"));
        assert!(before
            .iter()
            .any(|f| f.name == "Created" && f.value == "2026-03-01 10:05"));
        let t = Instant::now();
        let out = strip_rtf(RTF.to_vec(), &presets::max_privacy()).unwrap();
        assert!(t.elapsed() < Duration::from_secs(1));
        let s = String::from_utf8_lossy(&out);
        assert!(!s.contains("Jane"));
        assert!(!s.contains("Example GmbH"));
        assert!(!s.contains("yr2026"));
        assert_eq!(
            out,
            b"{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Times;}}{\\info}\\f0\\fs24 Hello caf\\'e9 \\{world\\}.\\par}".to_vec()
        );
        assert!(inspect_rtf(&out).unwrap().is_empty());
    }

    #[test]
    fn rtf_keeps_excluded_author() {
        let mut o = presets::max_privacy();
        o.strip_author = false;
        let out = strip_rtf(RTF.to_vec(), &o).unwrap();
        let after = inspect_rtf(&out).unwrap();
        assert!(after.iter().any(|f| f.name == "Author"));
        assert!(!after.iter().any(|f| f.name == "Created"));
    }

    #[test]
    fn rtf_binary_data_is_skipped() {
        let src = b"{\\rtf1{\\info{\\author X}}{\\pict\\bin4 {}{}}tail}".to_vec();
        let out = strip_rtf(src, &presets::max_privacy()).unwrap();
        assert_eq!(out, b"{\\rtf1{\\info}{\\pict\\bin4 {}{}}tail}".to_vec());
    }

    #[test]
    fn broken_svg_is_refused() {
        let bad = b"<svg xmlns=\"http://www.w3.org/2000/svg\"><title>Jane</title><g><rect/></svg>"
            .to_vec();
        assert!(strip_svg(bad).is_err());
    }

    #[test]
    fn svg_loses_editor_data_and_keeps_namespaces() {
        let src = br#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd" inkscape:version="1.3" sodipodi:docname="secret.svg" inkscape:export-filename="/home/jane/out.png"><sodipodi:namedview id="n" inkscape:zoom="2"/><metadata><rdf:RDF><dc:creator>Jane</dc:creator></rdf:RDF></metadata><g inkscape:label="Layer 1"><rect width="4" height="4"/></g></svg>"#.to_vec();
        assert!(inspect_svg(&src)
            .unwrap()
            .iter()
            .any(|f| f.name == "Export path"));
        let out = strip_svg(src).unwrap();
        let s = String::from_utf8_lossy(&out);
        assert!(!s.contains("jane") && !s.contains("Jane") && !s.contains("secret.svg"));
        assert!(s.contains("xmlns:inkscape"));
        assert!(s.contains("<rect width=\"4\" height=\"4\"/>"));
        assert!(
            inspect_svg(&out).unwrap().is_empty(),
            "{:?}",
            inspect_svg(&out).unwrap()
        );
    }

    fn sample_pdf() -> Vec<u8> {
        use lopdf::{dictionary, Stream};
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let xmp = Stream::new(
            dictionary! { "Type" => "Metadata", "Subtype" => "XML" },
            b"<x:xmpmeta><rdf:RDF><dc:creator><rdf:Seq><rdf:li>Jane Example</rdf:li></rdf:Seq></dc:creator><xmp:CreatorTool>Word</xmp:CreatorTool></rdf:RDF></x:xmpmeta>".to_vec(),
        );
        let xmp_id = doc.add_object(xmp);
        let content = Stream::new(
            dictionary! {},
            b"BT /F1 12 Tf 72 712 Td (Hello) Tj ET".to_vec(),
        );
        let content_id = doc.add_object(content);
        let annot = dictionary! { "Type" => "Annot", "Subtype" => "Text", "T" => Object::string_literal("Jane Example"), "M" => Object::string_literal("D:20260301") , "Rect" => vec![0.into(), 0.into(), 10.into(), 10.into()] };
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Annots" => vec![Object::Dictionary(annot)],
            "PieceInfo" => dictionary! { "Illustrator" => dictionary! { "Private" => Object::string_literal("old version") } },
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(
                dictionary! { "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1 },
            ),
        );
        let catalog_id = doc.add_object(
            dictionary! { "Type" => "Catalog", "Pages" => pages_id, "Metadata" => xmp_id },
        );
        doc.trailer.set("Root", catalog_id);
        let info_id = doc.add_object(dictionary! {
            "Author" => Object::string_literal("Jane Example"),
            "Producer" => Object::string_literal("Microsoft Word"),
            "CreationDate" => Object::string_literal("D:20260301101500+01'00'"),
            "Title" => Object::string_literal("Q3 plan"),
        });
        doc.trailer.set("Info", info_id);
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    #[test]
    fn pdf_xmp_stream_is_gone() {
        let src = sample_pdf();
        let before = inspect_pdf(&src).unwrap();
        assert!(before.iter().any(|f| f.name == "Author"));
        assert!(before.iter().any(|f| f.name == "XMP creator"));
        assert!(before.iter().any(|f| f.name == "Comment authors"));
        let out = strip_pdf(src, &presets::max_privacy()).unwrap();
        let s = String::from_utf8_lossy(&out);
        assert!(!s.contains("xmpmeta"));
        assert!(!s.contains("dc:creator"));
        assert!(!s.contains("Jane"));
        assert!(!s.contains("old version"));
        assert!(
            inspect_pdf(&out).unwrap().is_empty(),
            "{:?}",
            inspect_pdf(&out).unwrap()
        );
        let doc = Document::load_mem(&out).unwrap();
        assert_eq!(doc.get_pages().len(), 1);
    }

    #[test]
    fn pdf_keeps_excluded_author() {
        let mut o = presets::max_privacy();
        o.strip_author = false;
        let out = strip_pdf(sample_pdf(), &o).unwrap();
        let after = inspect_pdf(&out).unwrap();
        assert!(
            after
                .iter()
                .any(|f| f.name == "Author" && f.value == "Jane Example"),
            "{after:?}"
        );
        assert!(!after.iter().any(|f| f.name == "Producer"));
    }

    fn sample_docx() -> Vec<u8> {
        use crate::formats::exif::testutil::sample_tiff;
        use img_parts::jpeg::{Jpeg, JpegSegment};
        let img = image::RgbImage::from_pixel(8, 8, image::Rgb([9, 9, 9]));
        let mut b = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut b, image::ImageFormat::Jpeg)
            .unwrap();
        let mut jpeg = Jpeg::from_bytes(bytes::Bytes::from(b.into_inner())).unwrap();
        let mut app = b"Exif\0\0".to_vec();
        app.extend_from_slice(&sample_tiff());
        jpeg.segments_mut().insert(
            1,
            JpegSegment::new_with_contents(0xE1, bytes::Bytes::from(app)),
        );
        let mut photo = Vec::new();
        jpeg.encoder().write_to(&mut photo).unwrap();

        let parts: Vec<(&str, Vec<u8>)> = vec![
            ("[Content_Types].xml", br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="jpeg" ContentType="image/jpeg"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/><Override PartName="/docProps/thumbnail.jpeg" ContentType="image/jpeg"/></Types>"#.to_vec()),
            ("_rels/.rels", br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/thumbnail" Target="docProps/thumbnail.jpeg"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#.to_vec()),
            ("word/document.xml", br#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:ins w:id="1" w:author="Jane Example" w:date="2026-03-01T10:00:00Z"><w:r><w:t>Tom &amp; Jerry</w:t></w:r></w:ins></w:p></w:body></w:document>"#.to_vec()),
            ("word/comments.xml", br#"<?xml version="1.0"?><w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:comment w:id="0" w:author="Jane Example" w:initials="JE" w:date="2026-03-01T10:00:00Z"><w:p><w:r><w:t>check</w:t></w:r></w:p></w:comment></w:comments>"#.to_vec()),
            ("word/people.xml", br#"<?xml version="1.0"?><w15:people xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml"><w15:person w15:author="Jane Example"><w15:presenceInfo w15:providerId="AD" w15:userId="S::jane@example.com::1234"/></w15:person></w15:people>"#.to_vec()),
            ("docProps/core.xml", br#"<?xml version="1.0"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/"><dc:creator>Jane Example</dc:creator><cp:lastModifiedBy>Jane Example</cp:lastModifiedBy><dcterms:created>2026-03-01T10:00:00Z</dcterms:created><dc:title>Q3</dc:title></cp:coreProperties>"#.to_vec()),
            ("docProps/custom.xml", br#"<?xml version="1.0"?><Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/custom-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"><property fmtid="{D5CDD505-2E9C-101B-9397-08002B2CF9AE}" pid="2" name="ClientName"><vt:lpwstr>ACME</vt:lpwstr></property></Properties>"#.to_vec()),
            ("docProps/thumbnail.jpeg", photo.clone()),
            ("word/media/image1.jpeg", photo),
        ];
        let mut buf = Vec::new();
        {
            let mut w = ZipWriter::new(Cursor::new(&mut buf));
            for (n, c) in parts {
                w.start_file(n, FileOptions::<()>::default()).unwrap();
                w.write_all(&c).unwrap();
            }
            w.finish().unwrap();
        }
        buf
    }

    fn read_part(zip: &[u8], name: &str) -> Option<String> {
        let mut a = ZipArchive::new(Cursor::new(zip)).ok()?;
        let mut f = a.by_name(name).ok()?;
        let mut s = String::new();
        f.read_to_string(&mut s).ok()?;
        Some(s)
    }

    #[test]
    fn docx_loses_authors_photo_gps_and_thumbnail() {
        let src = sample_docx();
        let before = inspect_office(&src).unwrap();
        for want in [
            "Creator",
            "Comment and revision authors",
            "Document thumbnail",
            "Custom properties",
        ] {
            assert!(
                before.iter().any(|f| f.name == want),
                "missing {want}: {before:?}"
            );
        }
        assert!(before.iter().any(|f| f.category == MetadataCategory::Gps));
        let out = strip_office(src, &presets::max_privacy()).unwrap();
        let after = inspect_office(&out).unwrap();
        assert!(after.is_empty(), "{after:?}");

        let custom = read_part(&out, "docProps/custom.xml").unwrap();
        assert!(custom.contains("<Properties") && !custom.contains("ACME"));
        let doc = read_part(&out, "word/document.xml").unwrap();
        assert!(
            doc.contains("w:author=\"Author\"")
                && !doc.contains("w:date")
                && doc.contains("Tom &amp; Jerry")
        );
        let people = read_part(&out, "word/people.xml").unwrap();
        assert!(!people.contains("jane@example.com"));
        assert!(read_part(&out, "docProps/thumbnail.jpeg").is_none());
        assert!(!read_part(&out, "_rels/.rels")
            .unwrap()
            .contains("thumbnail"));
        assert!(!read_part(&out, "[Content_Types].xml")
            .unwrap()
            .contains("/docProps/thumbnail"));
        let mut a = ZipArchive::new(Cursor::new(&out)).unwrap();
        let mut img = Vec::new();
        a.by_name("word/media/image1.jpeg")
            .unwrap()
            .read_to_end(&mut img)
            .unwrap();
        assert!(exif::fields_from_container(&img)
            .iter()
            .all(|f| f.category != MetadataCategory::Gps));
        for i in 0..a.len() {
            let mut f = a.by_index(i).unwrap();
            let mut s = Vec::new();
            f.read_to_end(&mut s).unwrap();
            assert!(
                !String::from_utf8_lossy(&s).contains("Jane"),
                "Jane left in {}",
                f.name()
            );
        }
    }
}
