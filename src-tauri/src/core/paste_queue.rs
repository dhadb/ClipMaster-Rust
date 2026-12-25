use crate::models::{ClipboardItem, PasteQueueEntrySummary, PasteQueueState};
use crate::win32::paste_queue_hook::{install_ctrl_v_hook, uninstall_ctrl_v_hook};
use parking_lot::Mutex;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct PasteQueueEntry {
    pub id: String,
    pub content: String,
    pub item_type: String,
    pub image_path: Option<String>,
    pub files: Option<Vec<String>>,
    pub vault: bool,
}

struct QueueInner {
    active: bool,
    auto_advance: bool,
    current_index: usize,
    entries: Vec<PasteQueueEntry>,
    generation: u64,
    last_activity: Instant,
}

impl Default for QueueInner {
    fn default() -> Self {
        Self {
            active: false,
            auto_advance: false,
            current_index: 0,
            entries: Vec::new(),
            generation: 0,
            last_activity: Instant::now(),
        }
    }
}

#[derive(Clone)]
pub struct PasteQueueManager {
    inner: Arc<Mutex<QueueInner>>,
}

impl Default for PasteQueueManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PasteQueueManager {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(QueueInner::default())),
        }
    }

    pub fn snapshot(&self) -> PasteQueueState {
        let g = self.inner.lock();
        let entries = g
            .entries
            .iter()
            .map(|e| {
                let preview = if e.item_type == "image" {
                    "[图片]".to_string()
                } else {
                    e.content
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                        .chars()
                        .take(56)
                        .collect()
                };
                PasteQueueEntrySummary {
                    id: e.id.clone(),
                    preview,
                    item_type: e.item_type.clone(),
                }
            })
            .collect();
        PasteQueueState {
            active: g.active,
            auto_advance: g.auto_advance,
            current_index: g.current_index,
            total: g.entries.len(),
            entries,
        }
    }

    pub fn contains_vault_entries(&self) -> bool {
        self.inner.lock().entries.iter().any(|e| e.vault)
    }

    pub fn current_entry(&self) -> Option<PasteQueueEntry> {
        let g = self.inner.lock();
        if !g.active {
            return None;
        }
        g.entries.get(g.current_index).cloned()
    }

    pub fn start(
        &self,
        items: Vec<ClipboardItem>,
        auto_advance: bool,
        on_ctrl_v_detected: Arc<dyn Fn() + Send + Sync>,
    ) -> (PasteQueueState, Option<PasteQueueEntry>) {
        if items.is_empty() {
            self.stop();
            return (self.snapshot(), None);
        }

        let entries: Vec<PasteQueueEntry> = items
            .into_iter()
            .map(|i| PasteQueueEntry {
                id: i.id,
                content: i.content,
                item_type: i.item_type,
                image_path: i.image_path,
                files: i.files,
                vault: i.vault,
            })
            .collect();

        let first = entries.first().cloned();
        let generation = {
            let mut g = self.inner.lock();
            g.generation = g.generation.wrapping_add(1);
            g.active = true;
            g.auto_advance = auto_advance;
            g.current_index = 0;
            g.entries = entries;
            g.last_activity = Instant::now();
            g.generation
        };

        if auto_advance {
            let (tx, rx) = mpsc::channel::<()>();
            install_ctrl_v_hook(tx);

            let inner_ref = self.inner.clone();
            std::thread::Builder::new()
                .name("clipmaster-paste-queue-coordinator".to_string())
                .spawn(move || {
                    while rx.recv().is_ok() {
                        // Allow target application (Chrome/WeChat/Excel) to finish reading CF_UNICODETEXT
                        std::thread::sleep(Duration::from_millis(120));
                        let still_valid = {
                            let g = inner_ref.lock();
                            g.active && g.auto_advance && g.generation == generation
                        };
                        if !still_valid {
                            break;
                        }
                        on_ctrl_v_detected();
                    }
                })
                .ok();
        } else {
            uninstall_ctrl_v_hook();
        }

        (self.snapshot(), first)
    }

    /// Advance to the next item. Returns `(new_state, next_entry, finished_just_now)`.
    pub fn advance(&self) -> (PasteQueueState, Option<PasteQueueEntry>, bool) {
        let (next_entry, finished) = {
            let mut g = self.inner.lock();
            if !g.active {
                return (self.snapshot(), None, false);
            }
            g.last_activity = Instant::now();
            if g.current_index + 1 < g.entries.len() {
                g.current_index += 1;
                (g.entries.get(g.current_index).cloned(), false)
            } else {
                g.active = false;
                g.auto_advance = false;
                g.current_index = 0;
                g.entries.clear();
                g.generation = g.generation.wrapping_add(1);
                (None, true)
            }
        };

        if finished {
            uninstall_ctrl_v_hook();
        }
        (self.snapshot(), next_entry, finished)
    }

    pub fn step_back(&self) -> (PasteQueueState, Option<PasteQueueEntry>) {
        let entry = {
            let mut g = self.inner.lock();
            if !g.active {
                return (self.snapshot(), None);
            }
            g.last_activity = Instant::now();
            if g.current_index > 0 {
                g.current_index -= 1;
            }
            g.entries.get(g.current_index).cloned()
        };
        (self.snapshot(), entry)
    }

    pub fn stop(&self) -> PasteQueueState {
        {
            let mut g = self.inner.lock();
            g.active = false;
            g.auto_advance = false;
            g.current_index = 0;
            g.entries.clear();
            g.generation = g.generation.wrapping_add(1);
        }
        uninstall_ctrl_v_hook();
        self.snapshot()
    }

    /// Safety guard: automatically uninstall the keyboard hook if idle for >15 minutes.
    pub fn check_idle_timeout(&self) -> bool {
        let expired = {
            let g = self.inner.lock();
            g.active && g.last_activity.elapsed() > Duration::from_secs(15 * 60)
        };
        if expired {
            self.stop();
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(id: &str, text: &str) -> ClipboardItem {
        ClipboardItem {
            id: id.to_string(),
            title: None,
            content: text.to_string(),
            html: None,
            rtf: None,
            has_html: false,
            has_rtf: false,
            item_type: "text".to_string(),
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
            files: None,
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
        }
    }

    #[test]
    fn advances_steps_back_and_finishes_cleanly() {
        let mgr = PasteQueueManager::new();
        let (st, first) = mgr.start(
            vec![mk("1", "Alice"), mk("2", "13800138000"), mk("3", "a@b.com")],
            false,
            Arc::new(|| {}),
        );
        assert!(st.active);
        assert_eq!(st.total, 3);
        assert_eq!(first.unwrap().content, "Alice");

        let (st2, second, done1) = mgr.advance();
        assert!(!done1);
        assert_eq!(st2.current_index, 1);
        assert_eq!(second.unwrap().content, "13800138000");

        let (st_back, back) = mgr.step_back();
        assert_eq!(st_back.current_index, 0);
        assert_eq!(back.unwrap().content, "Alice");

        let (_, _, done2) = mgr.advance();
        assert!(!done2);
        let (_, third, done3) = mgr.advance();
        assert!(!done3);
        assert_eq!(third.unwrap().content, "a@b.com");

        let (st_end, none_entry, done4) = mgr.advance();
        assert!(done4);
        assert!(none_entry.is_none());
        assert!(!st_end.active);
    }
}
