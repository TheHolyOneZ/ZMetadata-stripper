use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

use super::inspect::compute_score;
use crate::formats::{self, detect_format};
use crate::types::{MetadataField, OutputMode, StripOptions, StripResult};

#[tauri::command]
pub async fn strip_file(path: String, options: StripOptions) -> Result<StripResult, String> {
    let p = path.clone();
    let res = tauri::async_runtime::spawn_blocking(move || strip_path(Path::new(&p), &options))
        .await
        .map_err(|e| e.to_string())?;
    Ok(res.unwrap_or_else(|e| failure(&path, format!("{e:#}"))))
}

fn failure(path: &str, error: String) -> StripResult {
    StripResult {
        success: false,
        output_path: path.to_string(),
        fields_stripped: vec![],
        fields_kept: vec![],
        fields_left: vec![],
        fields_injected: vec![],
        sensitivity_score: 0,
        bytes_saved: 0,
        backup_path: None,
        error: Some(error),
    }
}

fn same(a: &MetadataField, b: &MetadataField) -> bool {
    a.name == b.name && a.value == b.value
}

pub fn strip_path(p: &Path, options: &StripOptions) -> Result<StripResult> {
    let original = fs::read(p).with_context(|| format!("Could not read {}", p.display()))?;
    let original_size = original.len() as i64;
    let fmt = detect_format(p, &original);
    if !fmt.is_supported() {
        anyhow::bail!("{} files are not supported", fmt.label());
    }
    let before = formats::inspect(&fmt, p, &original).unwrap_or_default();

    let stripped = formats::strip(&fmt, p, original.clone(), options)?;
    let output_path = resolve_output_path(p, options)?;
    let overwriting = output_path == p;

    let backup_path = if overwriting && options.backup_original && stripped != original {
        let b = backup_path_for(p);
        fs::copy(p, &b)
            .with_context(|| format!("Could not back up the original to {}", b.display()))?;
        Some(b)
    } else {
        None
    };

    write_atomic(&output_path, &stripped)?;

    let after_data = fs::read(&output_path).context("Could not read the cleaned file back")?;
    let kept = formats::inspect(&fmt, &output_path, &after_data)
        .context("The cleaned file could not be read back")?;
    let stripped_fields: Vec<MetadataField> = before
        .iter()
        .filter(|b| !kept.iter().any(|k| same(b, k)))
        .cloned()
        .collect();
    let left: Vec<MetadataField> = kept
        .iter()
        .filter(|k| options.removes(k))
        .cloned()
        .collect();

    Ok(StripResult {
        success: true,
        output_path: output_path.to_string_lossy().to_string(),
        fields_stripped: stripped_fields,
        sensitivity_score: compute_score(&kept),
        fields_kept: kept,
        fields_left: left,
        fields_injected: vec![],
        bytes_saved: original_size - stripped.len() as i64,
        backup_path: backup_path.map(|b| b.to_string_lossy().to_string()),
        error: None,
    })
}

fn write_atomic(target: &Path, data: &[u8]) -> Result<()> {
    let dir = target
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir).with_context(|| format!("Could not create {}", dir.display()))?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.zms-{}", uuid::Uuid::new_v4().simple()));
    fs::write(&tmp, data).with_context(|| format!("Could not write to {}", dir.display()))?;
    if let Ok(meta) = fs::metadata(target) {
        let _ = fs::set_permissions(&tmp, meta.permissions());
    }
    if let Err(e) = fs::rename(&tmp, target) {
        let _ = fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("Could not replace {}", target.display()));
    }
    Ok(())
}

fn split_name(src: &Path) -> (String, String) {
    let stem = src
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let ext = src
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (stem, ext)
}

fn backup_path_for(src: &Path) -> PathBuf {
    let dir = src.parent().unwrap_or(Path::new("."));
    let (stem, ext) = split_name(src);
    let mut candidate = dir.join(format!("{stem}.orig{ext}"));
    let mut n = 2;
    while candidate.exists() {
        candidate = dir.join(format!("{stem}.orig-{n}{ext}"));
        n += 1;
    }
    candidate
}

fn resolve_output_path(src: &Path, opts: &StripOptions) -> Result<PathBuf> {
    match opts.output_mode {
        OutputMode::Overwrite => Ok(src.to_path_buf()),
        OutputMode::SaveCopy => {
            let dir = src.parent().unwrap_or(Path::new("."));
            let (stem, ext) = split_name(src);
            Ok(dir.join(format!("{stem}_clean{ext}")))
        }
        OutputMode::CustomDir => {
            let dir = opts
                .output_dir
                .as_deref()
                .filter(|d| !d.trim().is_empty())
                .ok_or_else(|| anyhow::anyhow!("Pick an output folder in Settings first"))?;
            let filename = src.file_name().unwrap_or_default();
            Ok(PathBuf::from(dir).join(filename))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets;

    fn scratch(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zms_cmd_{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn backup_keeps_the_original_bytes() {
        let src = include_bytes!("../../tests/fixtures/tagged.mp3");
        let p = scratch("song.mp3", src);
        let mut o = presets::max_privacy();
        o.backup_original = true;
        let r = strip_path(&p, &o).unwrap();
        let backup = r.backup_path.expect("backup path");
        assert_eq!(fs::read(&backup).unwrap(), src.to_vec());
        assert!(backup.ends_with("song.orig.mp3"));
        assert_ne!(fs::read(&p).unwrap(), src.to_vec());
        let r2 = strip_path(&p, &o).unwrap();
        assert!(r2.backup_path.is_none());
    }

    #[test]
    fn kept_fields_come_from_the_written_file() {
        let src = include_bytes!("../../tests/fixtures/tagged.mp3");
        let p = scratch("song.mp3", src);
        let mut o = presets::max_privacy();
        o.strip_timestamps = false;
        o.output_mode = OutputMode::SaveCopy;
        let r = strip_path(&p, &o).unwrap();
        assert!(r.output_path.ends_with("song_clean.mp3"));
        assert!(!r.fields_kept.is_empty());
        assert!(r.fields_left.is_empty());
        assert!(r.fields_stripped.iter().any(|f| f.name == "Artist"));
        assert_eq!(fs::read(&p).unwrap(), src.to_vec());
    }

    #[test]
    fn unsupported_files_fail_and_stay_untouched() {
        let p = scratch("clip.avi", b"RIFF\x10\0\0\0AVI LIST");
        assert!(strip_path(&p, &presets::max_privacy()).is_err());
        assert_eq!(fs::read(&p).unwrap(), b"RIFF\x10\0\0\0AVI LIST".to_vec());
    }

    #[test]
    fn custom_folder_needs_a_folder() {
        let p = scratch("a.mp3", include_bytes!("../../tests/fixtures/tagged.mp3"));
        let mut o = presets::max_privacy();
        o.output_mode = OutputMode::CustomDir;
        o.output_dir = None;
        assert!(strip_path(&p, &o).is_err());
    }
}
