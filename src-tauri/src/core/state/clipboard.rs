use super::*;

impl AppState {
    pub fn attach_ocr_worker(&self, worker: OcrWorker) {
        *self.ocr_worker.write() = Some(worker);
    }

    pub fn set_item_ocr(&self, item_id: &str, ocr_text: String) -> Option<HistoryDelta> {
        let cleaned = ocr_text.trim().to_string();
        if cleaned.is_empty() {
            return None;
        }
        let mut updated_summary = None;
        let mut item_is_vault = false;
        let public_count = {
            let mut guard = self.history.write();
            if let Some(pos) = guard.iter().position(|i| i.id == item_id) {
                item_is_vault = guard[pos].vault;
                if guard[pos].ocr_text.as_deref() != Some(cleaned.as_str()) {
                    let item = Arc::make_mut(&mut guard[pos]);
                    item.ocr_text = Some(cleaned.clone());
                    self.search_index
                        .write()
                        .insert(item.id.clone(), PreNormalizedItem::from_item(item));
                    updated_summary = Some(item.to_summary());
                }
            }
            guard.iter().filter(|i| !i.vault).count()
        };
        if let Some(summary) = updated_summary {
            let vc = if item_is_vault {
                self.current_vault_cipher()
            } else {
                None
            };
            let _ = self.db.lock().update_item_ocr_with_vault(
                item_id,
                &cleaned,
                item_is_vault,
                vc.as_ref(),
            );
            if !item_is_vault && !self.is_full_app_locked() {
                return Some(HistoryDelta::upsert(
                    vec![summary],
                    Vec::new(),
                    public_count,
                ));
            }
        }
        None
    }

    pub fn run_ocr_for_item(&self, item_id: &str) -> Result<String, String> {
        if self.is_full_app_locked() {
            return Err("App is locked".to_string());
        }
        self.touch_activity();
        let (image_path, is_vault) = {
            let guard = self.history.read();
            let item = guard
                .iter()
                .find(|i| i.id == item_id && i.item_type == "image")
                .ok_or_else(|| "找不到该图片记录".to_string())?;
            if item.vault && !self.is_vault_accessible() {
                return Err("Vault is locked".to_string());
            }
            let p = item
                .image_path
                .clone()
                .ok_or_else(|| "找不到该图片记录".to_string())?;
            (p, item.vault)
        };

        let vc = if is_vault {
            self.current_vault_cipher()
        } else {
            None
        };
        let png_bytes = self
            .images
            .read_image_bytes_for_vault(&image_path, vc.as_ref())
            .ok_or_else(|| "无法读取图片缓存文件".to_string())?;
        let ocr_lang = self.settings.read().ocr_language.clone();
        let text = recognize_image_bytes(&png_bytes, Some(&ocr_lang))?;
        let cleaned = text.trim().to_string();
        if !cleaned.is_empty() {
            self.set_item_ocr(item_id, cleaned.clone());
        }
        Ok(cleaned)
    }

    pub fn backfill_image_ocr(&self) -> usize {
        let Some(worker) = self.ocr_worker.read().clone() else {
            return 0;
        };
        let targets: Vec<(String, String, bool)> = self
            .history
            .read()
            .iter()
            .filter(|i| i.item_type == "image" && i.ocr_text.is_none())
            .filter_map(|i| i.image_path.clone().map(|p| (i.id.clone(), p, i.vault)))
            .collect();
        let vc = self.current_vault_cipher();
        let mut queued = 0usize;
        for (id, path, is_vault) in targets {
            let key = if is_vault { vc.as_ref() } else { None };
            if let Some(bytes) = self.images.read_image_bytes_for_vault(&path, key) {
                worker.enqueue(id, bytes);
                queued += 1;
            }
        }
        queued
    }

    pub fn read_live_clipboard_text(&self, exclude_content: Option<&str>) -> String {
        if self.is_full_app_locked() {
            return String::new();
        }
        if let Ok(snap) = read_clipboard_snapshot(false) {
            let t = snap.text;
            if !t.trim().is_empty() && exclude_content.map(|e| e != t).unwrap_or(true) {
                return t;
            }
        }
        // Fallback to most recent non-image, non-vault, non-template item in history
        let guard = self.history.read();
        for item in guard.iter() {
            if item.item_type == "image" || item.vault {
                continue;
            }
            if exclude_content.map(|e| e == item.content).unwrap_or(false) {
                continue;
            }
            if !has_template_variables(&item.content) && !item.content.trim().is_empty() {
                return item.content.clone();
            }
        }
        String::new()
    }

    pub fn write_raw_text_silent(&self, text: &str) -> Result<(), String> {
        if text.len() > MAX_TEXT_BYTES {
            return Err("Clipboard text exceeds maximum limit".to_string());
        }
        let seq = write_clipboard_text(text, None, None)?;
        self.last_self_seq.store(seq, Ordering::SeqCst);
        *self.last_format_hash.lock() = format_hash(text, None, None);
        Ok(())
    }

    pub fn write_paste_queue_entry(&self, entry: &PasteQueueEntry) -> Result<(), String> {
        if entry.item_type == "image" {
            if let Some(ref img_path) = entry.image_path {
                if let Some(bytes) = self.images.read_image_bytes(img_path) {
                    let seq = write_clipboard_image(&bytes)?;
                    self.last_self_seq.store(seq, Ordering::SeqCst);
                    if let Some(stem) = std::path::Path::new(img_path)
                        .file_stem()
                        .and_then(|s| s.to_str())
                    {
                        *self.last_image_hash.lock() = stem.to_string();
                    }
                    return Ok(());
                }
            }
            return Err("无法读取队列中的图片".to_string());
        }

        if entry.item_type == "file-list" {
            if let Some(ref files) = entry.files {
                if let Ok(seq) = write_clipboard_files(files) {
                    self.last_self_seq.store(seq, Ordering::SeqCst);
                    let joined = files.join("\n");
                    *self.last_format_hash.lock() = format_hash(&joined, None, None);
                    return Ok(());
                }
            }
        }

        let final_text = if has_template_variables(&entry.content) {
            let settings = self.get_settings();
            let live = self.read_live_clipboard_text(Some(&entry.content));
            let active_app = self
                .foreground
                .peek_quick_paste_target()
                .map(|t| t.workspace);
            render_template(
                &entry.content,
                &live,
                &settings.redactor_rules,
                active_app.as_deref(),
            )
            .rendered
        } else {
            entry.content.clone()
        };
        self.write_raw_text_silent(&final_text)
    }

    /// Handle a native Win32 `WM_CLIPBOARDUPDATE` event.
    /// Returns `(history_delta, privacy_changed)`.
    pub fn handle_clipboard_update(&self) -> (Option<HistoryDelta>, bool) {
        let seq = current_sequence_number();
        let prev_seq = self.last_clipboard_seq.swap(seq, Ordering::SeqCst);
        if seq != 0 && seq == prev_seq {
            return (None, false);
        }
        if seq != 0 && seq == self.last_self_seq.load(Ordering::SeqCst) {
            return (None, false);
        }

        // Snapshot only the few settings fields the hot path reads, instead of
        // cloning the whole Settings struct (saved filters, context-paste strings,
        // recent searches, ...) on every clipboard update.
        let (
            record_images,
            blocked_applications,
            blocked_domains,
            blocked_window_titles,
            ignore_sensitive,
            sensitive_rules,
            auto_clean_urls,
            ocr_enabled,
            auto_clear_otp_seconds,
        ) = {
            let s = self.settings.read();
            (
                s.record_images,
                s.blocked_applications.clone(),
                s.blocked_domains.clone(),
                s.blocked_window_titles.clone(),
                s.ignore_sensitive,
                s.sensitive_rules.clone(),
                s.auto_clean_urls,
                s.ocr_enabled,
                s.auto_clear_otp_seconds,
            )
        };
        let Ok(snapshot) = read_clipboard_snapshot(record_images) else {
            return (None, false);
        };

        if snapshot.excluded_from_history {
            self.record_protected_item();
            return (None, true);
        }

        let fg = self.foreground.current_external();
        let privacy_resumed = self.check_pause_auto_resume(fg.as_ref());

        let is_paused = self.get_privacy_state().paused;
        let text = if snapshot.text.len() <= MAX_TEXT_BYTES {
            snapshot.text
        } else {
            String::new()
        };
        let html = snapshot.html.filter(|s| s.len() <= MAX_TEXT_BYTES);
        let rtf = snapshot.rtf.filter(|s| s.len() <= MAX_TEXT_BYTES);
        let source_url = snapshot.source_url;
        let source_window_title = fg.as_ref().and_then(|t| t.window_title.clone());
        let files = snapshot.files;
        let fmt_hash = format_hash(&text, html.as_deref(), rtf.as_deref());

        if is_paused {
            *self.last_format_hash.lock() = fmt_hash;
            return (None, privacy_resumed);
        }

        // Check blocked application, domain, or window title
        let source_app = fg.as_ref().map(|t| t.process_name.clone());
        if matches_blocked_application(&blocked_applications, source_app.as_deref())
            || matches_blocked_domain(&blocked_domains, source_url.as_deref())
            || matches_blocked_window_title(&blocked_window_titles, source_window_title.as_deref())
        {
            let mut protected = false;
            if (!text.is_empty() || html.is_some() || rtf.is_some() || !files.is_empty())
                && *self.last_format_hash.lock() != fmt_hash
            {
                *self.last_format_hash.lock() = fmt_hash;
                protected = true;
            }
            if snapshot.image_png.is_some() {
                protected = true;
            }
            if protected {
                self.record_protected_item();
                return (None, true);
            }
            return (None, privacy_resumed);
        }

        // Check ignored patterns & sensitive content rules. Only build the joined
        // scan string when the content actually differs from the last processed
        // snapshot, so duplicate copies skip the allocation + regex scan entirely.
        let url_cleaned_candidate =
            if auto_clean_urls && files.is_empty() && !text.trim().is_empty() {
                clean_tracking_url(&text)
            } else {
                None
            };
        let mut pre_eval_outcome: Option<crate::core::rules::CopyRuleOutcome> = None;
        if *self.last_format_hash.lock() != fmt_hash {
            let scan_text = [
                text.as_str(),
                html.as_deref().unwrap_or(""),
                rtf.as_deref().unwrap_or(""),
            ]
            .iter()
            .filter(|s| !s.trim().is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join("\n");

            if !scan_text.is_empty() {
                let ignored = self
                    .ignored_regexes
                    .read()
                    .iter()
                    .any(|re| re.is_match(&scan_text));
                if ignored {
                    *self.last_format_hash.lock() = fmt_hash;
                    self.record_protected_item();
                    return (None, true);
                }
                if ignore_sensitive && is_sensitive_content(&scan_text, &sensitive_rules) {
                    let mut allowed_by_rule = false;
                    if files.is_empty() && !text.trim().is_empty() {
                        let (copy_rules, redactor_rules) = {
                            let s = self.settings.read();
                            (s.copy_rules.clone(), s.redactor_rules.clone())
                        };
                        let has_sensitive_handler = copy_rules
                            .iter()
                            .any(|r| r.enabled && (r.transform_id == "redact" || r.move_to_vault));
                        if has_sensitive_handler {
                            let rule_input = url_cleaned_candidate.as_deref().unwrap_or(&text);
                            let init_type = classify_content(rule_input);
                            let outcome = crate::core::rules::evaluate_copy_rules_with_context(
                                init_type,
                                rule_input,
                                source_app.as_deref(),
                                source_url.as_deref(),
                                source_window_title.as_deref(),
                                &copy_rules,
                                &redactor_rules,
                            );
                            let scrubbed_safe = outcome
                                .transformed_text
                                .as_deref()
                                .is_some_and(|s| !is_sensitive_content(s, &sensitive_rules));
                            if outcome.move_to_vault || scrubbed_safe {
                                pre_eval_outcome = Some(outcome);
                                allowed_by_rule = true;
                            }
                        }
                    }
                    if !allowed_by_rule {
                        *self.last_format_hash.lock() = fmt_hash;
                        self.record_protected_item();
                        return (None, true);
                    }
                }
            }
        }

        let workspace = fg.as_ref().map(|t| t.workspace.clone());
        let now = chrono::Utc::now().timestamp_millis();

        // 1. Handle text / rich / file-list
        if (!text.trim().is_empty() || !files.is_empty())
            && *self.last_format_hash.lock() != fmt_hash
        {
            // Apply Auto-Purify URL and copy-time rules BEFORE dedupe lookup,
            // writing back to the OS clipboard at most once.
            let mut text = text;
            let mut html = html;
            let mut rtf = rtf;
            let mut text_rewritten = false;
            if let Some(cleaned_url) = url_cleaned_candidate {
                text = cleaned_url;
                html = None;
                rtf = None;
                text_rewritten = true;
            }

            let rule_outcome = if files.is_empty() {
                if let Some(outcome) = pre_eval_outcome.take() {
                    outcome
                } else {
                    let (copy_rules, redactor_rules) = {
                        let s = self.settings.read();
                        (s.copy_rules.clone(), s.redactor_rules.clone())
                    };
                    if !copy_rules.is_empty() {
                        let init_type = classify_content(&text);
                        crate::core::rules::evaluate_copy_rules_with_context(
                            init_type,
                            &text,
                            source_app.as_deref(),
                            source_url.as_deref(),
                            source_window_title.as_deref(),
                            &copy_rules,
                            &redactor_rules,
                        )
                    } else {
                        crate::core::rules::CopyRuleOutcome::default()
                    }
                }
            } else {
                crate::core::rules::CopyRuleOutcome::default()
            };

            if let Some(next_text) = rule_outcome.transformed_text {
                text = next_text;
                html = None;
                rtf = None;
                text_rewritten = true;
            }

            let mut active_seq = seq;
            if text_rewritten {
                if let Ok(new_seq) = write_clipboard_text(&text, None, None) {
                    self.last_self_seq.store(new_seq, Ordering::SeqCst);
                    active_seq = new_seq;
                }
            }

            let otp_clear_secs =
                if files.is_empty() && auto_clear_otp_seconds > 0 && is_verification_code(&text) {
                    auto_clear_otp_seconds
                } else {
                    0
                };
            let clear_secs = otp_clear_secs.max(rule_outcome.auto_clear_seconds);
            if clear_secs > 0 {
                let clear_reason = if otp_clear_secs >= rule_outcome.auto_clear_seconds {
                    "otp"
                } else {
                    "rule"
                };
                self.schedule_clipboard_clear(active_seq, clear_secs, clear_reason);
            }

            *self.last_format_hash.lock() = format_hash(&text, html.as_deref(), rtf.as_deref());

            // Fail closed if a rule asks to move a secret to Vault while Vault crypto key is locked.
            if rule_outcome.move_to_vault
                && self.has_vault_crypto()
                && self.current_vault_cipher().is_none()
            {
                self.record_protected_item();
                return (None, true);
            }

            let mut list = self.history.read().clone();
            let existing_idx = list.iter().position(|item| {
                item.vault == rule_outcome.move_to_vault
                    && item.content == text
                    && item.html == html
                    && item.rtf == rtf
                    && item.files.as_deref().unwrap_or(&[]) == files.as_slice()
            });

            let changed_id = if let Some(idx) = existing_idx {
                let mut existing_arc = list.remove(idx);
                let existing = Arc::make_mut(&mut existing_arc);
                record_item_copy(existing, now);
                if !rule_outcome.add_tags.is_empty() {
                    let mut merged_tags = existing.tags.clone();
                    merged_tags.extend(rule_outcome.add_tags);
                    existing.tags = normalize_tags(&merged_tags);
                }
                if let Some(ws) = rule_outcome.set_workspace {
                    existing.workspace = Some(ws);
                    existing.workspace_manual = true;
                } else if !existing.workspace_manual && workspace.is_some() {
                    existing.workspace = workspace;
                }
                existing.pinned |= rule_outcome.auto_pin;
                existing.favorited |= rule_outcome.auto_favorite;
                existing.vault |= rule_outcome.move_to_vault;
                if source_app.is_some() {
                    existing.source_application = source_app;
                }
                if existing.source_url.is_none() && source_url.is_some() {
                    existing.source_url = source_url;
                }
                if existing.source_window_title.is_none() && source_window_title.is_some() {
                    existing.source_window_title = source_window_title;
                }
                let id = existing.id.clone();
                list.insert(0, existing_arc);
                id
            } else {
                let item_type = if !files.is_empty() {
                    "file-list".to_string()
                } else {
                    classify_content(&text).to_string()
                };
                let (item_workspace, workspace_manual) =
                    if let Some(ws) = rule_outcome.set_workspace {
                        (Some(ws), true)
                    } else {
                        (workspace, false)
                    };
                let new_id = uuid::Uuid::new_v4().to_string();
                let has_html = html.as_ref().is_some_and(|h| !h.is_empty());
                let has_rtf = rtf.as_ref().is_some_and(|r| !r.is_empty());
                list.insert(
                    0,
                    Arc::new(ClipboardItem {
                        id: new_id.clone(),
                        title: None,
                        content: text,
                        html,
                        rtf,
                        has_html,
                        has_rtf,
                        item_type,
                        timestamp: now,
                        pinned: rule_outcome.auto_pin,
                        favorited: rule_outcome.auto_favorite,
                        copy_count: 1,
                        first_timestamp: now,
                        copy_timestamps: vec![now],
                        workspace: item_workspace,
                        workspace_manual,
                        source_application: source_app,
                        source_url,
                        source_window_title,
                        image_path: None,
                        files: if files.is_empty() { None } else { Some(files) },
                        tags: rule_outcome.add_tags,
                        ocr_text: None,
                        trigger_keyword: None,
                        vault: rule_outcome.move_to_vault,
                        ..ClipboardItem::default()
                    }),
                );
                new_id
            };

            let (_, delta) = self.apply_retention_impl(list, Some(&[changed_id]), &[]);
            return (Some(delta), privacy_resumed);
        }

        // 2. Handle image
        if record_images {
            if let Some(png_bytes) = snapshot.image_png {
                if let Ok(saved) = self.images.import_raw_image_bytes(&png_bytes) {
                    let mut last_img = self.last_image_hash.lock();
                    if *last_img == saved.hash {
                        return (None, privacy_resumed);
                    }
                    *last_img = saved.hash.clone();
                    drop(last_img);

                    let content_label = format!("[图片] {}", saved.hash);
                    let mut list = self.history.read().clone();
                    let existing_idx = list.iter().position(|item| {
                        item.item_type == "image" && !item.vault && item.content == content_label
                    });

                    let (changed_id, ocr_job_id): (String, Option<String>) = if let Some(idx) =
                        existing_idx
                    {
                        let mut existing_arc = list.remove(idx);
                        let existing = Arc::make_mut(&mut existing_arc);
                        record_item_copy(existing, now);
                        existing.image_path = Some(saved.path);
                        if !existing.workspace_manual && workspace.is_some() {
                            existing.workspace = workspace;
                        }
                        if source_app.is_some() {
                            existing.source_application = source_app;
                        }
                        if existing.source_url.is_none() && source_url.is_some() {
                            existing.source_url = source_url;
                        }
                        if existing.source_window_title.is_none() && source_window_title.is_some() {
                            existing.source_window_title = source_window_title;
                        }
                        let id = existing.id.clone();
                        let ocr = if existing.ocr_text.is_none() {
                            Some(id.clone())
                        } else {
                            None
                        };
                        list.insert(0, existing_arc);
                        (id, ocr)
                    } else {
                        let new_id = uuid::Uuid::new_v4().to_string();
                        let item = ClipboardItem {
                            id: new_id.clone(),
                            content: content_label,
                            item_type: "image".to_string(),
                            timestamp: now,
                            copy_count: 1,
                            first_timestamp: now,
                            copy_timestamps: vec![now],
                            workspace,
                            source_application: source_app,
                            source_url,
                            source_window_title,
                            image_path: Some(saved.path),
                            ..ClipboardItem::default()
                        };
                        list.insert(0, Arc::new(item));
                        (new_id.clone(), Some(new_id))
                    };
                    let (_, delta) = self.apply_retention_impl(list, Some(&[changed_id]), &[]);
                    if ocr_enabled {
                        if let (Some(id), Some(worker)) =
                            (ocr_job_id, self.ocr_worker.read().clone())
                        {
                            worker.enqueue(id, png_bytes);
                        }
                    }
                    return (Some(delta), privacy_resumed);
                }
            }
        }

        (None, privacy_resumed)
    }

    pub fn copy_item_to_clipboard(
        &self,
        item_id: Option<&str>,
        raw_text: Option<&str>,
        opts: &CopyOptions,
    ) -> Result<(HistoryDelta, Option<ContextPasteNotice>, Option<String>), String> {
        if self.is_full_app_locked() {
            return Err("App is locked".to_string());
        }
        self.touch_activity();
        let settings = self.get_settings();
        if let Some(text) = raw_text {
            let final_text = if !opts.raw_template && has_template_variables(text) {
                let live = self.read_live_clipboard_text(Some(text));
                let active_app = self
                    .foreground
                    .peek_quick_paste_target()
                    .map(|t| t.workspace);
                render_template_with_inputs(
                    text,
                    &live,
                    &settings.redactor_rules,
                    active_app.as_deref(),
                    opts.template_inputs.as_ref(),
                )
                .rendered
            } else {
                text.to_string()
            };
            self.write_raw_text_silent(&final_text)?;
            if let Some(secs) = opts.clear_clipboard_after_seconds.filter(|&s| s > 0) {
                self.schedule_clipboard_clear(
                    self.last_self_seq.load(Ordering::SeqCst),
                    secs,
                    "burn-after-read",
                );
            }
            let total = self.history.read().iter().filter(|i| !i.vault).count();
            return Ok((
                HistoryDelta::upsert(Vec::new(), Vec::new(), total),
                None,
                Some(final_text),
            ));
        }

        let Some(id) = item_id else {
            let total = self.history.read().iter().filter(|i| !i.vault).count();
            return Ok((
                HistoryDelta::upsert(Vec::new(), Vec::new(), total),
                None,
                None,
            ));
        };
        let mut list = self.history.read().clone();
        let Some(idx) = list.iter().position(|i| i.id == id) else {
            let total = list.iter().filter(|i| !i.vault).count();
            return Ok((
                HistoryDelta::upsert(Vec::new(), Vec::new(), total),
                None,
                None,
            ));
        };
        if list[idx].vault && !self.is_vault_accessible() {
            return Err("Vault is locked".to_string());
        }
        let mut item_arc = list.remove(idx);
        let item_is_vault = item_arc.vault;
        let mut hydrated_item = (*item_arc).clone();
        if !opts.plain_text_only && hydrated_item.rich_lazy {
            self.hydrate_item_if_lazy(&mut hydrated_item);
        }

        let target = self.foreground.peek_quick_paste_target();
        let mut base_text = hydrated_item.content.clone();
        let mut template_applied = false;
        if hydrated_item.item_type != "image"
            && !opts.raw_template
            && has_template_variables(&base_text)
        {
            let live = self.read_live_clipboard_text(Some(&base_text));
            let rendered = render_template_with_inputs(
                &base_text,
                &live,
                &settings.redactor_rules,
                target.as_ref().map(|t| t.workspace.as_str()),
                opts.template_inputs.as_ref(),
            );
            base_text = rendered.rendered;
            template_applied = true;
        }

        let should_apply_context = opts
            .apply_context_transform
            .unwrap_or(opts.paste_after_copy && settings.context_paste.enabled);

        let is_en = is_english_language(&settings.language);
        let transformed = if should_apply_context && !opts.plain_text_only {
            transform_for_target(
                &hydrated_item,
                base_text,
                opts.plain_text_only,
                target.as_ref(),
                &settings.context_paste,
                &self.images,
                is_en,
            )
        } else {
            crate::core::context_paste::TransformedPaste {
                text: base_text,
                html: if opts.plain_text_only || template_applied {
                    None
                } else {
                    hydrated_item.html.clone()
                },
                rtf: if opts.plain_text_only || template_applied {
                    None
                } else {
                    hydrated_item.rtf.clone()
                },
                paste_as_image: hydrated_item.item_type == "image" && !opts.plain_text_only,
                applied_rule: None,
            }
        };

        if transformed.paste_as_image {
            if let Some(ref img_path) = hydrated_item.image_path {
                let vc = if item_is_vault {
                    self.current_vault_cipher()
                } else {
                    None
                };
                if let Some(bytes) = self
                    .images
                    .read_image_bytes_for_vault(img_path, vc.as_ref())
                {
                    let seq = write_clipboard_image(&bytes)?;
                    self.last_self_seq.store(seq, Ordering::SeqCst);
                    if let Some(stem) = std::path::Path::new(img_path)
                        .file_stem()
                        .and_then(|s| s.to_str())
                    {
                        *self.last_image_hash.lock() = stem.to_string();
                    }
                }
            }
        } else {
            let wrote_files = if hydrated_item.item_type == "file-list"
                && !opts.plain_text_only
                && transformed.applied_rule.is_none()
            {
                if let Some(ref files) = hydrated_item.files {
                    match write_clipboard_files(files) {
                        Ok(seq) => {
                            self.last_self_seq.store(seq, Ordering::SeqCst);
                            let joined = files.join("\n");
                            *self.last_format_hash.lock() = format_hash(&joined, None, None);
                            true
                        }
                        Err(_) => false,
                    }
                } else {
                    false
                }
            } else {
                false
            };
            if !wrote_files {
                let html = if template_applied {
                    None
                } else {
                    transformed.html.as_deref()
                };
                let rtf = if template_applied {
                    None
                } else {
                    transformed.rtf.as_deref()
                };
                let seq = write_clipboard_text(&transformed.text, html, rtf)?;
                self.last_self_seq.store(seq, Ordering::SeqCst);
                *self.last_format_hash.lock() = format_hash(&transformed.text, html, rtf);
            }
        }

        let notice = transformed
            .applied_rule
            .map(|rule_label| ContextPasteNotice {
                target_app: target
                    .as_ref()
                    .map(|t| t.workspace.clone())
                    .unwrap_or_default(),
                rule_label,
            });

        if let Some(secs) = opts.clear_clipboard_after_seconds.filter(|&s| s > 0) {
            self.schedule_clipboard_clear(
                self.last_self_seq.load(Ordering::SeqCst),
                secs,
                "burn-after-read",
            );
        }
        let typing_text = if transformed.paste_as_image {
            None
        } else {
            Some(transformed.text.clone())
        };
        let now = chrono::Utc::now().timestamp_millis();
        let item_mut = Arc::make_mut(&mut item_arc);
        record_item_copy(item_mut, now);
        let changed_id = item_mut.id.clone();
        list.insert(0, item_arc);
        let (_, delta) = self.apply_retention_impl(list, Some(&[changed_id]), &[]);
        Ok((delta, notice, typing_text))
    }
}
