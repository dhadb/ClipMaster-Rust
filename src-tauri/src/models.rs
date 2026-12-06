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
pub const MAX_COPY_TIMESTAMPS: usize = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardItem {
    pub id: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rtf: Option<String>,
    #[serde(rename = "type")]
    pub item_type: String,
    pub timestamp: i64,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub favorited: bool,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub max_history: usize,
    pub hotkey: String,
    pub search_hotkey: String,
    pub clear_hotkey: String,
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
    pub ignored_patterns: Vec<String>,
    pub hide_after_copy: bool,
    pub quick_paste: bool,
    pub recent_searches: Vec<String>,
    pub saved_filters: Vec<SavedFilter>,
    pub auto_delete_days: u32,
    pub verification_code_ttl_minutes: u32,
    pub auto_check_updates: bool,
    #[serde(default = "default_true")]
    pub vibrancy_enabled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            max_history: 1000,
            // Coexistence-safe defaults so we never clash with the installed Electron ClipMaster
            hotkey: "Alt+Shift+V".to_string(),
            search_hotkey: "Alt+Shift+F".to_string(),
            clear_hotkey: "Alt+Shift+Delete".to_string(),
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
            ignored_patterns: Vec::new(),
            hide_after_copy: false,
            quick_paste: true,
            recent_searches: Vec::new(),
            saved_filters: Vec::new(),
            auto_delete_days: 30,
            verification_code_ttl_minutes: 10,
            auto_check_updates: false,
            vibrancy_enabled: true,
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
        if self.clear_hotkey.trim().is_empty() {
            self.clear_hotkey = "Alt+Shift+Delete".to_string();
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
        self.recent_searches = sanitize_recent_searches(&self.recent_searches);
        self.saved_filters = sanitize_saved_filters(self.saved_filters);
        self.blocked_applications = normalize_blocked_apps(&self.blocked_applications);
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
        if f.sort_mode != "oldest" && f.sort_mode != "most-used" {
            f.sort_mode = "newest".to_string();
        }
        out.push(f);
        if out.len() >= 24 {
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
    pub history: Vec<ClipboardItem>,
    pub item_id: Option<String>,
    pub created: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteItemsResult {
    pub history: Vec<ClipboardItem>,
    pub deleted: Vec<ClipboardItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportHistoryResult {
    pub history: Vec<ClipboardItem>,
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
    pub history: Vec<ClipboardItem>,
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
    pub is_coexistence_mode: bool,
    pub conflict_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardItemDraft {
    pub content: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub favorited: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateItemPatch {
    pub content: Option<String>,
    pub tags: Option<Vec<String>>,
    pub workspace: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchUpdateItemPatch {
    pub pinned: Option<bool>,
    pub favorited: Option<bool>,
    pub add_tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyOptions {
    #[serde(default)]
    pub paste_after_copy: bool,
    #[serde(default)]
    pub plain_text_only: bool,
}
