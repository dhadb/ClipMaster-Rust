pub mod backup_sync;
pub mod history;
pub mod images_ocr;
pub mod lan_transfer;
pub mod paste_queue;
pub mod pin_window;
pub mod redactor_actions;
pub mod settings_window;
pub mod updater;

pub use settings_window::is_allowed_reveal_path;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::image_pipeline::ImagePipeline;
    use crate::models::ClipboardItem;
    use crate::storage::crypto::AppCipher;

    #[test]
    fn reveal_allowlist_permits_updates_dir_and_blocks_traversal() {
        let base = std::env::temp_dir().join(format!("cm-reveal-test-{}", uuid::Uuid::new_v4()));
        let images_dir = base.join("images");
        let updates_dir = base.join("updates");
        std::fs::create_dir_all(&images_dir).unwrap();
        std::fs::create_dir_all(&updates_dir).unwrap();

        let installer = updates_dir.join("ClipMaster_2.1.3_x64-setup.exe");
        let outside = base.join("secret.txt");
        std::fs::write(&installer, b"exe").unwrap();
        std::fs::write(&outside, b"secret").unwrap();

        let images =
            ImagePipeline::new(images_dir.clone(), AppCipher::from_raw_key([9u8; 32])).unwrap();
        let unreferenced_img = images_dir.join("vault-only.png");
        std::fs::write(&unreferenced_img, b"enc").unwrap();
        let history = vec![ClipboardItem {
            id: "1".to_string(),
            title: None,
            content: r"C:\Temp\recorded.txt".to_string(),
            html: None,
            rtf: None,
            has_html: false,
            has_rtf: false,
            item_type: "file-path".to_string(),
            timestamp: 1,
            pinned: false,
            favorited: false,
            copy_count: 1,
            first_timestamp: 1,
            copy_timestamps: vec![1],
            workspace: None,
            workspace_manual: false,
            source_application: None,
            image_path: None,
            files: Some(vec![r"C:\Temp\recorded.txt".to_string()]),
            tags: Vec::new(),
            ocr_text: None,
            trigger_keyword: None,
            vault: false,
            content_truncated: false,
            content_length: 0,
            ocr_truncated: false,
            has_template: false,
            has_interactive_template: false,
            ..ClipboardItem::default()
        }];

        assert!(is_allowed_reveal_path(
            &installer.to_string_lossy(),
            &history,
            &images,
            &updates_dir
        ));
        let traversal = updates_dir.join("..").join("secret.txt");
        assert!(!is_allowed_reveal_path(
            &traversal.to_string_lossy(),
            &history,
            &images,
            &updates_dir
        ));
        assert!(!is_allowed_reveal_path(
            &outside.to_string_lossy(),
            &history,
            &images,
            &updates_dir
        ));
        assert!(!is_allowed_reveal_path(
            r"C:\Windows\nonexistent-clipmaster-99999.txt",
            &history,
            &images,
            &updates_dir
        ));
        assert!(!is_allowed_reveal_path(
            &unreferenced_img.to_string_lossy(),
            &history,
            &images,
            &updates_dir
        ));
        assert!(is_allowed_reveal_path(
            r"C:\Temp\recorded.txt",
            &history,
            &images,
            &updates_dir
        ));

        let _ = std::fs::remove_dir_all(&base);
    }
}
