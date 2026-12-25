use super::*;

impl AppState {
    pub fn export_backup_json(&self) -> Result<String, String> {
        let history = self.get_history();
        let settings = self.get_settings();
        let backup = create_text_metadata_backup(&history, &settings);
        serde_json::to_string_pretty(&backup).map_err(|e| format!("Backup serialize error: {e}"))
    }

    pub fn import_history_json(
        &self,
        payload: serde_json::Value,
        mode: &str,
    ) -> Result<ImportHistoryResult, String> {
        let current_settings = self.get_settings();
        let (mut imported, settings_patch) = parse_import_payload(&payload, &current_settings)?;
        let count = imported.len();
        if count == 0 {
            let total = self.history.read().len();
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
            dedupe_history(imported)
        } else {
            let mut all = imported;
            all.extend(self.history.read().clone());
            dedupe_history(all)
        };

        if let Some(next_settings) = settings_patch {
            let _ = self.db.lock().save_settings(&next_settings);
            *self.ignored_regexes.write() =
                compile_ignored_regexes(&next_settings.ignored_patterns);
            *self.settings.write() = next_settings;
        }

        let (_, delta) = self.apply_retention_and_sync(merged);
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
        let legacy_dir = default_legacy_dir()
            .ok_or_else(|| "Could not resolve %AppData% directory".to_string())?;
        let current_settings = self.get_settings();
        let mut payload =
            migrate_legacy_dir(&legacy_dir, &options, &current_settings, &self.images)?;

        let imported_items = payload.items.len();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let tombstones = self.load_sync_tombstones();
        bump_items_past_tombstones(&mut payload.items, &tombstones, now_ms, false);
        self.clear_tombstones_for_items(&payload.items);
        let mut all = payload.items;
        all.extend(self.history.read().clone());
        let deduped = dedupe_history(all);

        let final_settings = if let Some(patched) = payload.settings_patch {
            let _ = self.db.lock().save_settings(&patched);
            *self.ignored_regexes.write() = compile_ignored_regexes(&patched.ignored_patterns);
            *self.settings.write() = patched.clone();
            patched
        } else {
            current_settings
        };

        let (_, delta) = self.apply_retention_and_sync(deduped);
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
        let items = self.get_history();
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
        let mut decoded =
            import_encrypted_backup_from_bytes(&blob, passphrase, &current_settings, &self.images)?;
        let imported = decoded.items.len();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let tombstones = self.load_sync_tombstones();
        bump_items_past_tombstones(&mut decoded.items, &tombstones, now_ms, false);
        self.clear_tombstones_for_items(&decoded.items);

        let merged = if mode == "replace" {
            dedupe_history(decoded.items)
        } else {
            let mut all = decoded.items;
            all.extend(self.history.read().clone());
            dedupe_history(all)
        };

        let _ = self.db.lock().save_settings(&decoded.settings);
        *self.ignored_regexes.write() = compile_ignored_regexes(&decoded.settings.ignored_patterns);
        *self.settings.write() = decoded.settings;

        let (_, delta) = self.apply_retention_and_sync(merged);
        Ok(ImportHistoryResult { delta, imported })
    }
}
