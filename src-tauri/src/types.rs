use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetadataField {
    pub name: String,
    pub value: String,
    pub category: MetadataCategory,
    pub risk: RiskLevel,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum MetadataCategory {
    Gps,
    Author,
    Camera,
    Timestamps,
    Software,
    Iptc,
    Xmp,
    Other,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum RiskLevel {
    Critical,
    High,
    Medium,
    Low,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StripOptions {
    pub preset: String,
    pub strip_gps: bool,
    pub strip_author: bool,
    pub strip_camera: bool,
    pub strip_timestamps: bool,
    #[serde(default = "yes")]
    pub strip_software: bool,
    pub strip_icc: bool,
    pub strip_iptc: bool,
    pub strip_xmp: bool,
    pub strip_makernotes: bool,
    pub strip_thumbnail: bool,
    #[serde(default = "yes")]
    pub strip_other: bool,
    pub inject_neutral: bool,
    pub pdf_full_rewrite: bool,
    pub output_mode: OutputMode,
    pub output_dir: Option<String>,
    pub rename_file: bool,
    #[serde(default)]
    pub backup_original: bool,
}

impl StripOptions {
    pub fn strips(&self, cat: MetadataCategory) -> bool {
        match cat {
            MetadataCategory::Gps => self.strip_gps,
            MetadataCategory::Author => self.strip_author,
            MetadataCategory::Camera => self.strip_camera,
            MetadataCategory::Timestamps => self.strip_timestamps,
            MetadataCategory::Software => self.strip_software,
            MetadataCategory::Iptc => self.strip_iptc,
            MetadataCategory::Xmp => self.strip_xmp,
            MetadataCategory::Other => self.strip_other,
        }
    }

    pub fn removes(&self, f: &MetadataField) -> bool {
        match f.name.as_str() {
            "ICC profile" => self.strip_icc,
            "MakerNote" => self.strip_makernotes,
            "Embedded thumbnail" | "Document thumbnail" => self.strip_thumbnail,
            _ => self.strips(f.category),
        }
    }
}

impl Default for StripOptions {
    fn default() -> Self {
        Self {
            preset: "max_privacy".into(),
            strip_gps: true,
            strip_author: true,
            strip_camera: true,
            strip_timestamps: true,
            strip_software: true,
            strip_icc: true,
            strip_iptc: true,
            strip_xmp: true,
            strip_makernotes: true,
            strip_thumbnail: true,
            strip_other: true,
            inject_neutral: false,
            pdf_full_rewrite: true,
            output_mode: OutputMode::Overwrite,
            output_dir: None,
            rename_file: false,
            backup_original: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum OutputMode {
    Overwrite,
    SaveCopy,
    CustomDir,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StripResult {
    pub success: bool,
    pub output_path: String,
    pub fields_stripped: Vec<MetadataField>,
    pub fields_kept: Vec<MetadataField>,
    pub fields_left: Vec<MetadataField>,
    pub fields_injected: Vec<MetadataField>,
    pub sensitivity_score: u32,
    pub bytes_saved: i64,
    pub backup_path: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectResult {
    pub fields: Vec<MetadataField>,
    pub sensitivity_score: u32,
    pub thumbnail_b64: Option<String>,
    pub format: String,
    pub size: u64,
    pub supported: bool,
}
