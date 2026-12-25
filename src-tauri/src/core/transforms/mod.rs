pub mod custom_actions;
pub mod datetime;
pub mod decode;
pub mod dev_tools;
pub mod diff;
pub mod json_codegen;
pub mod smart_actions;
pub mod text_format;
pub mod url;

pub use custom_actions::*;
pub use datetime::*;
pub use decode::*;
pub use dev_tools::*;
pub use diff::*;
pub use json_codegen::*;
pub use smart_actions::*;
pub use text_format::*;
pub use url::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::RedactorRules;
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;

    #[test]
    fn cleans_tracking_urls_preserving_business_params() {
        let dirty = "https://www.bilibili.com/video/BV1xx?p=2&utm_source=copy&vd_source=abc123&spm_id_from=333.999#t=10";
        assert_eq!(
            clean_tracking_url(dirty).as_deref(),
            Some("https://www.bilibili.com/video/BV1xx?p=2#t=10")
        );
        assert_eq!(clean_tracking_url("https://example.com/page?id=7"), None);
    }

    #[test]
    fn parses_timestamps_and_dates() {
        let (v, is_ms) = parse_unix_timestamp("1733456000").unwrap();
        assert_eq!(v, 1733456000);
        assert!(!is_ms);
        assert!(format_timestamp_local(v, is_ms)
            .unwrap()
            .starts_with("2024-"));

        let (v_ms, is_ms2) = parse_unix_timestamp("1733456000123").unwrap();
        assert_eq!(v_ms, 1733456000123);
        assert!(is_ms2);
        assert!(format_timestamp_local(v_ms, is_ms2)
            .unwrap()
            .ends_with(".123"));
    }

    #[test]
    fn converts_json_to_ts_rust_and_yaml() {
        let sample =
            r#"{"userId": 42, "displayName": "ClipMaster", "active": true, "tags": ["a", "b"]}"#;
        let ts = json_to_typescript(sample).unwrap();
        assert!(ts.contains("export interface Root"));
        assert!(ts.contains("userId: number;"));
        assert!(ts.contains("tags: string[];"));

        let rs = json_to_rust_struct(sample).unwrap();
        assert!(rs.contains("pub struct Root"));
        assert!(rs.contains("#[serde(rename = \"userId\")]"));
        assert!(rs.contains("pub user_id: i64,"));

        let yml = json_to_yaml(sample).unwrap();
        assert!(yml.contains("userId: 42"));
        assert!(yml.contains("displayName: ClipMaster"));
        assert!(yml.contains("- a"));
    }

    #[test]
    fn decodes_jwt_and_base64() {
        let jwt = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiJ1c2VyXzEiLCJleHAiOjE5MDAwMDAwMDB9.signature123";
        let dec = decode_jwt(jwt).unwrap();
        assert!(dec.payload_pretty.contains("\"sub\": \"user_1\""));
        assert!(dec.summary.contains("alg=HS256"));

        let b64 = STANDARD.encode("Hello ClipMaster Rust!");
        assert_eq!(
            try_decode_base64_utf8(&b64).as_deref(),
            Some("Hello ClipMaster Rust!")
        );
    }

    #[test]
    fn cleans_pdf_breaks_and_adds_pangu_spacing() {
        let messy =
            "使用Rust编写的\nClipMaster支持Windows11原生\nOCR识别。\n\n第二段English与中文混排。";
        let cleaned = clean_pdf_and_web_text(messy);
        assert_eq!(
            cleaned,
            "使用 Rust 编写的 ClipMaster 支持 Windows11 原生 OCR 识别。\n\n第二段 English 与中文混排。"
        );
    }

    #[test]
    fn emits_english_smart_action_labels_when_requested() {
        let actions = detect_smart_actions(
            None,
            "https://example.com/?utm_source=x&id=1",
            &RedactorRules::default(),
            "",
            None,
            true,
        );
        let url_clean = actions.iter().find(|a| a.id == "url_clean").unwrap();
        assert_eq!(url_clean.category, "Link");
        assert!(url_clean.title.contains("Clean URL"));
        let (title, out) = execute_smart_action(
            None,
            "https://example.com/?utm_source=x&id=1",
            "url_clean",
            &RedactorRules::default(),
            "",
            None,
            true,
        )
        .unwrap();
        assert_eq!(title, "Cleaned URL");
        assert_eq!(out, "https://example.com/?id=1");
    }
}
