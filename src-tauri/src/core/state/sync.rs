use super::*;

impl AppState {
    fn sync_key_path(&self) -> PathBuf {
        self.data_dir.join("sync.key")
    }

    fn has_sync_passphrase(&self) -> bool {
        self.sync_key_path().exists()
    }

    fn save_sync_passphrase(&self, passphrase: &str) -> Result<(), String> {
        let protected = dpapi_protect(passphrase.as_bytes())?;
        let key_path = self.sync_key_path();
        if let Some(parent) = key_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create sync key dir: {e}"))?;
        }
        let tmp = key_path.with_extension("key.tmp");
        std::fs::write(&tmp, &protected)
            .map_err(|e| format!("Failed to write sync.key.tmp: {e}"))?;
        std::fs::rename(&tmp, &key_path).map_err(|e| format!("Failed to commit sync.key: {e}"))?;
        Ok(())
    }

    fn load_sync_passphrase(&self) -> Result<Option<Zeroizing<String>>, String> {
        let key_path = self.sync_key_path();
        if !key_path.exists() {
            return Ok(None);
        }
        let raw = std::fs::read(&key_path).map_err(|e| format!("Failed to read sync.key: {e}"))?;
        let plain = dpapi_unprotect(&raw)?;
        let text = String::from_utf8(plain.to_vec())
            .map_err(|e| format!("Invalid UTF-8 in sync.key: {e}"))?;
        Ok(Some(Zeroizing::new(text)))
    }

    fn delete_sync_passphrase(&self) {
        let _ = std::fs::remove_file(self.sync_key_path());
    }

    fn load_sync_flag_updates(&self) -> HashMap<String, SyncFlagState> {
        self.db
            .lock()
            .get_meta("sync_flag_updates")
            .and_then(|s| serde_json::from_str::<HashMap<String, SyncFlagState>>(&s).ok())
            .unwrap_or_default()
    }

    fn save_sync_flag_updates(&self, map: &HashMap<String, SyncFlagState>) {
        if let Ok(json) = serde_json::to_string(map) {
            let _ = self.db.lock().set_meta("sync_flag_updates", &json);
        }
    }

    pub(super) fn record_flag_updates_for_items(&self, items: &[ClipboardItem]) {
        if items.is_empty() {
            return;
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        let mut map = self.load_sync_flag_updates();
        for item in items {
            map.insert(
                compute_dedupe_hash(item),
                SyncFlagState {
                    pinned: item.pinned,
                    favorited: item.favorited,
                    updated_at: now_ms,
                },
            );
        }
        prune_flag_updates(&mut map, now_ms);
        self.save_sync_flag_updates(&map);
    }

    pub(super) fn load_sync_tombstones(&self) -> HashMap<String, i64> {
        self.db
            .lock()
            .get_meta("sync_tombstones")
            .and_then(|s| serde_json::from_str::<HashMap<String, i64>>(&s).ok())
            .unwrap_or_default()
    }

    fn save_sync_tombstones(&self, map: &HashMap<String, i64>) {
        if let Ok(json) = serde_json::to_string(map) {
            let _ = self.db.lock().set_meta("sync_tombstones", &json);
        }
    }

    pub(super) fn record_tombstones_for_items(&self, items: &[ClipboardItem]) {
        if items.is_empty() {
            return;
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        let mut map = self.load_sync_tombstones();
        let mut restored = self.restored_during_sync.lock();
        for item in items {
            let h = compute_dedupe_hash(item);
            restored.remove(&h);
            map.insert(h, now_ms);
        }
        drop(restored);
        prune_tombstones(&mut map, now_ms);
        self.save_sync_tombstones(&map);
    }

    pub(super) fn clear_tombstones_for_items(&self, items: &[ClipboardItem]) {
        if items.is_empty() {
            return;
        }
        let mut map = self.load_sync_tombstones();
        let mut restored = self.restored_during_sync.lock();
        let mut changed = false;
        for item in items {
            let h = compute_dedupe_hash(item);
            restored.insert(h.clone());
            if map.remove(&h).is_some() {
                changed = true;
            }
        }
        drop(restored);
        if changed {
            self.save_sync_tombstones(&map);
        }
    }

    pub fn get_sync_status(&self) -> FolderSyncStatus {
        let cfg = self.get_settings().folder_sync;
        let has_passphrase = self.has_sync_passphrase();
        let rt = self.sync_runtime.lock();
        FolderSyncStatus {
            enabled: cfg.enabled,
            sync_dir: cfg.sync_dir,
            device_id: cfg.device_id,
            scope: cfg.scope,
            interval_minutes: cfg.interval_minutes,
            has_passphrase,
            last_sync_at: rt.last_sync_at,
            last_error: rt.last_error.clone(),
            remote_devices: rt.remote_devices,
            synced_items: rt.synced_items,
            sync_config: cfg.sync_config,
        }
    }

    pub fn build_local_config_bundle(&self) -> crate::models::SyncedConfigBundle {
        let s = self.get_settings();
        let updated_at = self
            .db
            .lock()
            .get_meta("config_sync_updated_at")
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        crate::models::SyncedConfigBundle {
            updated_at,
            custom_redactor_rules: s.redactor_rules.custom_rules,
            copy_rules: s.copy_rules,
            custom_transform_chains: s.custom_transform_chains,
            app_paste_rules: s.context_paste.app_paste_rules,
            custom_context_rules: s.context_paste.custom_rules,
        }
    }

    pub fn bump_config_sync_if_changed(&self, old: &Settings, next: &Settings) {
        if old.redactor_rules.custom_rules != next.redactor_rules.custom_rules
            || old.copy_rules != next.copy_rules
            || old.custom_transform_chains != next.custom_transform_chains
            || old.context_paste.app_paste_rules != next.context_paste.app_paste_rules
            || old.context_paste.custom_rules != next.context_paste.custom_rules
        {
            let now_ms = chrono::Utc::now().timestamp_millis();
            let _ = self
                .db
                .lock()
                .set_meta("config_sync_updated_at", &now_ms.to_string());
        }
    }

    fn apply_remote_config_bundle(&self, bundle: &crate::models::SyncedConfigBundle) {
        let mut settings_guard = self.settings.write();
        let mut next = settings_guard.clone();
        next.redactor_rules.custom_rules = bundle.custom_redactor_rules.clone();
        next.copy_rules = bundle.copy_rules.clone();
        next.custom_transform_chains = bundle.custom_transform_chains.clone();
        next.context_paste.app_paste_rules = bundle.app_paste_rules.clone();
        next.context_paste.custom_rules = bundle.custom_context_rules.clone();
        let sanitized = next.sanitize();
        let guard = self.db.lock();
        let _ = guard.save_settings(&sanitized);
        let _ = guard.set_meta("config_sync_updated_at", &bundle.updated_at.to_string());
        drop(guard);
        *settings_guard = sanitized;
    }

    pub fn list_sync_devices(&self) -> Vec<SyncDeviceInfo> {
        let cfg = self.get_settings().folder_sync;
        if cfg.sync_dir.trim().is_empty() {
            return Vec::new();
        }
        list_sync_devices(Path::new(&cfg.sync_dir), &cfg.device_id)
    }

    pub fn delete_sync_device_snapshot(
        &self,
        device_id: &str,
    ) -> Result<Vec<SyncDeviceInfo>, String> {
        if self.is_full_app_locked() {
            return Err("App is locked".to_string());
        }
        let cfg = self.get_settings().folder_sync;
        if cfg.sync_dir.trim().is_empty() {
            return Err("Sync directory is not configured".to_string());
        }
        delete_sync_device_snapshot(Path::new(&cfg.sync_dir), &cfg.device_id, device_id)?;
        Ok(list_sync_devices(Path::new(&cfg.sync_dir), &cfg.device_id))
    }

    pub fn attach_folder_watcher(&self) {
        let cfg = self.get_settings().folder_sync;
        if !cfg.enabled || cfg.sync_dir.trim().is_empty() {
            *self.folder_watcher.lock() = None;
            return;
        }
        let wake = self.sync_wake.clone();
        let handle = FolderWatcherHandle::start(
            PathBuf::from(&cfg.sync_dir),
            Arc::new(move || {
                let (lock, cvar) = &*wake;
                if let Ok(mut ready) = lock.lock() {
                    *ready = true;
                    cvar.notify_all();
                }
            }),
        )
        .ok();
        *self.folder_watcher.lock() = handle;
    }

    pub fn detach_folder_watcher(&self) {
        *self.folder_watcher.lock() = None;
    }

    /// Validate the sync directory and passphrase by completing an initial sync
    /// cycle BEFORE persisting `sync.key` or `settings.folder_sync.enabled = true`.
    #[allow(clippy::too_many_arguments)]
    pub fn configure_and_sync_folder(
        &self,
        sync_dir: String,
        passphrase: Option<String>,
        scope: String,
        interval_minutes: u32,
        sync_favorite_images: bool,
        max_sync_image_kb: u32,
        sync_config: bool,
    ) -> Result<(FolderSyncStatus, bool, bool), String> {
        if self.is_full_app_locked() {
            return Err("App is locked".to_string());
        }
        let trimmed = sync_dir.trim();
        if trimmed.is_empty() {
            return Err("Sync directory is required".to_string());
        }
        std::fs::create_dir_all(trimmed)
            .map_err(|e| format!("Failed to access sync directory: {e}"))?;

        let new_passphrase = match passphrase.filter(|s| !s.trim().is_empty()) {
            Some(p) => {
                if p.chars().count() < MIN_PASSPHRASE_CHARS {
                    return Err(format!(
                        "Sync passphrase must be at least {MIN_PASSPHRASE_CHARS} characters"
                    ));
                }
                Some(Zeroizing::new(p))
            }
            None => None,
        };
        let active_pass = match new_passphrase.as_ref() {
            Some(p) => p.clone(),
            None => self
                .load_sync_passphrase()?
                .ok_or_else(|| "Sync passphrase is required".to_string())?,
        };

        let mut candidate = self.settings.read().clone();
        candidate.folder_sync.enabled = true;
        candidate.folder_sync.sync_dir = trimmed.to_string();
        if candidate.folder_sync.device_id.is_empty() {
            candidate.folder_sync.device_id =
                uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        }
        candidate.folder_sync.scope = if scope == "all-text" {
            "all-text".to_string()
        } else {
            "favorites-and-templates".to_string()
        };
        candidate.folder_sync.interval_minutes = interval_minutes.clamp(1, 1440);
        candidate.folder_sync.sync_favorite_images = sync_favorite_images;
        candidate.folder_sync.max_sync_image_kb = max_sync_image_kb.clamp(64, 4096);
        candidate.folder_sync.sync_config = sync_config;
        let candidate = candidate.sanitize();

        if self
            .sync_in_progress
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err("Another sync cycle is currently running; please retry".to_string());
        }
        let _guard = SyncInProgressGuard(&self.sync_in_progress);
        self.restored_during_sync.lock().clear();

        let local_history = self.get_public_history_hydrated();
        let local_tombstones = self.load_sync_tombstones();
        let local_flags = self.load_sync_flag_updates();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let sync_path = Path::new(&candidate.folder_sync.sync_dir);
        let local_cfg = if candidate.folder_sync.sync_config {
            Some(self.build_local_config_bundle())
        } else {
            None
        };
        let cycle_cfg = SyncCycleConfig {
            sync_dir: sync_path,
            device_id: &candidate.folder_sync.device_id,
            scope: &candidate.folder_sync.scope,
            passphrase: &active_pass,
            iterations: DEFAULT_PBKDF2_ITERATIONS,
            now_ms,
            last_written_fingerprint: None,
            sync_favorite_images: candidate.folder_sync.sync_favorite_images,
            max_sync_image_kb: candidate.folder_sync.max_sync_image_kb,
            images: Some(&self.images),
            sync_config: candidate.folder_sync.sync_config,
            local_config_bundle: local_cfg.as_ref(),
        };
        let outcome =
            run_folder_sync_cycle(&cycle_cfg, &local_history, &local_tombstones, &local_flags)?;

        // Initial sync succeeded — now commit sync.key and settings atomically.
        if let Some(p) = new_passphrase.as_ref() {
            self.save_sync_passphrase(p)?;
        }
        self.db.lock().save_settings(&candidate)?;
        *self.settings.write() = candidate.clone();
        if outcome.config_updated_from_remote {
            if let Some(ref remote_cfg) = outcome.merged_config_bundle {
                self.apply_remote_config_bundle(remote_cfg);
            }
        }

        let restored_set = std::mem::take(&mut *self.restored_during_sync.lock());
        let (final_tombstones, had_concurrent_restore) = merge_post_sync_tombstones(
            self.load_sync_tombstones(),
            outcome.merged_tombstones,
            &restored_set,
            now_ms,
        );
        self.save_sync_tombstones(&final_tombstones);

        let mut final_flags = self.load_sync_flag_updates();
        for (hash, f) in outcome.merged_flag_updates {
            let replace = match final_flags.get(&hash) {
                Some(cur) => f.updated_at > cur.updated_at,
                None => true,
            };
            if replace {
                final_flags.insert(hash, f);
            }
        }
        prune_flag_updates(&mut final_flags, now_ms);
        self.save_sync_flag_updates(&final_flags);

        if outcome.changed {
            let mut combined = outcome.merged_history;
            combined.extend(self.get_history());
            let mut final_list: Vec<ClipboardItem> = dedupe_history(combined)
                .into_iter()
                .filter(|item| {
                    if item.vault {
                        return true;
                    }
                    let h = compute_dedupe_hash(item);
                    match final_tombstones.get(&h) {
                        Some(&deleted_at) => item.timestamp > deleted_at,
                        None => true,
                    }
                })
                .map(|mut item| {
                    if !item.vault {
                        let h = compute_dedupe_hash(&item);
                        if let Some(flag) = final_flags.get(&h) {
                            item.pinned = flag.pinned;
                            item.favorited = flag.favorited;
                        }
                    }
                    item
                })
                .collect();
            final_list.sort_by(|a, b| {
                b.pinned
                    .cmp(&a.pinned)
                    .then_with(|| b.favorited.cmp(&a.favorited))
                    .then_with(|| b.timestamp.cmp(&a.timestamp))
            });
            self.apply_retention_and_sync(final_list.into_iter().map(Arc::new).collect());
        }

        let (synced_items, final_fp) = if had_concurrent_restore {
            let latest_history = self.get_public_history_hydrated();
            let count = write_local_device_snapshot(
                &cycle_cfg,
                &latest_history,
                &final_tombstones,
                &final_flags,
            )?;
            let filtered = crate::storage::folder_sync::filter_outbound_items_for_sync(
                &cycle_cfg,
                &latest_history,
            );
            let fp = crate::storage::folder_sync::compute_snapshot_fingerprint(
                &filtered,
                &final_tombstones,
                &final_flags,
            );
            (count, fp)
        } else {
            (outcome.synced_items, outcome.outbound_fingerprint)
        };

        let remote_sig = remote_sync_state_fingerprint(sync_path, &candidate.folder_sync.device_id);
        {
            let mut rt = self.sync_runtime.lock();
            rt.last_sync_at = Some(now_ms);
            rt.last_error = None;
            rt.remote_devices = outcome.remote_devices;
            rt.synced_items = synced_items;
            rt.last_remote_state_sig = Some(remote_sig);
            rt.last_check_at = Some(std::time::Instant::now());
            rt.last_written_fingerprint = Some(final_fp);
        }
        self.attach_folder_watcher();
        Ok((
            self.get_sync_status(),
            outcome.changed,
            outcome.config_updated_from_remote,
        ))
    }

    pub fn disable_folder_sync(&self, clear_passphrase: bool) -> Result<FolderSyncStatus, String> {
        if self.is_full_app_locked() {
            return Err("App is locked".to_string());
        }
        let mut next = self.settings.read().clone();
        next.folder_sync.enabled = false;
        self.db.lock().save_settings(&next)?;
        *self.settings.write() = next;
        self.detach_folder_watcher();
        if clear_passphrase {
            self.delete_sync_passphrase();
        }
        {
            let mut rt = self.sync_runtime.lock();
            rt.last_error = None;
            rt.last_remote_state_sig = None;
            rt.last_written_fingerprint = None;
        }
        Ok(self.get_sync_status())
    }

    pub fn run_folder_sync(&self) -> Result<(FolderSyncStatus, bool, bool), String> {
        if self
            .sync_in_progress
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Ok((self.get_sync_status(), false, false));
        }
        let _guard = SyncInProgressGuard(&self.sync_in_progress);
        self.restored_during_sync.lock().clear();

        let cfg = self.get_settings().folder_sync;
        if !cfg.enabled || cfg.sync_dir.is_empty() || cfg.device_id.is_empty() {
            return Err("Folder sync is not enabled".to_string());
        }
        let pass = self
            .load_sync_passphrase()?
            .ok_or_else(|| "Sync passphrase not configured".to_string())?;
        let prev_fp = self.sync_runtime.lock().last_written_fingerprint.clone();

        // Snapshot state before doing filesystem I/O or PBKDF2 so no locks are held across I/O.
        let local_history = self.get_public_history_hydrated();
        let local_tombstones = self.load_sync_tombstones();
        let local_flags = self.load_sync_flag_updates();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let sync_path = Path::new(&cfg.sync_dir);
        let local_cfg = if cfg.sync_config {
            Some(self.build_local_config_bundle())
        } else {
            None
        };

        let cycle_cfg = SyncCycleConfig {
            sync_dir: sync_path,
            device_id: &cfg.device_id,
            scope: &cfg.scope,
            passphrase: &pass,
            iterations: DEFAULT_PBKDF2_ITERATIONS,
            now_ms,
            last_written_fingerprint: prev_fp.as_deref(),
            sync_favorite_images: cfg.sync_favorite_images,
            max_sync_image_kb: cfg.max_sync_image_kb,
            images: Some(&self.images),
            sync_config: cfg.sync_config,
            local_config_bundle: local_cfg.as_ref(),
        };
        let outcome = match run_folder_sync_cycle(
            &cycle_cfg,
            &local_history,
            &local_tombstones,
            &local_flags,
        ) {
            Ok(out) => out,
            Err(e) => {
                let mut rt = self.sync_runtime.lock();
                rt.last_error = Some(e.clone());
                rt.last_check_at = Some(std::time::Instant::now());
                return Err(e);
            }
        };

        // Re-merge tombstones while honoring any Undo (`restore_items`) performed in flight.
        let restored_set = std::mem::take(&mut *self.restored_during_sync.lock());
        let (final_tombstones, had_concurrent_restore) = merge_post_sync_tombstones(
            self.load_sync_tombstones(),
            outcome.merged_tombstones,
            &restored_set,
            now_ms,
        );
        self.save_sync_tombstones(&final_tombstones);

        let mut final_flags = self.load_sync_flag_updates();
        for (hash, f) in outcome.merged_flag_updates {
            let replace = match final_flags.get(&hash) {
                Some(cur) => f.updated_at > cur.updated_at,
                None => true,
            };
            if replace {
                final_flags.insert(hash, f);
            }
        }
        prune_flag_updates(&mut final_flags, now_ms);
        self.save_sync_flag_updates(&final_flags);

        if outcome.changed {
            let mut combined = outcome.merged_history;
            combined.extend(self.get_history());
            let mut final_list: Vec<ClipboardItem> = dedupe_history(combined)
                .into_iter()
                .filter(|item| {
                    if item.vault {
                        return true;
                    }
                    let h = compute_dedupe_hash(item);
                    match final_tombstones.get(&h) {
                        Some(&deleted_at) => item.timestamp > deleted_at,
                        None => true,
                    }
                })
                .map(|mut item| {
                    if !item.vault {
                        let h = compute_dedupe_hash(&item);
                        if let Some(flag) = final_flags.get(&h) {
                            item.pinned = flag.pinned;
                            item.favorited = flag.favorited;
                        }
                    }
                    item
                })
                .collect();
            final_list.sort_by(|a, b| {
                b.pinned
                    .cmp(&a.pinned)
                    .then_with(|| b.favorited.cmp(&a.favorited))
                    .then_with(|| b.timestamp.cmp(&a.timestamp))
            });
            self.apply_retention_and_sync(final_list.into_iter().map(Arc::new).collect());
        }

        // Immediately rewrite own snapshot when a concurrent Undo happened so peers
        // never ingest the stale tombstone written before Undo finished.
        let (synced_items, final_fp) = if had_concurrent_restore {
            let latest_history = self.get_public_history_hydrated();
            let count = write_local_device_snapshot(
                &cycle_cfg,
                &latest_history,
                &final_tombstones,
                &final_flags,
            )?;
            let filtered = crate::storage::folder_sync::filter_outbound_items_for_sync(
                &cycle_cfg,
                &latest_history,
            );
            let fp = crate::storage::folder_sync::compute_snapshot_fingerprint(
                &filtered,
                &final_tombstones,
                &final_flags,
            );
            (count, fp)
        } else {
            (outcome.synced_items, outcome.outbound_fingerprint)
        };

        if outcome.config_updated_from_remote {
            if let Some(ref remote_cfg) = outcome.merged_config_bundle {
                self.apply_remote_config_bundle(remote_cfg);
            }
        }

        let remote_sig = remote_sync_state_fingerprint(sync_path, &cfg.device_id);
        {
            let mut rt = self.sync_runtime.lock();
            rt.last_sync_at = Some(now_ms);
            rt.last_error = None;
            rt.remote_devices = outcome.remote_devices;
            rt.synced_items = synced_items;
            rt.last_remote_state_sig = Some(remote_sig);
            rt.last_check_at = Some(std::time::Instant::now());
            rt.last_written_fingerprint = Some(final_fp);
        }

        Ok((
            self.get_sync_status(),
            outcome.changed,
            outcome.config_updated_from_remote,
        ))
    }

    pub fn run_folder_sync_if_due(&self) -> (Option<HistoryDelta>, bool) {
        let cfg = self.get_settings().folder_sync;
        if !cfg.enabled
            || cfg.sync_dir.is_empty()
            || cfg.device_id.is_empty()
            || !self.has_sync_passphrase()
        {
            return (None, false);
        }
        let remote_sig = remote_sync_state_fingerprint(Path::new(&cfg.sync_dir), &cfg.device_id);
        let due = {
            let rt = self.sync_runtime.lock();
            match rt.last_check_at {
                None => true,
                Some(last) => {
                    rt.last_remote_state_sig.as_deref() != Some(remote_sig.as_str())
                        || last.elapsed()
                            >= std::time::Duration::from_secs(
                                (cfg.interval_minutes.max(1) as u64) * 60,
                            )
                }
            }
        };
        if !due {
            return (None, false);
        }
        match self.run_folder_sync() {
            Ok((_, hist_changed, cfg_changed)) => {
                let delta = hist_changed.then(|| HistoryDelta::reset(&self.get_public_history()));
                (delta, cfg_changed)
            }
            _ => (None, false),
        }
    }
}
