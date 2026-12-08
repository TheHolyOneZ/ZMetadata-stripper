use std::fs;
use std::path::Path;

use crate::formats::{self, detect_format, FileFormat};
use crate::types::{InspectResult, MetadataCategory, MetadataField, RiskLevel};

#[tauri::command]
pub async fn inspect_file(path: String) -> Result<InspectResult, String> {
    tauri::async_runtime::spawn_blocking(move || inspect_path(Path::new(&path)))
        .await
        .map_err(|e| e.to_string())?
}

pub fn inspect_path(p: &Path) -> Result<InspectResult, String> {
    let data = fs::read(p).map_err(|e| e.to_string())?;
    let fmt = detect_format(p, &data);
    let fields = formats::inspect(&fmt, p, &data)
        .map_err(|e| format!("Could not read {}: {e}", fmt.label()))?;
    let thumbnail_b64 = match fmt {
        FileFormat::Jpeg
        | FileFormat::Png
        | FileFormat::Webp
        | FileFormat::Gif
        | FileFormat::Bmp
        | FileFormat::Tiff => formats::image::thumbnail_b64(&data),
        _ => None,
    };
    Ok(InspectResult {
        sensitivity_score: compute_score(&fields),
        fields,
        thumbnail_b64,
        format: fmt.label().to_string(),
        size: data.len() as u64,
        supported: fmt.is_supported(),
    })
}

pub fn compute_score(fields: &[MetadataField]) -> u32 {
    let mut score: u32 = 0;
    for f in fields {
        let pts = match f.risk {
            RiskLevel::Critical => 40,
            RiskLevel::High => 20,
            RiskLevel::Medium => 10,
            RiskLevel::Low => 2,
        };
        score = (score + pts).min(100);
    }
    if fields.iter().any(|f| f.category == MetadataCategory::Gps) {
        score = score.max(80);
    }
    score
}
