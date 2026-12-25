use super::*;

impl AppState {
    pub fn create_item(&self, draft: ClipboardItemDraft) -> Result<CreateItemResult, String> {
        if self.is_full_app_locked() {
            return Err("App is locked".to_string());
        }
        if draft.vault && !self.is_vault_accessible() {
            return Err("Vault is locked".to_string());
        }
        self.touch_activity();
        if draft.content.trim().is_empty() {
            let total = self.history.read().iter().filter(|i| !i.vault).count();
            return Ok(CreateItemResult {
                delta: HistoryDelta::upsert(Vec::new(), Vec::new(), total),
                item_id: None,
                created: false,
            });
        }
        if draft.content.len() > MAX_TEXT_BYTES {
            return Err("Clipboard item is too large".to_string());
        }
        let tags = normalize_tags(&draft.tags);
        let title = normalize_title(draft.title.as_deref());
        let trigger_keyword = normalize_trigger_keyword(draft.trigger_keyword.as_deref());
        let now = chrono::Utc::now().timestamp_millis();
        let mut list = self.history.read().clone();
        let existing_idx = list.iter().position(|i| {
            i.item_type != "image" && i.vault == draft.vault && i.content == draft.content
        });

        let (item_id, created) = if let Some(idx) = existing_idx {
            let mut item_arc = list.remove(idx);
            let item = Arc::make_mut(&mut item_arc);
            record_item_copy(item, now);
            let mut merged_tags = item.tags.clone();
            merged_tags.extend(tags);
            item.tags = normalize_tags(&merged_tags);
            if title.is_some() {
                item.title = title;
            }
            if trigger_keyword.is_some() {
                item.trigger_keyword = trigger_keyword;
            }
            item.pinned = item.pinned || draft.pinned;
            item.favorited = item.favorited || draft.favorited;
            let id = item.id.clone();
            list.insert(0, item_arc);
            (id, false)
        } else {
            let id = uuid::Uuid::new_v4().to_string();
            let item = ClipboardItem {
                id: id.clone(),
                title,
                item_type: classify_content(&draft.content).to_string(),
                content: draft.content,
                timestamp: now,
                pinned: draft.pinned,
                favorited: draft.favorited,
                copy_count: 1,
                first_timestamp: now,
                copy_timestamps: vec![now],
                source_application: Some("ClipMaster".to_string()),
                tags,
                trigger_keyword,
                vault: draft.vault,
                ..ClipboardItem::default()
            };
            list.insert(0, Arc::new(item));
            (id, true)
        };

        let (_, delta) = self.apply_retention_impl(list, Some(std::slice::from_ref(&item_id)), &[]);
        Ok(CreateItemResult {
            delta,
            item_id: Some(item_id),
            created,
        })
    }

    fn hydrate_item_rich_if_lazy(
        &self,
        item: &mut ClipboardItem,
        vc: Option<&VaultCipher>,
    ) -> Result<(), String> {
        if !item.rich_lazy {
            return Ok(());
        }
        let (html, rtf) = self.db.lock().load_item_rich_fields_strict(&item.id, vc)?;
        item.html = html;
        item.rtf = rtf;
        item.rich_lazy = false;
        Ok(())
    }

    pub fn update_item(&self, id: &str, patch: UpdateItemPatch) -> Result<HistoryDelta, String> {
        if self.is_full_app_locked() {
            return Err("App is locked".to_string());
        }
        self.touch_activity();
        let vault_ok = self.is_vault_accessible();
        let vc = self.current_vault_cipher();
        let has_vc = self.has_vault_crypto();
        let mut list = self.history.read().clone();
        let mut moved_to_vault = false;
        let mut reencrypt_img: Option<(String, bool)> = None;
        if let Some(pos) = list.iter().position(|i| i.id == id) {
            let item = Arc::make_mut(&mut list[pos]);
            if item.vault && !vault_ok {
                return Err("Vault is locked".to_string());
            }
            if let Some(raw_title) = patch.title {
                item.title = normalize_title(Some(&raw_title));
            }
            if let Some(raw_trigger) = patch.trigger_keyword {
                item.trigger_keyword = if item.item_type == "image" {
                    None
                } else {
                    normalize_trigger_keyword(Some(&raw_trigger))
                };
            }
            if let Some(v) = patch.vault {
                if v != item.vault {
                    if has_vc && vc.is_none() {
                        return Err("Vault is locked; unlock with PIN first".to_string());
                    }
                    self.hydrate_item_rich_if_lazy(item, vc.as_ref())?;
                    if let Some(ref p) = item.image_path {
                        reencrypt_img = Some((p.clone(), v));
                    }
                    if v {
                        moved_to_vault = true;
                    }
                    item.vault = v;
                }
            }
            if let Some(content) = patch.content {
                if item.item_type != "image" {
                    if content.trim().is_empty() {
                        return Err("Clipboard item cannot be empty".to_string());
                    }
                    if content.len() > MAX_TEXT_BYTES {
                        return Err("Clipboard item is too large".to_string());
                    }
                    item.item_type = classify_content(&content).to_string();
                    item.content = content;
                    item.html = None;
                    item.rtf = None;
                    item.has_html = false;
                    item.has_rtf = false;
                    item.rich_lazy = false;
                    item.cached_dedupe_hash = None;
                    item.timestamp = chrono::Utc::now().timestamp_millis();
                }
            }
            if let Some(tags) = patch.tags {
                item.tags = normalize_tags(&tags);
            }
            if let Some(ws) = patch.workspace {
                item.workspace = normalize_workspace(Some(&ws));
                item.workspace_manual = item.workspace.is_some();
            }
        }
        if let (Some((path, to_vault)), Some(ref vault_cipher)) = (reencrypt_img, vc) {
            self.images
                .reencrypt_image_between_vault(&path, to_vault, vault_cipher)?;
        }
        let before_len = list.len();
        let owned: Vec<ClipboardItem> = list.iter().map(|a| (**a).clone()).collect();
        let deduped = dedupe_history(owned);
        let (_, delta) = if deduped.len() == before_len {
            self.apply_retention_impl(list, Some(&[id.to_string()]), &[])
        } else {
            self.apply_retention_and_sync(deduped.into_iter().map(Arc::new).collect())
        };
        if moved_to_vault {
            let public_count = self.history.read().iter().filter(|i| !i.vault).count();
            return Ok(HistoryDelta::remove(vec![id.to_string()], public_count));
        }
        Ok(delta)
    }

    pub fn toggle_item_vault(&self, id: &str) -> Result<(bool, HistoryDelta), String> {
        if self.is_full_app_locked() {
            return Err("App is locked".to_string());
        }
        self.touch_activity();
        let vc = self.current_vault_cipher();
        let has_vc = self.has_vault_crypto();
        let mut list = self.history.read().clone();
        let Some(pos) = list.iter().position(|i| i.id == id) else {
            return Err("Item not found".to_string());
        };
        if list[pos].vault && !self.is_vault_accessible() {
            return Err("Vault is locked".to_string());
        }
        if has_vc && vc.is_none() {
            return Err("Vault is locked; unlock with PIN first".to_string());
        }
        let item = Arc::make_mut(&mut list[pos]);
        let new_vault = !item.vault;
        self.hydrate_item_rich_if_lazy(item, vc.as_ref())?;
        if let (Some(ref p), Some(ref vault_cipher)) = (&item.image_path, &vc) {
            let cur_id = item.id.clone();
            let shared =
                self.history.read().iter().any(|other| {
                    other.id != cur_id && other.image_path.as_deref() == Some(p.as_str())
                });
            let next_path = self.images.reencrypt_image_between_vault_isolated(
                p,
                new_vault,
                vault_cipher,
                shared,
            )?;
            item.image_path = Some(next_path);
        }
        item.vault = new_vault;
        let (_, delta) = self.apply_retention_impl(list, Some(&[id.to_string()]), &[]);
        if new_vault {
            let public_count = self.history.read().iter().filter(|i| !i.vault).count();
            return Ok((
                true,
                HistoryDelta::remove(vec![id.to_string()], public_count),
            ));
        }
        Ok((false, delta))
    }

    pub fn toggle_pin(&self, id: &str) -> HistoryDelta {
        if self.is_full_app_locked() {
            return HistoryDelta::upsert(Vec::new(), Vec::new(), 0);
        }
        self.touch_activity();
        let mut list = self.history.read().clone();
        let mut changed_item = None;
        if let Some(pos) = list.iter().position(|i| i.id == id) {
            if list[pos].vault && !self.is_vault_accessible() {
                let public_count = list.iter().filter(|i| !i.vault).count();
                return HistoryDelta::upsert(Vec::new(), Vec::new(), public_count);
            }
            let item = Arc::make_mut(&mut list[pos]);
            item.pinned = !item.pinned;
            changed_item = Some(item.clone());
        }
        if let Some(ref updated) = changed_item {
            if !updated.vault {
                self.record_flag_updates_for_items(std::slice::from_ref(updated));
            }
        }
        let (_, delta) = self.apply_retention_impl(list, Some(&[id.to_string()]), &[]);
        delta
    }

    pub fn toggle_favorite(&self, id: &str) -> HistoryDelta {
        if self.is_full_app_locked() {
            return HistoryDelta::upsert(Vec::new(), Vec::new(), 0);
        }
        self.touch_activity();
        let mut list = self.history.read().clone();
        let mut changed_item = None;
        if let Some(pos) = list.iter().position(|i| i.id == id) {
            if list[pos].vault && !self.is_vault_accessible() {
                let public_count = list.iter().filter(|i| !i.vault).count();
                return HistoryDelta::upsert(Vec::new(), Vec::new(), public_count);
            }
            let item = Arc::make_mut(&mut list[pos]);
            item.favorited = !item.favorited;
            changed_item = Some(item.clone());
        }
        if let Some(ref updated) = changed_item {
            if !updated.vault {
                self.record_flag_updates_for_items(std::slice::from_ref(updated));
            }
        }
        let (_, delta) = self.apply_retention_impl(list, Some(&[id.to_string()]), &[]);
        delta
    }

    pub fn batch_update_items(&self, ids: &[String], patch: BatchUpdateItemPatch) -> HistoryDelta {
        if self.is_full_app_locked() {
            return HistoryDelta::upsert(Vec::new(), Vec::new(), 0);
        }
        self.touch_activity();
        let vault_ok = self.is_vault_accessible();
        let vc = self.current_vault_cipher();
        let has_vc = self.has_vault_crypto();
        let id_set: HashSet<&str> = ids.iter().take(500).map(String::as_str).collect();
        let extra_tags = patch
            .add_tags
            .as_deref()
            .map(normalize_tags)
            .unwrap_or_default();
        let mut list = self.history.read().clone();
        let mut flag_changed = Vec::new();
        let mut changed_ids = Vec::new();
        let mut moved_to_vault_ids = Vec::new();
        for item_arc in &mut list {
            if !id_set.contains(item_arc.id.as_str()) {
                continue;
            }
            if item_arc.vault && !vault_ok {
                continue;
            }
            let item = Arc::make_mut(item_arc);
            changed_ids.push(item.id.clone());
            if let Some(p) = patch.pinned {
                item.pinned = p;
            }
            if let Some(f) = patch.favorited {
                item.favorited = f;
            }
            if let Some(v) = patch.vault {
                if v != item.vault && (!has_vc || vc.is_some()) {
                    let mut ok = true;
                    if let Err(e) = self.hydrate_item_rich_if_lazy(item, vc.as_ref()) {
                        log::warn!(
                            "batch_update_items: failed to hydrate rich fields for {}: {e}",
                            item.id
                        );
                        ok = false;
                    }
                    if ok {
                        if let (Some(ref p), Some(ref vault_cipher)) = (&item.image_path, &vc) {
                            let cur_id = item.id.clone();
                            let shared = self.history.read().iter().any(|other| {
                                other.id != cur_id
                                    && other.image_path.as_deref() == Some(p.as_str())
                            });
                            match self.images.reencrypt_image_between_vault_isolated(
                                p,
                                v,
                                vault_cipher,
                                shared,
                            ) {
                                Ok(next_path) => item.image_path = Some(next_path),
                                Err(e) => {
                                    log::warn!(
                                        "batch_update_items: failed to re-encrypt image for {}: {e}",
                                        item.id
                                    );
                                    ok = false;
                                }
                            }
                        }
                    }
                    if ok {
                        if v {
                            moved_to_vault_ids.push(item.id.clone());
                        }
                        item.vault = v;
                    }
                }
            }
            if (patch.pinned.is_some() || patch.favorited.is_some()) && !item.vault {
                flag_changed.push(item.clone());
            }
            if !extra_tags.is_empty() {
                let mut merged = item.tags.clone();
                merged.extend(extra_tags.clone());
                item.tags = normalize_tags(&merged);
            }
        }
        if !flag_changed.is_empty() {
            self.record_flag_updates_for_items(&flag_changed);
        }
        let (_, mut delta) = self.apply_retention_impl(list, Some(&changed_ids), &[]);
        for vid in moved_to_vault_ids {
            if !delta.deleted_ids.contains(&vid) {
                delta.deleted_ids.push(vid);
            }
        }
        delta
    }

    pub fn delete_items(&self, ids: &[String], delay_image_ms: u64) -> DeleteItemsResult {
        if self.is_full_app_locked() {
            return DeleteItemsResult {
                delta: HistoryDelta::upsert(Vec::new(), Vec::new(), 0),
                deleted: Vec::new(),
            };
        }
        self.touch_activity();
        let vault_ok = self.is_vault_accessible();
        let id_set: HashSet<&str> = ids.iter().take(500).map(String::as_str).collect();
        let current = self.history.read().clone();
        let mut remaining = Vec::with_capacity(current.len());
        let mut deleted = Vec::new();
        let mut deleted_ids = Vec::new();
        for item in current {
            if id_set.contains(item.id.as_str()) && (!item.vault || vault_ok) {
                self.images
                    .schedule_delete(item.image_path.as_deref(), delay_image_ms);
                deleted_ids.push(item.id.clone());
                deleted.push((*item).clone());
            } else {
                remaining.push(item);
            }
        }
        let (_, delta) = self.apply_retention_impl(remaining, Some(&[]), &deleted_ids);
        let public_deleted: Vec<ClipboardItem> =
            deleted.iter().filter(|i| !i.vault).cloned().collect();
        self.record_tombstones_for_items(&public_deleted);
        DeleteItemsResult { delta, deleted }
    }

    pub fn restore_items(&self, mut items: Vec<ClipboardItem>) -> HistoryDelta {
        if self.is_full_app_locked() {
            return HistoryDelta::upsert(Vec::new(), Vec::new(), 0);
        }
        self.touch_activity();
        if !self.is_vault_accessible() {
            items.retain(|i| !i.vault);
        }
        if items.is_empty() {
            let public_count = self.history.read().iter().filter(|i| !i.vault).count();
            return HistoryDelta::upsert(Vec::new(), Vec::new(), public_count);
        }
        for item in &items {
            self.images.cancel_delete(item.image_path.as_deref());
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        let tombstones = self.load_sync_tombstones();
        bump_items_past_tombstones(&mut items, &tombstones, now_ms, true);
        self.clear_tombstones_for_items(&items);
        let mut merged = items;
        merged.extend(self.get_history());
        let deduped: Vec<Arc<ClipboardItem>> =
            dedupe_history(merged).into_iter().map(Arc::new).collect();
        let (_, delta) = self.apply_retention_and_sync(deduped);
        delta
    }

    pub fn clear_history(&self, include_protected: bool) -> HistoryDelta {
        if self.is_full_app_locked() {
            return HistoryDelta::upsert(Vec::new(), Vec::new(), 0);
        }
        let current = self.history.read().clone();
        let mut remaining = Vec::new();
        let mut cleared = Vec::new();
        for item in current {
            if item.vault {
                remaining.push(item);
                continue;
            }
            if include_protected || (!item.pinned && !item.favorited) {
                self.images.schedule_delete(item.image_path.as_deref(), 0);
                cleared.push((*item).clone());
            } else {
                remaining.push(item);
            }
        }
        self.record_tombstones_for_items(&cleared);
        let (_, delta) = self.apply_retention_and_sync(remaining);
        delta
    }

    pub fn update_settings(&self, patch: serde_json::Value) -> Result<(Settings, bool), String> {
        if self.is_full_app_locked() {
            return Err("App is locked".to_string());
        }
        self.touch_activity();
        let old = self.settings.read().clone();
        let mut merged_val = serde_json::to_value(&old).map_err(|e| e.to_string())?;
        if let (Some(dst), Some(src)) = (merged_val.as_object_mut(), patch.as_object()) {
            for (k, v) in src {
                dst.insert(k.clone(), v.clone());
            }
        }
        let mut next = serde_json::from_value::<Settings>(merged_val)
            .map_err(|e| format!("Invalid settings payload: {e}"))?
            .sanitize();
        // Force-preserve app-lock and vault-crypto fields so `update_settings` can never bypass `configure_app_lock`.
        next.app_lock_enabled = old.app_lock_enabled;
        next.app_lock_use_windows_hello = old.app_lock_use_windows_hello;
        next.app_lock_idle_minutes = old.app_lock_idle_minutes;
        next.app_lock_on_session_lock = old.app_lock_on_session_lock;
        next.app_lock_vault_only = old.app_lock_vault_only;
        next.vault_allow_windows_hello = old.vault_allow_windows_hello;

        let retention_changed = old.max_history != next.max_history
            || old.auto_delete_days != next.auto_delete_days
            || old.verification_code_ttl_minutes != next.verification_code_ttl_minutes;

        self.db.lock().save_settings(&next)?;
        *self.ignored_regexes.write() = compile_ignored_regexes(&next.ignored_patterns);
        *self.settings.write() = next.clone();

        if retention_changed {
            let cur = self.history.read().clone();
            self.apply_retention_and_sync(cur);
        }

        Ok((next, retention_changed))
    }

    pub fn cleanup_image_cache(&self) -> ImageCacheCleanupResult {
        let active: HashSet<String> = self
            .history
            .read()
            .iter()
            .filter_map(|i| i.image_path.clone())
            .collect();
        self.images.cleanup_unused(&active)
    }

    pub fn flush_expired_image_deletes(&self) {
        if !self.images.has_pending_deletes() {
            return;
        }
        let active: HashSet<String> = self
            .history
            .read()
            .iter()
            .filter_map(|i| i.image_path.clone())
            .collect();
        self.images.flush_expired_deletes(&active);
    }

    pub fn apply_redacted_image(
        &self,
        item_id: &str,
        regions: &[ImageMaskRegion],
        save_as_new: bool,
    ) -> Result<(Option<String>, HistoryDelta), String> {
        if self.is_full_app_locked() {
            return Err("App is locked".to_string());
        }
        self.touch_activity();
        let (image_path, orig_title, is_en, source_is_vault) = {
            let guard = self.history.read();
            let item = guard
                .iter()
                .find(|i| i.id == item_id && i.item_type == "image")
                .ok_or_else(|| "Image record not found".to_string())?;
            if item.vault && !self.is_vault_accessible() {
                return Err("Vault is locked".to_string());
            }
            let path = item
                .image_path
                .clone()
                .ok_or_else(|| "Image file path missing".to_string())?;
            let en = is_english_language(&self.settings.read().language);
            (path, item.title.clone(), en, item.vault)
        };

        let vc = if source_is_vault {
            self.current_vault_cipher()
        } else {
            None
        };
        let raw_png = self
            .images
            .read_image_bytes_for_vault(&image_path, vc.as_ref())
            .ok_or_else(|| "Failed to read cached image".to_string())?;
        let masked_png = apply_image_masks(&raw_png, regions)?;

        let seq = write_clipboard_image(&masked_png)?;
        self.last_self_seq.store(seq, Ordering::SeqCst);

        let mut new_item_id = None;
        if save_as_new {
            let saved = if source_is_vault {
                if let Some(ref vault_cipher) = vc {
                    self.images
                        .write_vault_image_bytes(&masked_png, vault_cipher)?
                } else {
                    self.images.import_raw_image_bytes(&masked_png)?
                }
            } else {
                self.images.import_raw_image_bytes(&masked_png)?
            };
            *self.last_image_hash.lock() = saved.hash.clone();
            let now = chrono::Utc::now().timestamp_millis();
            let id = uuid::Uuid::new_v4().to_string();
            let suffix = if is_en {
                " (Redacted)"
            } else {
                "（已打码）"
            };
            let title = Some(match orig_title {
                Some(t) => normalize_title(Some(&format!("{t}{suffix}")))
                    .unwrap_or_else(|| suffix.trim().to_string()),
                None => {
                    if is_en {
                        "Redacted Screenshot".to_string()
                    } else {
                        "已打码截图".to_string()
                    }
                }
            });
            let mut list = self.history.read().clone();
            list.insert(
                0,
                Arc::new(ClipboardItem {
                    id: id.clone(),
                    title,
                    content: format!("[图片] {}", saved.hash),
                    item_type: "image".to_string(),
                    timestamp: now,
                    copy_count: 1,
                    first_timestamp: now,
                    copy_timestamps: vec![now],
                    source_application: Some("ClipMaster".to_string()),
                    image_path: Some(saved.path),
                    vault: source_is_vault,
                    ..ClipboardItem::default()
                }),
            );
            let (_, delta) = self.apply_retention_impl(list, Some(std::slice::from_ref(&id)), &[]);
            new_item_id = Some(id);
            return Ok((new_item_id, delta));
        } else {
            let mut hasher = Sha256::new();
            hasher.update(&masked_png);
            let hash = format!("{:x}", hasher.finalize())[..24].to_string();
            *self.last_image_hash.lock() = hash;
        }

        let total = self.history.read().iter().filter(|i| !i.vault).count();
        Ok((
            new_item_id,
            HistoryDelta::upsert(Vec::new(), Vec::new(), total),
        ))
    }

    pub fn import_captured_image(
        &self,
        png_bytes: &[u8],
    ) -> Result<(String, HistoryDelta), String> {
        if self.is_full_app_locked() {
            return Err("App is locked".to_string());
        }
        let saved = self.images.import_raw_image_bytes(png_bytes)?;
        *self.last_image_hash.lock() = saved.hash.clone();
        let is_en = is_english_language(&self.settings.read().language);
        let now = chrono::Utc::now().timestamp_millis();
        let id = uuid::Uuid::new_v4().to_string();
        let title = Some(if is_en {
            "Captured Region".to_string()
        } else {
            "区域截图".to_string()
        });
        let mut list = self.history.read().clone();
        list.insert(
            0,
            Arc::new(ClipboardItem {
                id: id.clone(),
                title,
                content: format!("[图片] {}", saved.hash),
                item_type: "image".to_string(),
                timestamp: now,
                copy_count: 1,
                first_timestamp: now,
                copy_timestamps: vec![now],
                source_application: Some("ClipMaster".to_string()),
                image_path: Some(saved.path),
                ..ClipboardItem::default()
            }),
        );
        let (_, delta) = self.apply_retention_impl(list, Some(std::slice::from_ref(&id)), &[]);
        Ok((id, delta))
    }
}
