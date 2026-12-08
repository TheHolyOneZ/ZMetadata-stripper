use crate::types::StripOptions;

pub fn max_privacy() -> StripOptions {
    StripOptions {
        preset: "max_privacy".into(),
        pdf_full_rewrite: true,
        ..Default::default()
    }
}

pub fn keep_quality() -> StripOptions {
    StripOptions {
        preset: "keep_quality".into(),
        strip_camera: false,
        strip_timestamps: false,
        strip_icc: false,
        strip_makernotes: true,
        pdf_full_rewrite: false,
        ..Default::default()
    }
}

pub fn social_media() -> StripOptions {
    StripOptions {
        preset: "social_media".into(),
        strip_camera: false,
        strip_icc: false,
        pdf_full_rewrite: false,
        ..Default::default()
    }
}

pub fn documents_only() -> StripOptions {
    StripOptions {
        preset: "documents_only".into(),
        strip_camera: false,
        strip_icc: false,
        strip_iptc: false,
        strip_makernotes: false,
        strip_thumbnail: false,
        pdf_full_rewrite: true,
        ..Default::default()
    }
}

pub fn from_id(id: &str) -> StripOptions {
    match id {
        "keep_quality" => keep_quality(),
        "social_media" => social_media(),
        "documents_only" => documents_only(),
        _ => max_privacy(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::MetadataCategory;

    #[test]
    fn keep_quality_keeps_camera_and_dates_but_not_location() {
        let o = keep_quality();
        assert!(o.strips(MetadataCategory::Gps));
        assert!(o.strips(MetadataCategory::Author));
        assert!(!o.strips(MetadataCategory::Camera));
        assert!(!o.strips(MetadataCategory::Timestamps));
        assert!(!o.strip_icc);
    }

    #[test]
    fn unknown_preset_falls_back_to_max_privacy() {
        let o = from_id("nope");
        assert_eq!(o.preset, "max_privacy");
        for c in [
            MetadataCategory::Gps,
            MetadataCategory::Author,
            MetadataCategory::Camera,
            MetadataCategory::Timestamps,
            MetadataCategory::Software,
            MetadataCategory::Iptc,
            MetadataCategory::Xmp,
            MetadataCategory::Other,
        ] {
            assert!(o.strips(c));
        }
    }
}
