use super::*;

impl AppState {
    pub fn get_privacy_state(&self) -> PrivacyState {
        self.refresh_daily_counter();
        let pr = self.privacy.read();
        let now = chrono::Utc::now().timestamp_millis();
        let paused = match pr.pause_mode.as_deref() {
            Some("until-resume") | Some("application") => true,
            Some("timed") => pr.pause_until > now,
            _ => false,
        };
        PrivacyState {
            paused,
            pause_until: pr.pause_until,
            pause_mode: if paused { pr.pause_mode.clone() } else { None },
            protected_today: pr.protected_today,
            paused_workspace: if paused {
                pr.paused_workspace.clone()
            } else {
                None
            },
        }
    }

    pub fn refresh_daily_counter(&self) -> bool {
        let today = local_date_key();
        let mut pr = self.privacy.write();
        if pr.protected_date != today {
            pr.protected_date = today.clone();
            pr.protected_today = 0;
            let db = self.db.lock();
            let _ = db.set_meta("protected_date", &today);
            let _ = db.set_meta("protected_today", "0");
            return true;
        }
        false
    }

    pub fn record_protected_item(&self) -> PrivacyState {
        self.refresh_daily_counter();
        {
            let mut pr = self.privacy.write();
            pr.protected_today += 1;
            let db = self.db.lock();
            let _ = db.set_meta("protected_date", &pr.protected_date);
            let _ = db.set_meta("protected_today", &pr.protected_today.to_string());
        }
        self.get_privacy_state()
    }

    pub fn pause_monitoring(&self, mode: &str, minutes: Option<i64>) -> PrivacyState {
        let now = chrono::Utc::now().timestamp_millis();
        {
            let mut pr = self.privacy.write();
            match mode {
                "until-resume" => {
                    pr.pause_mode = Some("until-resume".to_string());
                    pr.pause_until = i64::MAX / 2;
                    pr.paused_workspace = None;
                    pr.paused_application_key = None;
                }
                "current-application" | "application" => {
                    if let Some(target) = self.foreground.get_pause_target() {
                        pr.pause_mode = Some("application".to_string());
                        pr.pause_until = i64::MAX / 2;
                        pr.paused_workspace = Some(target.workspace);
                        pr.paused_application_key = Some(target.application_key);
                    } else {
                        pr.pause_mode = Some("until-resume".to_string());
                        pr.pause_until = i64::MAX / 2;
                        pr.paused_workspace = None;
                        pr.paused_application_key = None;
                    }
                }
                _ => {
                    let mins = minutes.unwrap_or(5).clamp(1, 1440);
                    pr.pause_mode = Some("timed".to_string());
                    pr.pause_until = now + mins * 60 * 1000;
                    pr.paused_workspace = None;
                    pr.paused_application_key = None;
                }
            }
        }
        self.get_privacy_state()
    }

    pub fn resume_monitoring(&self) -> PrivacyState {
        {
            let mut pr = self.privacy.write();
            pr.pause_mode = None;
            pr.pause_until = 0;
            pr.paused_workspace = None;
            pr.paused_application_key = None;
        }
        self.get_privacy_state()
    }

    /// Check timed or application-scoped pause auto-resume. Returns true if resumed.
    pub fn check_pause_auto_resume(&self, current_target: Option<&ForegroundTarget>) -> bool {
        let now = chrono::Utc::now().timestamp_millis();
        let should_resume = {
            let pr = self.privacy.read();
            match pr.pause_mode.as_deref() {
                Some("timed") => pr.pause_until > 0 && pr.pause_until <= now,
                Some("application") => {
                    if let Some(target) = current_target {
                        if let Some(ref paused_key) = pr.paused_application_key {
                            target.application_key != *paused_key
                        } else if let Some(ref paused_ws) = pr.paused_workspace {
                            target.workspace != *paused_ws
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                }
                _ => false,
            }
        };
        if should_resume {
            self.resume_monitoring();
            return true;
        }
        false
    }

    pub fn schedule_clipboard_clear(
        &self,
        seq: u32,
        seconds: u32,
        reason: &str,
    ) -> Option<ClipboardClearStatus> {
        if seconds == 0 {
            return None;
        }
        let clamped = seconds.clamp(1, 600) as i64;
        let clear_at = chrono::Utc::now().timestamp_millis() + clamped * 1000;
        let mut pr = self.privacy.write();
        pr.pending_clear_seq = seq;
        pr.pending_clear_at = clear_at;
        pr.pending_clear_reason = Some(reason.to_string());
        Some(ClipboardClearStatus {
            active: true,
            clear_at,
            reason: pr.pending_clear_reason.clone(),
        })
    }

    pub fn get_clipboard_clear_status(&self) -> ClipboardClearStatus {
        let now = chrono::Utc::now().timestamp_millis();
        let pr = self.privacy.read();
        let active = pr.pending_clear_at > now;
        ClipboardClearStatus {
            active,
            clear_at: if active { pr.pending_clear_at } else { 0 },
            reason: if active {
                pr.pending_clear_reason.clone()
            } else {
                None
            },
        }
    }

    pub fn clear_system_clipboard_now(&self) -> Result<bool, String> {
        let expected_seq = {
            let mut pr = self.privacy.write();
            let seq = pr.pending_clear_seq;
            pr.pending_clear_seq = 0;
            pr.pending_clear_at = 0;
            pr.pending_clear_reason = None;
            seq
        };
        let cleared = if expected_seq != 0 {
            clear_system_clipboard_if_seq(expected_seq)?
        } else {
            clear_system_clipboard_if_seq(0)?
        };
        if let Some(new_seq) = cleared {
            self.last_self_seq.store(new_seq, Ordering::SeqCst);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Check whether the scheduled sensitive clipboard clear has expired.
    /// Returns `true` when the timer fired (whether or not the OS clipboard still matched).
    pub fn check_and_execute_clipboard_clear(&self) -> bool {
        let now = chrono::Utc::now().timestamp_millis();
        let expected_seq = {
            let mut pr = self.privacy.write();
            if pr.pending_clear_at == 0 || pr.pending_clear_at > now {
                return false;
            }
            let seq = pr.pending_clear_seq;
            pr.pending_clear_seq = 0;
            pr.pending_clear_at = 0;
            pr.pending_clear_reason = None;
            seq
        };
        if let Ok(Some(new_seq)) = clear_system_clipboard_if_seq(expected_seq) {
            self.last_self_seq.store(new_seq, Ordering::SeqCst);
        }
        true
    }

    pub fn touch_activity(&self) {
        self.lock_runtime.write().last_activity_ms = chrono::Utc::now().timestamp_millis();
    }

    pub fn has_app_lock_pin(&self) -> bool {
        self.db
            .lock()
            .get_meta("app_lock_pin_hash")
            .is_some_and(|s| !s.is_empty())
    }

    pub fn get_app_lock_status(&self) -> AppLockStatus {
        let s = self.settings.read();
        let rt = self.lock_runtime.read();
        let has_pin = self.has_app_lock_pin();
        let vault_crypto_active = self.has_vault_crypto();
        let vault_unlocked = !s.app_lock_enabled
            || (rt.vault_unlocked && (!vault_crypto_active || self.vault_cipher.read().is_some()));
        let vault_requires_pin_unlock = s.app_lock_enabled
            && vault_crypto_active
            && !s.vault_allow_windows_hello
            && !vault_unlocked;
        AppLockStatus {
            enabled: s.app_lock_enabled,
            locked: s.app_lock_enabled && !s.app_lock_vault_only && rt.app_locked,
            vault_unlocked,
            has_pin,
            windows_hello_available: check_windows_hello_available(),
            use_windows_hello: s.app_lock_use_windows_hello,
            vault_only: s.app_lock_vault_only,
            idle_minutes: s.app_lock_idle_minutes,
            lock_on_session_lock: s.app_lock_on_session_lock,
            vault_crypto_active,
            vault_allow_windows_hello: s.vault_allow_windows_hello,
            vault_requires_pin_unlock,
        }
    }

    fn evict_vault_from_memory(&self) {
        *self.vault_cipher.write() = None;
        self.images.clear_thumb_cache();
        if self.has_vault_crypto() {
            let mut h = self.history.write();
            let mut idx = self.search_index.write();
            h.retain(|item| {
                if item.vault {
                    idx.remove(&item.id);
                    false
                } else {
                    true
                }
            });
        }
    }

    fn load_vault_into_memory(&self, vc: &VaultCipher) {
        let vault_rows = self
            .db
            .lock()
            .load_vault_items(Some(vc))
            .unwrap_or_default();
        if vault_rows.is_empty() {
            return;
        }
        let mut h = self.history.write();
        let mut idx = self.search_index.write();
        let existing_ids: HashSet<String> = h.iter().map(|i| i.id.clone()).collect();
        for item in vault_rows {
            if !existing_ids.contains(&item.id) {
                idx.insert(item.id.clone(), PreNormalizedItem::from_item(&item));
                h.push(Arc::new(item));
            }
        }
        h.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.favorited.cmp(&a.favorited))
                .then_with(|| b.timestamp.cmp(&a.timestamp))
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn configure_app_lock(
        &self,
        enabled: bool,
        pin: Option<String>,
        use_windows_hello: bool,
        idle_minutes: u32,
        lock_on_session_lock: bool,
        vault_only: bool,
        vault_allow_windows_hello: bool,
    ) -> Result<AppLockStatus, String> {
        if self.is_full_app_locked()
            || (self.settings.read().app_lock_enabled && !self.is_vault_accessible())
        {
            return Err("Unlock app/vault before changing lock settings".to_string());
        }
        let clean_pin = pin
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let new_pin_hash = match clean_pin.as_deref() {
            Some(raw) => Some(hash_pin(raw)?),
            None => None,
        };
        let has_pin = new_pin_hash.is_some() || self.has_app_lock_pin();
        let hello_avail = check_windows_hello_available();
        if enabled && !has_pin && !(use_windows_hello && hello_avail) {
            return Err("Set a PIN or enable Windows Hello before activating app lock".to_string());
        }

        if !enabled {
            if clean_pin.is_some() {
                return Err(
                    "Enable app lock when setting a PIN so the independent Vault key can be encrypted"
                        .to_string(),
                );
            }
            // Disabling app lock: downgrade CMVT1 vault rows & images back to CMRS1 so user never loses Vault access.
            if self.has_vault_crypto() {
                let Some(vc) = self.current_vault_cipher() else {
                    return Err("Unlock Vault with PIN before disabling app lock".to_string());
                };
                self.db.lock().migrate_vault_rows_to_cmrs1(&vc)?;
                let vault_img_paths: Vec<String> = self
                    .history
                    .read()
                    .iter()
                    .filter(|i| i.vault)
                    .filter_map(|i| i.image_path.clone())
                    .collect();
                for p in vault_img_paths {
                    self.images.reencrypt_image_between_vault(&p, false, &vc)?;
                }
                {
                    let db = self.db.lock();
                    let _ = db.delete_meta("vault_dek_pin_wrap");
                    let _ = db.delete_meta("vault_dek_dpapi_wrap");
                }
                *self.vault_cipher.write() = None;
            }
        } else {
            // Prepare & commit Vault DEK wrapping/migration BEFORE mutating app_lock_pin_hash
            // so a partial failure can never leave app_lock_pin_hash and vault_dek_pin_wrap mismatched.
            if let Some(ref raw_pin) = clean_pin {
                let existing_wrap = self.has_vault_crypto();
                if existing_wrap {
                    let Some(vc) = self.current_vault_cipher() else {
                        return Err("Unlock Vault with current PIN before rotating PIN".to_string());
                    };
                    let rewrapped = wrap_dek_with_pin(vc.dek_bytes(), raw_pin)?;
                    if let Some(ref hash) = new_pin_hash {
                        self.db.lock().set_meta_pair_tx(
                            "app_lock_pin_hash",
                            hash,
                            "vault_dek_pin_wrap",
                            &rewrapped,
                        )?;
                    } else {
                        self.db.lock().set_meta("vault_dek_pin_wrap", &rewrapped)?;
                    }
                } else {
                    let dek = generate_vault_dek();
                    let wrapped = wrap_dek_with_pin(&dek, raw_pin)?;
                    let vc = VaultCipher::from_dek(dek);
                    self.db.lock().migrate_vault_rows_to_cmvt1(&vc)?;
                    let vault_img_paths: Vec<String> = self
                        .history
                        .read()
                        .iter()
                        .filter(|i| i.vault)
                        .filter_map(|i| i.image_path.clone())
                        .collect();
                    for p in vault_img_paths {
                        self.images.reencrypt_image_between_vault(&p, true, &vc)?;
                    }
                    if let Some(ref hash) = new_pin_hash {
                        self.db.lock().set_meta_pair_tx(
                            "app_lock_pin_hash",
                            hash,
                            "vault_dek_pin_wrap",
                            &wrapped,
                        )?;
                    } else {
                        self.db.lock().set_meta("vault_dek_pin_wrap", &wrapped)?;
                    }
                    *self.vault_cipher.write() = Some(vc);
                }
            } else if let Some(ref hash) = new_pin_hash {
                self.db.lock().set_meta("app_lock_pin_hash", hash)?;
            }
            if vault_allow_windows_hello && self.has_vault_crypto() {
                if let Some(vc) = self.current_vault_cipher() {
                    let dpapi_wrap = wrap_dek_with_dpapi(vc.dek_bytes())?;
                    self.db
                        .lock()
                        .set_meta("vault_dek_dpapi_wrap", &dpapi_wrap)?;
                }
            } else {
                let _ = self.db.lock().delete_meta("vault_dek_dpapi_wrap");
            }
        }

        let mut next = self.settings.read().clone();
        next.app_lock_enabled = enabled;
        next.app_lock_use_windows_hello = use_windows_hello;
        next.app_lock_idle_minutes = idle_minutes.min(240);
        next.app_lock_on_session_lock = lock_on_session_lock;
        next.app_lock_vault_only = vault_only;
        next.vault_allow_windows_hello =
            enabled && vault_allow_windows_hello && self.has_vault_crypto();
        let next = next.sanitize();
        self.db.lock().save_settings(&next)?;
        *self.settings.write() = next;

        {
            let mut rt = self.lock_runtime.write();
            rt.last_activity_ms = chrono::Utc::now().timestamp_millis();
            rt.failed_pin_attempts = 0;
            rt.pin_cooldown_until_ms = 0;
            rt.app_locked = false;
            rt.vault_unlocked = true;
        }
        Ok(self.get_app_lock_status())
    }

    pub fn lock_app_now(&self) -> AppLockStatus {
        let enabled = {
            let s = self.settings.read();
            if s.app_lock_enabled {
                let mut rt = self.lock_runtime.write();
                rt.app_locked = !s.app_lock_vault_only;
                rt.vault_unlocked = false;
                true
            } else {
                false
            }
        };
        if enabled {
            self.paste_queue.stop();
            self.evict_vault_from_memory();
            crate::win32::drag_drop::purge_all_drag_temp_files();
        }
        self.get_app_lock_status()
    }

    pub fn check_idle_auto_lock(&self) -> bool {
        let (enabled, idle_mins, vault_only) = {
            let s = self.settings.read();
            (
                s.app_lock_enabled,
                s.app_lock_idle_minutes,
                s.app_lock_vault_only,
            )
        };
        if !enabled || idle_mins == 0 {
            return false;
        }
        let now = chrono::Utc::now().timestamp_millis();
        let locked = {
            let mut rt = self.lock_runtime.write();
            let already_locked = if vault_only {
                !rt.vault_unlocked
            } else {
                rt.app_locked && !rt.vault_unlocked
            };
            if already_locked {
                false
            } else if now.saturating_sub(rt.last_activity_ms) >= (idle_mins as i64) * 60_000 {
                rt.app_locked = !vault_only;
                rt.vault_unlocked = false;
                true
            } else {
                false
            }
        };
        if locked {
            self.paste_queue.stop();
            self.evict_vault_from_memory();
            crate::win32::drag_drop::purge_all_drag_temp_files();
        }
        locked
    }

    pub fn unlock_app(&self, method: &str, pin: Option<String>) -> Result<AppLockStatus, String> {
        let s = self.settings.read().clone();
        if !s.app_lock_enabled {
            return Ok(self.get_app_lock_status());
        }
        let is_en = is_english_language(&s.language);
        let now = chrono::Utc::now().timestamp_millis();

        if method == "windows-hello" {
            if !s.app_lock_use_windows_hello {
                return Err("Windows Hello unlock is disabled".to_string());
            }
            let prompt = if is_en {
                "Unlock ClipMaster"
            } else {
                "验证身份以解锁 ClipMaster"
            };
            let ok = verify_windows_hello(prompt)?;
            if !ok {
                return Err(if is_en {
                    "Windows Hello verification cancelled or failed".to_string()
                } else {
                    "Windows Hello 验证未通过".to_string()
                });
            }
            let has_crypto = self.has_vault_crypto();
            let mut unlocked_vault = !has_crypto;
            if has_crypto && s.vault_allow_windows_hello {
                if let Some(dpapi_wrap) = self.db.lock().get_meta("vault_dek_dpapi_wrap") {
                    if let Ok(dek) = unwrap_dek_with_dpapi(&dpapi_wrap) {
                        let vc = VaultCipher::from_dek(dek);
                        self.load_vault_into_memory(&vc);
                        *self.vault_cipher.write() = Some(vc);
                        unlocked_vault = true;
                    }
                }
            }
            let mut rt = self.lock_runtime.write();
            rt.app_locked = false;
            rt.vault_unlocked = unlocked_vault;
            rt.failed_pin_attempts = 0;
            rt.pin_cooldown_until_ms = 0;
            rt.last_activity_ms = now;
            drop(rt);
            return Ok(self.get_app_lock_status());
        }

        let _pin_guard = self.pin_verify_lock.lock();
        {
            let rt = self.lock_runtime.read();
            if rt.pin_cooldown_until_ms > now {
                let secs = (rt.pin_cooldown_until_ms - now + 999) / 1000;
                return Err(if is_en {
                    format!("Too many attempts; retry in {secs}s")
                } else {
                    format!("错误次数过多，请 {secs} 秒后重试")
                });
            }
        }
        let stored = self
            .db
            .lock()
            .get_meta("app_lock_pin_hash")
            .ok_or_else(|| "No PIN configured".to_string())?;
        let raw_pin = pin.as_deref().unwrap_or("");
        let ok = verify_pin(raw_pin, &stored);
        if !ok {
            let mut rt = self.lock_runtime.write();
            rt.failed_pin_attempts = rt.failed_pin_attempts.saturating_add(1);
            if rt.failed_pin_attempts >= 5 {
                let shift = (rt.failed_pin_attempts - 5).min(2);
                let cooldown_s = 15i64 << shift;
                rt.pin_cooldown_until_ms = now + cooldown_s * 1000;
            }
            return Err(if is_en {
                "Incorrect PIN".to_string()
            } else {
                "PIN 码错误".to_string()
            });
        }

        // Unwrap or initialize the independent Vault DEK upon successful PIN verification.
        let existing_wrap = self.db.lock().get_meta("vault_dek_pin_wrap");
        let vc_to_install = if let Some(wrap) = existing_wrap.filter(|w| !w.is_empty()) {
            let dek = unwrap_dek_with_pin(&wrap, raw_pin)?;
            let vc = VaultCipher::from_dek(dek);
            self.db.lock().migrate_vault_rows_to_cmvt1(&vc)?;
            let vault_imgs: Vec<String> = self
                .db
                .lock()
                .load_vault_items(Some(&vc))
                .unwrap_or_default()
                .into_iter()
                .filter_map(|i| i.image_path)
                .collect();
            for p in vault_imgs {
                let _ = self.images.reencrypt_image_between_vault(&p, true, &vc);
            }
            vc
        } else {
            let dek = generate_vault_dek();
            let wrapped = wrap_dek_with_pin(&dek, raw_pin)?;
            let vc = VaultCipher::from_dek(dek);
            self.db.lock().migrate_vault_rows_to_cmvt1(&vc)?;
            let vault_imgs: Vec<String> = self
                .db
                .lock()
                .load_vault_items(Some(&vc))
                .unwrap_or_default()
                .into_iter()
                .filter_map(|i| i.image_path)
                .collect();
            for p in vault_imgs {
                let _ = self.images.reencrypt_image_between_vault(&p, true, &vc);
            }
            self.db.lock().set_meta("vault_dek_pin_wrap", &wrapped)?;
            if s.vault_allow_windows_hello {
                if let Ok(dpapi_wrap) = wrap_dek_with_dpapi(vc.dek_bytes()) {
                    let _ = self.db.lock().set_meta("vault_dek_dpapi_wrap", &dpapi_wrap);
                }
            }
            vc
        };

        // Load and publish Vault cipher + unlock flags atomically under lock ordering.
        self.load_vault_into_memory(&vc_to_install);
        *self.vault_cipher.write() = Some(vc_to_install);
        let mut rt = self.lock_runtime.write();
        rt.app_locked = false;
        rt.vault_unlocked = true;
        rt.failed_pin_attempts = 0;
        rt.pin_cooldown_until_ms = 0;
        rt.last_activity_ms = now;
        drop(rt);
        Ok(self.get_app_lock_status())
    }
}
