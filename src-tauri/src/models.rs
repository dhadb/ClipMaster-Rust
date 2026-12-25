use serde::{Deserialize, Serialize};

pub const CLIPBOARD_TYPES: &[&str] = &[
    "text",
    "link",
    "email",
    "color",
    "number",
    "code",
    "long-text",
    "json",
    "markdown",
    "file-path",
    "file-list",
    "phone",
    "image",
];

pub const MAX_TEXT_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_HISTORY_TEXT_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_IMAGE_EDGE: u32 = 4096;
pub const MAX_IMAGE_PIXELS: u64 = 16_000_000;
pub const THUMBNAIL_EDGE: u32 = 256;
pub const MAX_THUMBNAIL_BYTES: usize = 256 * 1024;
pub const MAX_TAGS: usize = 8;
pub const MAX_TAG_LENGTH: usize = 24;
pub const MAX_TITLE_LENGTH: usize = 80;
pub const MAX_TRIGGER_LENGTH: usize = 32;
pub const MAX_CUSTOM_REDACTOR_RULES: usize = 32;
pub const MAX_APP_PASTE_RULES: usize = 32;
pub const MAX_COPY_RULES: usize = 32;
pub const MAX_CUSTOM_CHAINS: usize = 24;
pub const MAX_CHAIN_STEPS: usize = 12;
pub const MAX_LOCAL_SCRIPTS: usize = 16;
pub const MAX_COPY_TIMESTAMPS: usize = 20;

pub fn normalize_trigger_keyword(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.chars().count() < 2 || trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    Some(trimmed.chars().take(MAX_TRIGGER_LENGTH).collect())
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardItem {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger_keyword: Option<String>,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rtf: Option<String>,
    #[serde(default)]
    pub has_html: bool,
    #[serde(default)]
    pub has_rtf: bool,
    #[serde(rename = "type")]
    pub item_type: String,
    pub timestamp: i64,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub favorited: bool,
    #[serde(default)]
    pub vault: bool,
    #[serde(default = "default_copy_count")]
    pub copy_count: i64,
    #[serde(default)]
    pub first_timestamp: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copy_timestamps: Vec<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    #[serde(default)]
    pub workspace_manual: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_application: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_window_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ocr_text: Option<String>,
    #[serde(default)]
    pub content_truncated: bool,
    #[serde(default)]
    pub content_length: usize,
    #[serde(default)]
    pub ocr_truncated: bool,
    #[serde(default)]
    pub has_template: bool,
    #[serde(default)]
    pub has_interactive_template: bool,
    #[serde(skip)]
    pub rich_lazy: bool,
    #[serde(skip)]
    pub cached_dedupe_hash: Option<String>,
}

pub const MAX_SUMMARY_RICH_BYTES: usize = 4096;
pub const MAX_SUMMARY_CONTENT_BYTES: usize = 2048;
pub const MAX_SUMMARY_OCR_BYTES: usize = 1024;

pub fn truncate_utf8_prefix(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

impl ClipboardItem {
    /// Return a slim copy suitable for list IPC broadcasts: preserves metadata
    /// flags while truncating oversized content, OCR text, and HTML/RTF bodies.
    pub fn to_summary(&self) -> Self {
        let mut s = self.clone();
        s.has_html = self.has_html || self.html.as_ref().is_some_and(|h| !h.is_empty());
        s.has_rtf = self.has_rtf || self.rtf.as_ref().is_some_and(|r| !r.is_empty());
        s.content_length = self.content.chars().count();
        s.has_template = crate::core::template::has_template_variables(&self.content);
        s.has_interactive_template =
            !crate::core::template::extract_template_fields(&self.content).is_empty();
        if self.content.len() > MAX_SUMMARY_CONTENT_BYTES {
            s.content = truncate_utf8_prefix(&self.content, MAX_SUMMARY_CONTENT_BYTES);
            s.content_truncated = true;
        } else {
            s.content_truncated = false;
        }
        if let Some(ref ocr) = self.ocr_text {
            if ocr.len() > MAX_SUMMARY_OCR_BYTES {
                s.ocr_text = Some(truncate_utf8_prefix(ocr, MAX_SUMMARY_OCR_BYTES));
                s.ocr_truncated = true;
            } else {
                s.ocr_truncated = false;
            }
        } else {
            s.ocr_truncated = false;
        }
        if s.html
            .as_ref()
            .is_some_and(|h| h.len() > MAX_SUMMARY_RICH_BYTES)
        {
            s.html = None;
        }
        if s.rtf
            .as_ref()
            .is_some_and(|r| r.len() > MAX_SUMMARY_RICH_BYTES)
        {
            s.rtf = None;
        }
        if let Some(ref url) = s.source_url {
            if url.len() > 2048 {
                s.source_url = Some(truncate_utf8_prefix(url, 2048));
            }
        }
        if let Some(ref title) = s.source_window_title {
            if title.len() > 256 {
                s.source_window_title = Some(truncate_utf8_prefix(title, 256));
            }
        }
        s
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryDelta {
    /// "upsert" | "remove" | "reset"
    pub kind: String,
    #[serde(default)]
    pub upserted: Vec<ClipboardItem>,
    #[serde(default)]
    pub deleted_ids: Vec<String>,
    pub total_count: usize,
}

impl HistoryDelta {
    pub fn reset(items: &[ClipboardItem]) -> Self {
        Self {
            kind: "reset".to_string(),
            upserted: items.iter().map(ClipboardItem::to_summary).collect(),
            deleted_ids: Vec::new(),
            total_count: items.len(),
        }
    }

    pub fn upsert(
        upserted: Vec<ClipboardItem>,
        deleted_ids: Vec<String>,
        total_count: usize,
    ) -> Self {
        Self {
            kind: "upsert".to_string(),
            upserted,
            deleted_ids,
            total_count,
        }
    }

    pub fn remove(deleted_ids: Vec<String>, total_count: usize) -> Self {
        Self {
            kind: "remove".to_string(),
            upserted: Vec::new(),
            deleted_ids,
            total_count,
        }
    }
}

fn default_copy_count() -> i64 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedFilter {
    pub id: String,
    pub label: String,
    pub query: String,
    pub filter_type: Option<String>,
    pub time_filter: String,
    pub sort_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SensitiveContentRules {
    #[serde(default = "default_true")]
    pub credentials: bool,
    #[serde(default = "default_true")]
    pub payment_cards: bool,
    #[serde(default = "default_true")]
    pub identity_numbers: bool,
}

impl Default for SensitiveContentRules {
    fn default() -> Self {
        Self {
            credentials: true,
            payment_cards: true,
            identity_numbers: true,
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_redact_hotkey() -> String {
    "CommandOrControl+Shift+R".to_string()
}

fn default_ide_path_mode() -> String {
    "forward-slash".to_string()
}

fn default_quick_paste_position() -> String {
    "cursor-monitor".to_string()
}

fn default_custom_replacement() -> String {
    "[REDACTED]".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CustomRedactorRule {
    pub id: String,
    pub name: String,
    pub pattern: String,
    #[serde(default = "default_custom_replacement")]
    pub replacement: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

pub fn default_markdown_assets_dir() -> String {
    dirs::picture_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("ClipMaster-Assets")
        .to_string_lossy()
        .into_owned()
}

fn default_markdown_link_prefix() -> String {
    "assets/".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactorRules {
    #[serde(default = "default_true")]
    pub private_keys: bool,
    #[serde(default = "default_true")]
    pub jwt: bool,
    #[serde(default = "default_true")]
    pub api_keys: bool,
    #[serde(default = "default_true")]
    pub kv_secrets: bool,
    #[serde(default = "default_true")]
    pub emails: bool,
    #[serde(default = "default_true")]
    pub phones: bool,
    #[serde(default = "default_true")]
    pub payment_cards: bool,
    #[serde(default = "default_true")]
    pub id_numbers: bool,
    #[serde(default = "default_true")]
    pub ip_addresses: bool,
    #[serde(default = "default_true")]
    pub user_paths: bool,
    #[serde(default)]
    pub custom_rules: Vec<CustomRedactorRule>,
}

impl Default for RedactorRules {
    fn default() -> Self {
        Self {
            private_keys: true,
            jwt: true,
            api_keys: true,
            kv_secrets: true,
            emails: true,
            phones: true,
            payment_cards: true,
            id_numbers: true,
            ip_addresses: true,
            user_paths: true,
            custom_rules: Vec::new(),
        }
    }
}

fn default_ocr_language() -> String {
    "auto".to_string()
}

fn default_paste_method() -> String {
    "ctrl-v".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppPasteRule {
    pub id: String,
    pub app_pattern: String,
    #[serde(default = "default_paste_method")]
    pub paste_method: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CustomContextRule {
    pub id: String,
    pub name: String,
    pub app_pattern: String,
    #[serde(default)]
    pub strip_rich: bool,
    #[serde(default)]
    pub clean_pdf: bool,
    #[serde(default = "default_ide_path_mode")]
    pub ide_path_mode: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteFeedbackNotice {
    /// "blocked-uipi" | "send-failed" | "expanded"
    pub status: String,
    pub target_app: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    /// "equal" | "add" | "remove"
    pub kind: String,
    pub left_no: Option<usize>,
    pub right_no: Option<usize>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextDiffResult {
    pub left_title: String,
    pub right_title: String,
    pub added: usize,
    pub removed: usize,
    pub unchanged: usize,
    pub truncated: bool,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinnedCardPayload {
    pub id: String,
    /// "image" | "text"
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_data_url: Option<String>,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub from_vault: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenCaptureResult {
    /// "ocr" | "qr" | "redact" | "pin" | "eyedropper"
    pub mode: String,
    pub text: Option<String>,
    pub qr_codes: Vec<String>,
    pub saved_item_id: Option<String>,
    pub delta: Option<HistoryDelta>,
}

fn default_script_timeout_ms() -> u32 {
    5000
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CopyRule {
    pub id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub app_pattern: String,
    #[serde(default)]
    pub domain_pattern: String,
    #[serde(default)]
    pub window_title_pattern: String,
    #[serde(default)]
    pub item_type: String,
    #[serde(default)]
    pub content_regex: String,
    #[serde(default)]
    pub add_tags: Vec<String>,
    #[serde(default)]
    pub set_workspace: String,
    #[serde(default)]
    pub auto_pin: bool,
    #[serde(default)]
    pub auto_favorite: bool,
    #[serde(default)]
    pub move_to_vault: bool,
    #[serde(default)]
    pub auto_clear_seconds: u32,
    #[serde(default)]
    pub transform_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CustomTransformStep {
    /// "regex" | "builtin"
    pub kind: String,
    #[serde(default)]
    pub pattern: String,
    #[serde(default)]
    pub replacement: String,
    #[serde(default)]
    pub builtin_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CustomTransformChain {
    pub id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub steps: Vec<CustomTransformStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalScriptAction {
    pub id: String,
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default = "default_script_timeout_ms")]
    pub timeout_ms: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextPasteSettings {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub strip_rich_in_chat: bool,
    #[serde(default = "default_true")]
    pub clean_pdf_in_ide: bool,
    #[serde(default = "default_ide_path_mode")]
    pub ide_path_mode: String,
    #[serde(default = "default_true")]
    pub markdown_image_enabled: bool,
    #[serde(default = "default_markdown_assets_dir")]
    pub markdown_assets_dir: String,
    #[serde(default = "default_markdown_link_prefix")]
    pub markdown_link_prefix: String,
    #[serde(default = "default_true")]
    pub smart_ranking: bool,
    #[serde(default)]
    pub app_paste_rules: Vec<AppPasteRule>,
    #[serde(default)]
    pub custom_rules: Vec<CustomContextRule>,
}

impl Default for ContextPasteSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            strip_rich_in_chat: true,
            clean_pdf_in_ide: true,
            ide_path_mode: default_ide_path_mode(),
            markdown_image_enabled: true,
            markdown_assets_dir: default_markdown_assets_dir(),
            markdown_link_prefix: default_markdown_link_prefix(),
            smart_ranking: true,
            app_paste_rules: Vec::new(),
            custom_rules: Vec::new(),
        }
    }
}

fn default_update_interval_hours() -> u32 {
    24
}

fn default_sync_scope() -> String {
    "favorites-and-templates".to_string()
}

fn default_sync_interval_minutes() -> u32 {
    5
}

fn default_max_sync_image_kb() -> u32 {
    1024
}

fn default_auto_clear_otp_seconds() -> u32 {
    30
}

fn default_auto_clear_redacted_seconds() -> u32 {
    60
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardClearStatus {
    pub active: bool,
    pub clear_at: i64,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppLockStatus {
    pub enabled: bool,
    pub locked: bool,
    pub vault_unlocked: bool,
    pub has_pin: bool,
    pub windows_hello_available: bool,
    pub use_windows_hello: bool,
    pub vault_only: bool,
    pub idle_minutes: u32,
    pub lock_on_session_lock: bool,
    #[serde(default)]
    pub vault_crypto_active: bool,
    #[serde(default)]
    pub vault_allow_windows_hello: bool,
    #[serde(default)]
    pub vault_requires_pin_unlock: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncDeviceInfo {
    pub device_id: String,
    pub file_name: String,
    pub is_self: bool,
    pub size_bytes: u64,
    pub modified_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncedConfigBundle {
    pub updated_at: i64,
    #[serde(default)]
    pub custom_redactor_rules: Vec<CustomRedactorRule>,
    #[serde(default)]
    pub copy_rules: Vec<CopyRule>,
    #[serde(default)]
    pub custom_transform_chains: Vec<CustomTransformChain>,
    #[serde(default)]
    pub app_paste_rules: Vec<AppPasteRule>,
    #[serde(default)]
    pub custom_context_rules: Vec<CustomContextRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderSyncSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub sync_dir: String,
    #[serde(default)]
    pub device_id: String,
    #[serde(default = "default_sync_scope")]
    pub scope: String,
    #[serde(default = "default_sync_interval_minutes")]
    pub interval_minutes: u32,
    #[serde(default)]
    pub sync_favorite_images: bool,
    #[serde(default = "default_max_sync_image_kb")]
    pub max_sync_image_kb: u32,
    #[serde(default)]
    pub sync_config: bool,
}

impl Default for FolderSyncSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            sync_dir: String::new(),
            device_id: String::new(),
            scope: default_sync_scope(),
            interval_minutes: default_sync_interval_minutes(),
            sync_favorite_images: false,
            max_sync_image_kb: default_max_sync_image_kb(),
            sync_config: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderSyncStatus {
    pub enabled: bool,
    pub sync_dir: String,
    pub device_id: String,
    pub scope: String,
    pub interval_minutes: u32,
    pub has_passphrase: bool,
    pub last_sync_at: Option<i64>,
    pub last_error: Option<String>,
    pub remote_devices: usize,
    pub synced_items: usize,
    #[serde(default)]
    pub sync_config: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub max_history: usize,
    pub hotkey: String,
    pub search_hotkey: String,
    pub clear_hotkey: String,
    #[serde(default = "default_redact_hotkey")]
    pub redact_hotkey: String,
    #[serde(default)]
    pub plain_paste_hotkey: String,
    #[serde(default)]
    pub pause_toggle_hotkey: String,
    #[serde(default = "default_quick_paste_position")]
    pub quick_paste_position: String,
    #[serde(default)]
    pub last_quick_x: Option<i32>,
    #[serde(default)]
    pub last_quick_y: Option<i32>,
    pub auto_start: bool,
    pub minimize_to_tray: bool,
    pub theme: String,
    pub accent_color: String,
    pub language: String,
    pub opacity: f64,
    pub font_size: u32,
    pub window_width: u32,
    pub window_height: u32,
    pub show_preview: bool,
    pub list_density: String,
    pub copy_on_select: bool,
    pub record_images: bool,
    pub sound_enabled: bool,
    pub ignore_sensitive: bool,
    pub sensitive_rules: SensitiveContentRules,
    pub blocked_applications: Vec<String>,
    #[serde(default)]
    pub blocked_domains: Vec<String>,
    #[serde(default)]
    pub blocked_window_titles: Vec<String>,
    pub ignored_patterns: Vec<String>,
    pub hide_after_copy: bool,
    pub quick_paste: bool,
    pub recent_searches: Vec<String>,
    pub saved_filters: Vec<SavedFilter>,
    pub auto_delete_days: u32,
    pub verification_code_ttl_minutes: u32,
    #[serde(default = "default_auto_clear_otp_seconds")]
    pub auto_clear_otp_seconds: u32,
    #[serde(default = "default_auto_clear_redacted_seconds")]
    pub auto_clear_redacted_seconds: u32,
    #[serde(default)]
    pub app_lock_enabled: bool,
    #[serde(default = "default_true")]
    pub app_lock_use_windows_hello: bool,
    #[serde(default)]
    pub app_lock_idle_minutes: u32,
    #[serde(default = "default_true")]
    pub app_lock_on_session_lock: bool,
    #[serde(default)]
    pub app_lock_vault_only: bool,
    #[serde(default)]
    pub vault_allow_windows_hello: bool,
    pub auto_check_updates: bool,
    #[serde(default = "default_update_interval_hours")]
    pub update_check_interval_hours: u32,
    #[serde(default = "default_true")]
    pub vibrancy_enabled: bool,
    #[serde(default = "default_true")]
    pub ocr_enabled: bool,
    #[serde(default = "default_ocr_language")]
    pub ocr_language: String,
    #[serde(default)]
    pub text_expander_enabled: bool,
    #[serde(default = "default_true")]
    pub text_expander_restore_clipboard: bool,
    #[serde(default)]
    pub text_expander_require_delimiter: bool,
    #[serde(default = "default_true")]
    pub text_expander_ime_guard: bool,
    #[serde(default)]
    pub capture_ocr_hotkey: String,
    #[serde(default)]
    pub redactor_rules: RedactorRules,
    #[serde(default)]
    pub context_paste: ContextPasteSettings,
    #[serde(default)]
    pub auto_clean_urls: bool,
    #[serde(default)]
    pub legacy_banner_dismissed: bool,
    #[serde(default)]
    pub folder_sync: FolderSyncSettings,
    #[serde(default)]
    pub copy_rules: Vec<CopyRule>,
    #[serde(default)]
    pub custom_scripts_enabled: bool,
    #[serde(default)]
    pub custom_transform_chains: Vec<CustomTransformChain>,
    #[serde(default)]
    pub local_script_actions: Vec<LocalScriptAction>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            max_history: 1000,
            // Coexistence-safe defaults so we never clash with the installed Electron ClipMaster
            hotkey: "Alt+Shift+V".to_string(),
            search_hotkey: "Alt+Shift+F".to_string(),
            clear_hotkey: "Alt+Shift+Delete".to_string(),
            redact_hotkey: default_redact_hotkey(),
            plain_paste_hotkey: String::new(),
            pause_toggle_hotkey: String::new(),
            quick_paste_position: default_quick_paste_position(),
            last_quick_x: None,
            last_quick_y: None,
            auto_start: false,
            minimize_to_tray: true,
            theme: "graphite".to_string(),
            accent_color: "theme".to_string(),
            language: "system".to_string(),
            opacity: 0.96,
            font_size: 14,
            window_width: 460,
            window_height: 640,
            show_preview: true,
            list_density: "normal".to_string(),
            copy_on_select: true,
            record_images: true,
            sound_enabled: false,
            ignore_sensitive: true,
            sensitive_rules: SensitiveContentRules::default(),
            blocked_applications: Vec::new(),
            blocked_domains: Vec::new(),
            blocked_window_titles: Vec::new(),
            ignored_patterns: Vec::new(),
            hide_after_copy: false,
            quick_paste: true,
            recent_searches: Vec::new(),
            saved_filters: Vec::new(),
            auto_delete_days: 30,
            verification_code_ttl_minutes: 10,
            auto_clear_otp_seconds: default_auto_clear_otp_seconds(),
            auto_clear_redacted_seconds: default_auto_clear_redacted_seconds(),
            app_lock_enabled: false,
            app_lock_use_windows_hello: true,
            app_lock_idle_minutes: 0,
            app_lock_on_session_lock: true,
            app_lock_vault_only: false,
            vault_allow_windows_hello: false,
            auto_check_updates: false,
            update_check_interval_hours: default_update_interval_hours(),
            vibrancy_enabled: true,
            ocr_enabled: true,
            ocr_language: default_ocr_language(),
            text_expander_enabled: false,
            text_expander_restore_clipboard: true,
            text_expander_require_delimiter: false,
            text_expander_ime_guard: true,
            capture_ocr_hotkey: String::new(),
            redactor_rules: RedactorRules::default(),
            context_paste: ContextPasteSettings::default(),
            auto_clean_urls: false,
            legacy_banner_dismissed: false,
            folder_sync: FolderSyncSettings::default(),
            copy_rules: Vec::new(),
            custom_scripts_enabled: false,
            custom_transform_chains: Vec::new(),
            local_script_actions: Vec::new(),
        }
    }
}

const VALID_THEMES: &[&str] = &[
    "dark",
    "light",
    "graphite",
    "forest",
    "rose",
    "ocean",
    "high-contrast",
    "auto",
];

const VALID_ACCENTS: &[&str] = &["theme", "violet", "teal", "blue", "rose", "amber"];

impl Settings {
    pub fn sanitize(mut self) -> Self {
        self.max_history = self.max_history.clamp(50, 5000);
        if self.hotkey.trim().is_empty() {
            self.hotkey = "Alt+Shift+V".to_string();
        }
        if self.search_hotkey.trim().is_empty() {
            self.search_hotkey = "Alt+Shift+F".to_string();
        }
        self.clear_hotkey = self.clear_hotkey.trim().to_string();
        self.redact_hotkey = self.redact_hotkey.trim().to_string();
        self.plain_paste_hotkey = self.plain_paste_hotkey.trim().to_string();
        self.pause_toggle_hotkey = self.pause_toggle_hotkey.trim().to_string();
        self.capture_ocr_hotkey = self.capture_ocr_hotkey.trim().to_string();
        if self.ocr_language.trim().is_empty() {
            self.ocr_language = default_ocr_language();
        } else {
            self.ocr_language = self.ocr_language.trim().to_string();
        }
        self.context_paste.app_paste_rules = self
            .context_paste
            .app_paste_rules
            .into_iter()
            .filter_map(|mut r| {
                r.app_pattern = r.app_pattern.trim().to_lowercase();
                if r.app_pattern.is_empty() {
                    return None;
                }
                if !matches!(
                    r.paste_method.as_str(),
                    "ctrl-v" | "ctrl-shift-v" | "shift-insert" | "type-as-keys"
                ) {
                    r.paste_method = default_paste_method();
                }
                Some(r)
            })
            .take(MAX_APP_PASTE_RULES)
            .collect();
        self.context_paste.custom_rules = self
            .context_paste
            .custom_rules
            .into_iter()
            .filter_map(|mut r| {
                r.name = r.name.trim().chars().take(48).collect();
                r.app_pattern = r.app_pattern.trim().to_lowercase();
                if r.name.is_empty() || r.app_pattern.is_empty() {
                    return None;
                }
                if !matches!(
                    r.ide_path_mode.as_str(),
                    "off" | "forward-slash" | "quoted" | "forward-slash-quoted"
                ) {
                    r.ide_path_mode = "off".to_string();
                }
                Some(r)
            })
            .take(MAX_APP_PASTE_RULES)
            .collect();
        if !matches!(
            self.quick_paste_position.as_str(),
            "cursor-monitor" | "caret-or-cursor" | "center" | "remember-last"
        ) {
            self.quick_paste_position = default_quick_paste_position();
        }
        self.redactor_rules.custom_rules =
            sanitize_custom_redactor_rules(self.redactor_rules.custom_rules);
        self.copy_rules = sanitize_copy_rules(self.copy_rules);
        self.custom_transform_chains = sanitize_custom_chains(self.custom_transform_chains);
        self.local_script_actions = sanitize_local_scripts(self.local_script_actions);
        self.folder_sync.sync_dir = self.folder_sync.sync_dir.trim().to_string();
        self.folder_sync.device_id = self
            .folder_sync
            .device_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(32)
            .collect();
        if self.folder_sync.scope != "all-text" {
            self.folder_sync.scope = default_sync_scope();
        }
        self.folder_sync.interval_minutes = self.folder_sync.interval_minutes.clamp(1, 1440);
        self.folder_sync.max_sync_image_kb = self.folder_sync.max_sync_image_kb.clamp(64, 4096);
        self.auto_clear_otp_seconds = self.auto_clear_otp_seconds.min(600);
        self.auto_clear_redacted_seconds = self.auto_clear_redacted_seconds.min(600);
        self.app_lock_idle_minutes = self.app_lock_idle_minutes.min(240);
        if !matches!(
            self.context_paste.ide_path_mode.as_str(),
            "off" | "forward-slash" | "quoted" | "forward-slash-quoted"
        ) {
            self.context_paste.ide_path_mode = default_ide_path_mode();
        }
        if self.context_paste.markdown_assets_dir.trim().is_empty() {
            self.context_paste.markdown_assets_dir = default_markdown_assets_dir();
        }
        if !VALID_THEMES.contains(&self.theme.as_str()) {
            self.theme = "graphite".to_string();
        }
        if !VALID_ACCENTS.contains(&self.accent_color.as_str()) {
            self.accent_color = "theme".to_string();
        }
        if self.language != "zh-CN" && self.language != "en-US" {
            self.language = "system".to_string();
        }
        self.opacity = if self.opacity.is_finite() {
            self.opacity.clamp(0.7, 1.0)
        } else {
            0.96
        };
        self.font_size = self.font_size.clamp(12, 18);
        self.window_width = self.window_width.clamp(380, 680);
        self.window_height = self.window_height.clamp(460, 860);
        if self.list_density != "compact" && self.list_density != "comfortable" {
            self.list_density = "normal".to_string();
        }
        self.auto_delete_days = self.auto_delete_days.min(365);
        self.verification_code_ttl_minutes = self.verification_code_ttl_minutes.min(1440);
        self.update_check_interval_hours = self.update_check_interval_hours.clamp(1, 720);
        self.recent_searches = sanitize_recent_searches(&self.recent_searches);
        self.saved_filters = sanitize_saved_filters(self.saved_filters);
        self.blocked_applications = normalize_blocked_apps(&self.blocked_applications);
        self.blocked_domains = normalize_blocked_domains(&self.blocked_domains);
        self.blocked_window_titles = normalize_blocked_window_titles(&self.blocked_window_titles);
        self.ignored_patterns = normalize_ignored_patterns(&self.ignored_patterns);
        self
    }
}

pub fn sanitize_recent_searches(input: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for raw in input {
        let collapsed: String = raw
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(160)
            .collect();
        let key = collapsed.to_lowercase();
        if collapsed.is_empty() || !seen.insert(key) {
            continue;
        }
        out.push(collapsed);
        if out.len() >= 8 {
            break;
        }
    }
    out
}

pub fn sanitize_saved_filters(input: Vec<SavedFilter>) -> Vec<SavedFilter> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for mut f in input {
        f.id = f.id.trim().chars().take(80).collect();
        if f.id.is_empty() || !seen.insert(f.id.clone()) {
            continue;
        }
        f.query = f.query.trim().chars().take(160).collect();
        let label = f.label.trim().chars().take(32).collect::<String>();
        f.label = if label.is_empty() {
            if f.query.is_empty() {
                "Filter".to_string()
            } else {
                f.query.chars().take(32).collect()
            }
        } else {
            label
        };
        if f.time_filter != "today" && f.time_filter != "week" {
            f.time_filter = "all".to_string();
        }
        if f.sort_mode != "oldest" && f.sort_mode != "most-used" && f.sort_mode != "smart" {
            f.sort_mode = "newest".to_string();
        }
        out.push(f);
        if out.len() >= 24 {
            break;
        }
    }
    out
}

pub fn normalize_blocked_domains(input: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for raw in input {
        let cleaned = raw
            .trim()
            .to_ascii_lowercase()
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("")
            .split(':')
            .next()
            .unwrap_or("")
            .trim_start_matches("*.")
            .trim_matches('.')
            .chars()
            .take(128)
            .collect::<String>();
        if cleaned.is_empty() || !seen.insert(cleaned.clone()) {
            continue;
        }
        out.push(cleaned);
        if out.len() >= 100 {
            break;
        }
    }
    out
}

pub fn normalize_blocked_window_titles(input: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for raw in input {
        let cleaned: String = raw
            .chars()
            .map(|c| if (c as u32) < 0x20 { ' ' } else { c })
            .collect::<String>()
            .trim()
            .chars()
            .take(120)
            .collect();
        let key = cleaned.to_lowercase();
        if key.is_empty() || !seen.insert(key) {
            continue;
        }
        out.push(cleaned);
        if out.len() >= 100 {
            break;
        }
    }
    out
}

pub fn normalize_blocked_apps(input: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for raw in input {
        let cleaned = raw
            .trim()
            .trim_end_matches(".exe")
            .trim_end_matches(".EXE")
            .trim()
            .chars()
            .take(120)
            .collect::<String>();
        let key = cleaned.to_lowercase();
        if key.is_empty() || !seen.insert(key) {
            continue;
        }
        out.push(cleaned);
        if out.len() >= 64 {
            break;
        }
    }
    out
}

pub fn normalize_ignored_patterns(input: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for raw in input {
        let trimmed = raw.trim().chars().take(240).collect::<String>();
        if trimmed.is_empty() || !seen.insert(trimmed.clone()) {
            continue;
        }
        if regex::Regex::new(&trimmed).is_ok() {
            out.push(trimmed);
        }
        if out.len() >= 64 {
            break;
        }
    }
    out
}

pub fn normalize_tags(input: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for raw in input {
        let stripped = raw.trim().trim_start_matches('#');
        let tag: String = stripped
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(MAX_TAG_LENGTH)
            .collect();
        let key = tag.to_lowercase();
        if tag.is_empty() || !seen.insert(key) {
            continue;
        }
        out.push(tag);
        if out.len() >= MAX_TAGS {
            break;
        }
    }
    out
}

pub fn normalize_title(input: Option<&str>) -> Option<String> {
    let raw = input?;
    let cleaned: String = raw
        .chars()
        .map(|c| if (c as u32) < 0x20 { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_TITLE_LENGTH)
        .collect();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

pub fn sanitize_custom_redactor_rules(input: Vec<CustomRedactorRule>) -> Vec<CustomRedactorRule> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for mut r in input {
        r.id = r.id.trim().chars().take(64).collect();
        if r.id.is_empty() {
            r.id = uuid::Uuid::new_v4().to_string();
        }
        if !seen.insert(r.id.clone()) {
            continue;
        }
        r.name = r.name.trim().chars().take(40).collect();
        r.pattern = r.pattern.trim().chars().take(240).collect();
        r.replacement = r.replacement.trim().chars().take(64).collect();
        if r.replacement.is_empty() {
            r.replacement = default_custom_replacement();
        }
        if r.name.is_empty() || r.pattern.is_empty() || regex::Regex::new(&r.pattern).is_err() {
            continue;
        }
        out.push(r);
        if out.len() >= MAX_CUSTOM_REDACTOR_RULES {
            break;
        }
    }
    out
}

pub fn sanitize_copy_rules(input: Vec<CopyRule>) -> Vec<CopyRule> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for mut r in input {
        r.id = r.id.trim().chars().take(64).collect();
        if r.id.is_empty() {
            r.id = uuid::Uuid::new_v4().to_string();
        }
        if !seen.insert(r.id.clone()) {
            continue;
        }
        r.name = r.name.trim().chars().take(48).collect();
        r.app_pattern = r
            .app_pattern
            .trim()
            .to_lowercase()
            .chars()
            .take(64)
            .collect();
        r.domain_pattern = r
            .domain_pattern
            .trim()
            .to_ascii_lowercase()
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("")
            .split(':')
            .next()
            .unwrap_or("")
            .trim_start_matches("*.")
            .trim_matches('.')
            .chars()
            .take(128)
            .collect();
        r.window_title_pattern = r
            .window_title_pattern
            .chars()
            .map(|c| if (c as u32) < 0x20 { ' ' } else { c })
            .collect::<String>()
            .trim()
            .chars()
            .take(120)
            .collect();
        r.item_type = r.item_type.trim().to_lowercase();
        if !r.item_type.is_empty() && !CLIPBOARD_TYPES.contains(&r.item_type.as_str()) {
            r.item_type.clear();
        }
        r.content_regex = r.content_regex.trim().chars().take(240).collect();
        if !r.content_regex.is_empty() && regex::Regex::new(&r.content_regex).is_err() {
            continue;
        }
        r.add_tags = normalize_tags(&r.add_tags);
        r.set_workspace = r.set_workspace.trim().chars().take(64).collect();
        r.auto_clear_seconds = r.auto_clear_seconds.min(600);
        r.transform_id = match r.transform_id.trim() {
            "url_clean" | "redact" | "pdf_clean" | "pangu" | "trim_lines" | "json_pretty"
            | "json_minify" => r.transform_id.trim().to_string(),
            _ => String::new(),
        };
        if r.name.is_empty() {
            continue;
        }
        if r.app_pattern.is_empty()
            && r.domain_pattern.is_empty()
            && r.window_title_pattern.is_empty()
            && r.item_type.is_empty()
            && r.content_regex.is_empty()
        {
            continue;
        }
        out.push(r);
        if out.len() >= MAX_COPY_RULES {
            break;
        }
    }
    out
}

pub fn sanitize_custom_chains(input: Vec<CustomTransformChain>) -> Vec<CustomTransformChain> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for mut c in input {
        c.id = c.id.trim().chars().take(64).collect();
        if c.id.is_empty() {
            c.id = uuid::Uuid::new_v4().to_string();
        }
        if !seen.insert(c.id.clone()) {
            continue;
        }
        c.name = c.name.trim().chars().take(48).collect();
        if c.name.is_empty() {
            continue;
        }
        c.steps = c
            .steps
            .into_iter()
            .filter_map(|mut s| {
                if s.kind == "regex" {
                    s.pattern = s.pattern.trim().chars().take(240).collect();
                    s.replacement = s.replacement.chars().take(128).collect();
                    if s.pattern.is_empty() || regex::Regex::new(&s.pattern).is_err() {
                        return None;
                    }
                    s.builtin_id.clear();
                    Some(s)
                } else if s.kind == "builtin" {
                    s.builtin_id = match s.builtin_id.trim() {
                        "url_clean" | "redact" | "pdf_clean" | "pangu" | "trim_lines"
                        | "json_pretty" | "json_minify" | "url_encode" | "url_decode"
                        | "base64_encode" | "base64_decode" | "path_posix" | "path_quote" => {
                            s.builtin_id.trim().to_string()
                        }
                        _ => return None,
                    };
                    s.pattern.clear();
                    s.replacement.clear();
                    Some(s)
                } else {
                    None
                }
            })
            .take(MAX_CHAIN_STEPS)
            .collect();
        if c.steps.is_empty() {
            continue;
        }
        out.push(c);
        if out.len() >= MAX_CUSTOM_CHAINS {
            break;
        }
    }
    out
}

pub fn sanitize_local_scripts(input: Vec<LocalScriptAction>) -> Vec<LocalScriptAction> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for mut s in input {
        s.id = s.id.trim().chars().take(64).collect();
        if s.id.is_empty() {
            s.id = uuid::Uuid::new_v4().to_string();
        }
        if !seen.insert(s.id.clone()) {
            continue;
        }
        s.name = s.name.trim().chars().take(48).collect();
        s.command = s.command.trim().chars().take(512).collect();
        s.args = s
            .args
            .into_iter()
            .map(|a| a.chars().take(256).collect())
            .take(32)
            .collect();
        s.timeout_ms = s.timeout_ms.clamp(500, 15_000);
        if s.name.is_empty() || s.command.is_empty() {
            continue;
        }
        out.push(s);
        if out.len() >= MAX_LOCAL_SCRIPTS {
            break;
        }
    }
    out
}

pub fn normalize_workspace(input: Option<&str>) -> Option<String> {
    let raw = input?;
    let cleaned: String = raw
        .chars()
        .map(|c| if (c as u32) < 0x20 { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(64)
        .collect();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyState {
    pub paused: bool,
    pub pause_until: i64,
    pub pause_mode: Option<String>,
    pub protected_today: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paused_workspace: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageHealth {
    pub encryption: String,
    pub db_path: String,
    pub db_size_bytes: u64,
    pub images_count: usize,
    pub images_size_bytes: u64,
    pub recovered_from_backup: bool,
    pub load_failed: bool,
    pub trimmed_on_save: usize,
    pub last_error: Option<String>,
    #[serde(default)]
    pub portable_mode: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataSecurityStatus {
    pub available: bool,
    pub active: bool,
    pub migrating: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageInfoPayload {
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageCacheCleanupResult {
    pub deleted: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateItemResult {
    pub delta: HistoryDelta,
    pub item_id: Option<String>,
    pub created: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteItemsResult {
    pub delta: HistoryDelta,
    pub deleted: Vec<ClipboardItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportHistoryResult {
    pub delta: HistoryDelta,
    pub imported: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyInspectResult {
    pub found: bool,
    pub legacy_dir: String,
    pub data_file_exists: bool,
    pub encrypted: bool,
    pub total_items: usize,
    pub favorite_items: usize,
    pub pinned_items: usize,
    pub image_items: usize,
    pub image_files_count: usize,
    pub already_migrated_at: Option<i64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyImportOptions {
    #[serde(default = "default_true")]
    pub import_history: bool,
    #[serde(default = "default_true")]
    pub import_images: bool,
    #[serde(default = "default_true")]
    pub import_settings: bool,
}

impl Default for LegacyImportOptions {
    fn default() -> Self {
        Self {
            import_history: true,
            import_images: true,
            import_settings: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyImportResult {
    pub delta: HistoryDelta,
    pub settings: Settings,
    pub imported_items: usize,
    pub imported_images: usize,
    pub skipped_images: usize,
    pub migrated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatus {
    pub hotkey: String,
    pub hotkey_active: bool,
    pub search_hotkey: String,
    pub search_hotkey_active: bool,
    pub clear_hotkey: String,
    pub clear_hotkey_active: bool,
    #[serde(default = "default_redact_hotkey")]
    pub redact_hotkey: String,
    #[serde(default)]
    pub redact_hotkey_active: bool,
    #[serde(default)]
    pub plain_paste_hotkey: String,
    #[serde(default)]
    pub plain_paste_hotkey_active: bool,
    #[serde(default)]
    pub pause_toggle_hotkey: String,
    #[serde(default)]
    pub pause_toggle_hotkey_active: bool,
    #[serde(default)]
    pub capture_ocr_hotkey: String,
    #[serde(default)]
    pub capture_ocr_hotkey_active: bool,
    pub is_coexistence_mode: bool,
    pub conflict_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardItemDraft {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub trigger_keyword: Option<String>,
    pub content: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub favorited: bool,
    #[serde(default)]
    pub vault: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateItemPatch {
    pub title: Option<String>,
    pub trigger_keyword: Option<String>,
    pub content: Option<String>,
    pub tags: Option<Vec<String>>,
    pub workspace: Option<String>,
    pub vault: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchUpdateItemPatch {
    pub pinned: Option<bool>,
    pub favorited: Option<bool>,
    pub vault: Option<bool>,
    pub add_tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CopyOptions {
    #[serde(default)]
    pub paste_after_copy: bool,
    #[serde(default)]
    pub plain_text_only: bool,
    #[serde(default)]
    pub apply_context_transform: Option<bool>,
    #[serde(default)]
    pub raw_template: bool,
    #[serde(default)]
    pub template_inputs: Option<std::collections::HashMap<String, String>>,
    #[serde(default)]
    pub clear_clipboard_after_seconds: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrStatus {
    pub available: bool,
    pub active_language: Option<String>,
    pub available_languages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactionSpan {
    pub kind: String,
    pub label: String,
    pub original_start: usize,
    pub original_end: usize,
    pub redacted_start: usize,
    pub redacted_end: usize,
    pub original_text: String,
    pub replacement: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactionResult {
    pub original: String,
    pub redacted: String,
    pub spans: Vec<RedactionSpan>,
    pub total_redactions: usize,
    pub counts_by_kind: std::collections::HashMap<String, usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartActionPreview {
    pub id: String,
    pub category: String,
    pub title: String,
    pub subtitle: String,
    pub preview: String,
    pub badge: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartActionExecResult {
    pub action_id: String,
    pub title: String,
    pub output: String,
    pub pasted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteQueueEntrySummary {
    pub id: String,
    pub preview: String,
    #[serde(rename = "type")]
    pub item_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PasteQueueState {
    pub active: bool,
    pub auto_advance: bool,
    pub current_index: usize,
    pub total: usize,
    pub entries: Vec<PasteQueueEntrySummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TemplatePromptField {
    pub key: String,
    pub kind: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_value: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateRenderResult {
    pub is_template: bool,
    pub rendered: String,
    pub variables: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<TemplatePromptField>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_offset_from_end: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextPasteNotice {
    pub target_app: String,
    pub rule_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageMaskRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    /// "mosaic" | "blur" | "solid"
    pub style: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OcrSensitiveRegion {
    pub kind: String,
    pub label: String,
    pub text: String,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageRedactionResult {
    pub copied: bool,
    pub pasted: bool,
    pub new_item_id: Option<String>,
    pub delta: HistoryDelta,
}

/// Resolve whether backend-originated user-facing strings should use English.
/// Explicit `en*` => true, explicit `zh*` => false, `system` => Windows UI
/// language (Chinese primary lang => false, otherwise true). Non-Windows falls
/// back to Chinese to match the app's Chinese-first default.
pub fn is_english_language(language: &str) -> bool {
    let lower = language.trim().to_ascii_lowercase();
    if lower.starts_with("en") {
        return true;
    }
    if lower.starts_with("zh") {
        return false;
    }
    #[cfg(windows)]
    {
        let lang_id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
        (lang_id & 0x3ff) != 0x04
    }
    #[cfg(not(windows))]
    {
        false
    }
}
