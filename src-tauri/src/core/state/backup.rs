use super::*;

fn preserve_local_security_settings(current: &Settings, next: &mut Settings) {
    next.app_lock_enabled = current.app_lock_enabled;
    next.app_lock_use_windows_hello = current.app_lock_use_windows_hello;
    next.app_lock_idle_minutes = current.app_lock_idle_minutes;
    next.app_lock_on_session_lock = current.app_lock_on_session_lock;
    next.app_lock_vault_only = current.app_lock_vault_only;
    next.vault_allow_windows_hello = current.vault_allow_windows_hello;
    next.custom_scripts_enabled = current.custom_scripts_enabled;
    next.local_script_actions = current.local_script_actions.clone();
    next.capture_ocr_hotkey = current.capture_ocr_hotkey.clone();
}

impl AppState {
    pub fn export_backup_json(&self) -> Result<String, String> {
        if self.is_full_app_locked() {
            return Err("App is locked".to_string());
        }
        let history = if self.is_vault_accessible() {
            self.get_history_hydrated()
        } else {
            self.get_public_history_hydrated()
        };
        let settings = self.get_settings();
        let backup = create_text_metadata_backup(&history, &settings);
        serde_json::to_string_pretty(&backup).map_err(|e| format!("Backup serialize error: {e}"))
    }

    pub fn import_history_json(
        &self,
        payload: serde_json::Value,
        mode: &str,
    ) -> Result<ImportHistoryResult, String> {
        if self.is_full_app_locked() {
            return Err("App is locked".to_string());
        }
        let current_settings = self.get_settings();
        let vault_ok = self.is_vault_accessible();
        let (mut imported, settings_patch) = parse_import_payload(&payload, &current_settings)?;
        if !vault_ok {
            imported.retain(|i| !i.vault);
        }
        let count = imported.len();
        if count == 0 {
            let total = self.history.read().iter().filter(|i| !i.vault).count();
            return Ok(ImportHistoryResult {
                delta: HistoryDelta::upsert(Vec::new(), Vec::new(), total),
                imported: 0,
            });
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        let tombstones = self.load_sync_tombstones();
        bump_items_past_tombstones(&mut imported, &tombstones, now_ms, false);
        self.clear_tombstones_for_items(&imported);

        let merged = if mode == "replace" {
            let mut all = imported;
            if !vault_ok {
                all.extend(
                    self.history
                        .read()
                        .iter()
                        .filter(|i| i.vault)
                        .map(|a| (**a).clone()),
                );
            }
            dedupe_history(all)
        } else {
            let mut all = imported;
            all.extend(self.get_history());
            dedupe_history(all)
        };

        if let Some(mut next_settings) = settings_patch {
            preserve_local_security_settings(&current_settings, &mut next_settings);
            let _ = self.db.lock().save_settings(&next_settings);
            *self.ignored_regexes.write() =
                compile_ignored_regexes(&next_settings.ignored_patterns);
            *self.settings.write() = next_settings;
        }

        let (_, delta) = self.apply_retention_and_sync(merged.into_iter().map(Arc::new).collect());
        Ok(ImportHistoryResult {
            delta,
            imported: count,
        })
    }

    pub fn inspect_legacy_electron(&self) -> LegacyInspectResult {
        let migrated_at = self
            .db
            .lock()
            .get_meta("legacy_migrated_at")
            .and_then(|s| s.parse::<i64>().ok());
        let Some(legacy_dir) = default_legacy_dir() else {
            return LegacyInspectResult {
                found: false,
                legacy_dir: String::new(),
                data_file_exists: false,
                encrypted: false,
                total_items: 0,
                favorite_items: 0,
                pinned_items: 0,
                image_items: 0,
                image_files_count: 0,
                already_migrated_at: migrated_at,
                error: None,
            };
        };
        inspect_legacy_dir(&legacy_dir, migrated_at)
    }

    pub fn import_legacy_electron(
        &self,
        options: LegacyImportOptions,
    ) -> Result<LegacyImportResult, String> {
        if self.is_full_app_locked() {
            return Err("App is locked".to_string());
        }
        let legacy_dir = default_legacy_dir()
            .ok_or_else(|| "Could not resolve %AppData% directory".to_string())?;
        let current_settings = self.get_settings();
        let vault_ok = self.is_vault_accessible();
        let mut payload =
            migrate_legacy_dir(&legacy_dir, &options, &current_settings, &self.images)?;
        if !vault_ok {
            payload.items.retain(|i| !i.vault);
        }

        let imported_items = payload.items.len();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let tombstones = self.load_sync_tombstones();
        bump_items_past_tombstones(&mut payload.items, &tombstones, now_ms, false);
        self.clear_tombstones_for_items(&payload.items);
        let mut all = payload.items;
        all.extend(self.get_history());
        let deduped = dedupe_history(all);

        let final_settings = if let Some(mut patched) = payload.settings_patch {
            preserve_local_security_settings(&current_settings, &mut patched);
            let _ = self.db.lock().save_settings(&patched);
            *self.ignored_regexes.write() = compile_ignored_regexes(&patched.ignored_patterns);
            *self.settings.write() = patched.clone();
            patched
        } else {
            current_settings
        };

        let (_, delta) = self.apply_retention_and_sync(deduped.into_iter().map(Arc::new).collect());
        let migrated_at = chrono::Utc::now().timestamp_millis();
        let _ = self
            .db
            .lock()
            .set_meta("legacy_migrated_at", &migrated_at.to_string());

        Ok(LegacyImportResult {
            delta,
            settings: final_settings,
            imported_items,
            imported_images: payload.imported_images,
            skipped_images: payload.skipped_images,
            migrated_at,
        })
    }

    pub fn export_cmbackup(
        &self,
        dest_path: &str,
        passphrase: &str,
        include_images: bool,
    ) -> Result<usize, String> {
        if self.is_full_app_locked() {
            return Err("App is locked".to_string());
        }
        let items = if self.is_vault_accessible() {
            self.get_history_hydrated()
        } else {
            self.get_public_history_hydrated()
        };
        let settings = self.get_settings();
        let blob = export_encrypted_backup_to_bytes(
            &items,
            &settings,
            &self.images,
            passphrase,
            include_images,
            DEFAULT_PBKDF2_ITERATIONS,
        )?;
        let path = std::path::Path::new(dest_path);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create backup directory: {e}"))?;
            }
        }
        std::fs::write(path, &blob).map_err(|e| format!("Failed to write backup file: {e}"))?;
        Ok(blob.len())
    }

    pub fn import_cmbackup(
        &self,
        src_path: &str,
        passphrase: &str,
        mode: &str,
    ) -> Result<ImportHistoryResult, String> {
        if self.is_full_app_locked() {
            return Err("App is locked".to_string());
        }
        let size = std::fs::metadata(src_path)
            .map_err(|e| format!("Failed to stat backup file: {e}"))?
            .len();
        if size > MAX_CMBACKUP_FILE_BYTES {
            return Err(format!(
                "Backup file is too large ({size} bytes; max {MAX_CMBACKUP_FILE_BYTES})"
            ));
        }
        let blob =
            std::fs::read(src_path).map_err(|e| format!("Failed to read backup file: {e}"))?;
        let current_settings = self.get_settings();
        let vault_ok = self.is_vault_accessible();
        let mut decoded =
            import_encrypted_backup_from_bytes(&blob, passphrase, &current_settings, &self.images)?;
        if !vault_ok {
            decoded.items.retain(|i| !i.vault);
        }
        let imported = decoded.items.len();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let tombstones = self.load_sync_tombstones();
        bump_items_past_tombstones(&mut decoded.items, &tombstones, now_ms, false);
        self.clear_tombstones_for_items(&decoded.items);

        let merged = if mode == "replace" {
            let mut all = decoded.items;
            if !vault_ok {
                all.extend(
                    self.history
                        .read()
                        .iter()
                        .filter(|i| i.vault)
                        .map(|a| (**a).clone()),
                );
            }
            dedupe_history(all)
        } else {
            let mut all = decoded.items;
            all.extend(self.get_history());
            dedupe_history(all)
        };

        preserve_local_security_settings(&current_settings, &mut decoded.settings);
        let _ = self.db.lock().save_settings(&decoded.settings);
        *self.ignored_regexes.write() = compile_ignored_regexes(&decoded.settings.ignored_patterns);
        *self.settings.write() = decoded.settings;

        let (_, delta) = self.apply_retention_and_sync(merged.into_iter().map(Arc::new).collect());
        Ok(ImportHistoryResult { delta, imported })
    }
}
