mod commands;
mod formats;
mod presets;
mod types;

use commands::{inspect::inspect_file, strip::strip_file};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

const SUPPORTED_EXTS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "tiff", "tif", "gif", "bmp", "avif", "heic", "heif", "pdf",
    "docx", "xlsx", "pptx", "odt", "ods", "odp", "rtf", "svg", "mp3", "flac", "ogg", "oga", "opus",
    "wav", "wave", "aiff", "aif", "m4a", "mp4", "m4v", "mov", "mkv", "webm",
];

const TRAY_ID: &str = "zms-tray";

#[tauri::command]
async fn scan_folder(path: String) -> Vec<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut out = Vec::new();
        collect_files(std::path::Path::new(&path), &mut out, 0);
        out.sort();
        out
    })
    .await
    .unwrap_or_default()
}

fn collect_files(dir: &std::path::Path, out: &mut Vec<String>, depth: usize) {
    if depth > 32 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let p = entry.path();
        if kind.is_dir() {
            collect_files(&p, out, depth + 1);
        } else if kind.is_file() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') && name.contains(".zms-") {
                continue;
            }
            if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                if SUPPORTED_EXTS.contains(&ext.to_lowercase().as_str()) {
                    out.push(p.to_string_lossy().to_string());
                }
            }
        }
    }
}

#[tauri::command]
async fn get_presets() -> Vec<serde_json::Value> {
    use serde_json::json;
    vec![
        json!({ "id": "max_privacy", "label": "Max privacy", "description": "Removes everything it can find. Only the photo orientation stays." }),
        json!({ "id": "keep_quality", "label": "Keep quality", "description": "Removes location and author. Keeps camera settings, dates and colour profile." }),
        json!({ "id": "social_media", "label": "Social media", "description": "Removes location, author and dates. Keeps camera settings and colour profile." }),
        json!({ "id": "documents_only", "label": "Documents", "description": "Removes author, dates and software names. Leaves camera data in photos." }),
    ]
}

#[tauri::command]
async fn get_strip_options(preset_id: String) -> types::StripOptions {
    presets::from_id(&preset_id)
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    let _ = app.remove_tray_by_id(TRAY_ID);
}

#[tauri::command]
fn hide_to_tray(app: AppHandle) -> Result<(), String> {
    if app.tray_by_id(TRAY_ID).is_none() {
        let show = MenuItem::with_id(&app, "show", "Show ZMetadata Stripper", true, None::<&str>)
            .map_err(|e| e.to_string())?;
        let quit = MenuItem::with_id(&app, "quit", "Quit", true, None::<&str>)
            .map_err(|e| e.to_string())?;
        let menu = Menu::with_items(&app, &[&show, &quit]).map_err(|e| e.to_string())?;
        let mut builder = TrayIconBuilder::with_id(TRAY_ID)
            .tooltip("ZMetadata Stripper")
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_menu_event(|app, event| match event.id().as_ref() {
                "show" => show_main(app),
                "quit" => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    show_main(tray.app_handle());
                }
            });
        if let Some(icon) = app.default_window_icon() {
            builder = builder.icon(icon.clone());
        }
        builder.build(&app).map_err(|e| e.to_string())?;
    }
    let w = app.get_webview_window("main").ok_or("No main window")?;
    w.hide().map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            inspect_file,
            strip_file,
            get_presets,
            get_strip_options,
            scan_folder,
            hide_to_tray,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
