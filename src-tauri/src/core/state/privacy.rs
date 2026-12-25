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
}
