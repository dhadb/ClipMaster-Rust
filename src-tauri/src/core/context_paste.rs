use crate::core::image_pipeline::ImagePipeline;
use crate::core::transforms::{clean_pdf_and_web_text, normalize_fullwidth_for_code};
use crate::models::{ClipboardItem, ContextPasteSettings};
use crate::win32::foreground::ForegroundTarget;
use chrono::Local;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetAppProfile {
    ChatOrPlainText,
    IdeOrTerminal,
    MarkdownEditor,
    Browser,
    OfficeRichText,
    General,
}

pub fn classify_target_app(app_key: &str) -> TargetAppProfile {
    let key = app_key.trim().to_ascii_lowercase();
    if matches!(
        key.as_str(),
        "wechat"
            | "weixin"
            | "qq"
            | "feishu"
            | "lark"
            | "dingtalk"
            | "slack"
            | "discord"
            | "telegram"
            | "wxwork"
            | "teams"
            | "ms-teams"
            | "notepad"
            | "notepad++"
    ) {
        return TargetAppProfile::ChatOrPlainText;
    }

    if matches!(
        key.as_str(),
        "code"
            | "cursor"
            | "windsurf"
            | "devenv"
            | "idea64"
            | "rustrover64"
            | "pycharm64"
            | "webstorm64"
            | "goland64"
            | "clion64"
            | "sublime_text"
            | "zed"
            | "fleet"
            | "windowsterminal"
            | "wt"
            | "powershell"
            | "pwsh"
            | "cmd"
            | "alacritty"
            | "wezterm-gui"
            | "mintty"
            | "conemu64"
            | "hyper"
    ) {
        return TargetAppProfile::IdeOrTerminal;
    }

    if matches!(
        key.as_str(),
        "obsidian" | "typora" | "logseq" | "marktext" | "zettlr" | "joplin" | "notion"
    ) {
        return TargetAppProfile::MarkdownEditor;
    }

    if matches!(
        key.as_str(),
        "chrome" | "msedge" | "firefox" | "arc" | "brave" | "vivaldi" | "opera"
    ) {
        return TargetAppProfile::Browser;
    }

    if matches!(
        key.as_str(),
        "winword" | "excel" | "powerpnt" | "wps" | "onenote"
    ) {
        return TargetAppProfile::OfficeRichText;
    }

    TargetAppProfile::General
}

#[derive(Debug, Clone)]
pub struct TransformedPaste {
    pub text: String,
    pub html: Option<String>,
    pub rtf: Option<String>,
    pub paste_as_image: bool,
    pub applied_rule: Option<String>,
}

fn transform_windows_path(raw: &str, mode: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || mode == "off" {
        return None;
    }
    let unquoted = trimmed.trim_matches('"');
    let looks_like_win_path = (unquoted.len() >= 3
        && unquoted.as_bytes()[0].is_ascii_alphabetic()
        && unquoted.as_bytes()[1] == b':'
        && (unquoted.as_bytes()[2] == b'\\' || unquoted.as_bytes()[2] == b'/'))
        || unquoted.starts_with("\\\\");

    if !looks_like_win_path {
        return None;
    }

    let next = match mode {
        "forward-slash" => unquoted.replace('\\', "/"),
        "quoted" => format!("\"{unquoted}\""),
        "forward-slash-quoted" => format!("\"{}\"", unquoted.replace('\\', "/")),
        _ => return None,
    };
    if next != trimmed {
        Some(next)
    } else {
        None
    }
}

fn looks_like_messy_pdf_or_fullwidth(text: &str) -> bool {
    let has_fullwidth = text.chars().any(|c| {
        matches!(
            c,
            '，' | '。'
                | '：'
                | '；'
                | '（'
                | '）'
                | '【'
                | '】'
                | '“'
                | '”'
                | '\u{3000}'
                | '\u{FF01}'..='\u{FF5E}'
        )
    });
    let has_soft_breaks = text.contains("-\n")
        || (text.lines().count() >= 3 && !text.contains('\t') && !text.contains('{'));
    has_fullwidth || has_soft_breaks
}

fn save_markdown_asset_image(
    item: &ClipboardItem,
    settings: &ContextPasteSettings,
    images: &ImagePipeline,
) -> Option<String> {
    let img_path = item.image_path.as_deref()?;
    let png_bytes = images.read_image_bytes(img_path)?;
    let dir = PathBuf::from(settings.markdown_assets_dir.trim());
    std::fs::create_dir_all(&dir).ok()?;

    let stem = std::path::Path::new(img_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("img");
    let short_hash: String = stem.chars().take(8).collect();
    let stamp = Local::now().format("%Y%m%d-%H%M%S");
    let file_name = format!("clip-{stamp}-{short_hash}.png");
    let dest = dir.join(&file_name);
    if !dest.exists() {
        std::fs::write(&dest, &png_bytes).ok()?;
    }

    let prefix = settings.markdown_link_prefix.trim();
    let link = if prefix.is_empty() {
        dest.to_string_lossy().replace('\\', "/")
    } else if prefix.ends_with('/') || prefix.ends_with('\\') {
        format!("{}{}", prefix.replace('\\', "/"), file_name)
    } else {
        format!("{}/{}", prefix.replace('\\', "/"), file_name)
    };
    Some(format!("![img]({link})"))
}

pub fn resolve_paste_method(
    target: Option<&ForegroundTarget>,
    settings: &ContextPasteSettings,
) -> String {
    if let Some(fg) = target {
        let app_key = fg.application_key.to_lowercase();
        for rule in &settings.app_paste_rules {
            if !rule.enabled {
                continue;
            }
            let pat = rule.app_pattern.trim().to_lowercase();
            if !pat.is_empty() && (app_key == pat || app_key.contains(&pat)) {
                return rule.paste_method.clone();
            }
        }
    }
    "ctrl-v".to_string()
}

pub fn transform_for_target(
    item: &ClipboardItem,
    base_text: String,
    plain_text_only: bool,
    target: Option<&ForegroundTarget>,
    settings: &ContextPasteSettings,
    images: &ImagePipeline,
    is_en: bool,
) -> TransformedPaste {
    let default_html = if plain_text_only {
        None
    } else {
        item.html.clone()
    };
    let default_rtf = if plain_text_only {
        None
    } else {
        item.rtf.clone()
    };

    if !settings.enabled {
        return TransformedPaste {
            text: base_text,
            html: default_html,
            rtf: default_rtf,
            paste_as_image: item.item_type == "image" && !plain_text_only,
            applied_rule: None,
        };
    }

    let Some(fg) = target else {
        return TransformedPaste {
            text: base_text,
            html: default_html,
            rtf: default_rtf,
            paste_as_image: item.item_type == "image" && !plain_text_only,
            applied_rule: None,
        };
    };

    // Custom per-app context paste rules take precedence over built-in profiles.
    let app_key = fg.application_key.to_lowercase();
    for rule in &settings.custom_rules {
        if !rule.enabled {
            continue;
        }
        let pat = rule.app_pattern.trim().to_lowercase();
        if pat.is_empty() || !(app_key == pat || app_key.contains(&pat)) {
            continue;
        }
        if item.item_type == "image" && !plain_text_only {
            return TransformedPaste {
                text: base_text,
                html: None,
                rtf: None,
                paste_as_image: true,
                applied_rule: None,
            };
        }
        let mut next_text = base_text;
        let mut html = default_html;
        let mut rtf = default_rtf;
        let mut actions = Vec::new();
        if rule.strip_rich && (html.is_some() || rtf.is_some()) {
            html = None;
            rtf = None;
            actions.push(if is_en { "plain" } else { "去格式" });
        }
        if (item.item_type == "file-path" || item.item_type == "file-list")
            && rule.ide_path_mode != "off"
        {
            let converted: Vec<String> = next_text
                .lines()
                .map(|l| {
                    transform_windows_path(l, &rule.ide_path_mode).unwrap_or_else(|| l.to_string())
                })
                .collect();
            let joined = converted.join("\n");
            if joined != next_text {
                next_text = joined;
                actions.push(if is_en { "path" } else { "路径转换" });
            }
        }
        if rule.clean_pdf && (item.item_type == "text" || item.item_type == "long-text") {
            let cleaned = normalize_fullwidth_for_code(&clean_pdf_and_web_text(&next_text));
            if cleaned != next_text {
                next_text = cleaned;
                actions.push(if is_en { "clean" } else { "清洗排版" });
            }
        }
        return TransformedPaste {
            text: next_text,
            html,
            rtf,
            paste_as_image: false,
            applied_rule: if actions.is_empty() {
                None
            } else {
                Some(format!("{} ({})", rule.name, actions.join(" + ")))
            },
        };
    }

    let profile = classify_target_app(&fg.application_key);

    match profile {
        TargetAppProfile::ChatOrPlainText => {
            if item.item_type == "image" && !plain_text_only {
                return TransformedPaste {
                    text: base_text,
                    html: None,
                    rtf: None,
                    paste_as_image: true,
                    applied_rule: None,
                };
            }
            let had_rich =
                settings.strip_rich_in_chat && (item.html.is_some() || item.rtf.is_some());
            TransformedPaste {
                text: base_text,
                html: if settings.strip_rich_in_chat {
                    None
                } else {
                    default_html
                },
                rtf: if settings.strip_rich_in_chat {
                    None
                } else {
                    default_rtf
                },
                paste_as_image: false,
                applied_rule: if had_rich {
                    Some(if is_en {
                        format!(
                            "Stripped rich formatting and pasted plain text to {}",
                            fg.workspace
                        )
                    } else {
                        format!("已自动剥离网页格式并纯文本粘贴到 {}", fg.workspace)
                    })
                } else {
                    None
                },
            }
        }
        TargetAppProfile::IdeOrTerminal => {
            if item.item_type == "image" && !plain_text_only {
                return TransformedPaste {
                    text: base_text,
                    html: None,
                    rtf: None,
                    paste_as_image: true,
                    applied_rule: None,
                };
            }

            // 1. Windows path conversion (single path or multi-file list)
            if settings.ide_path_mode != "off"
                && (item.item_type == "file-path" || item.item_type == "file-list")
            {
                let lines: Vec<String> = base_text
                    .lines()
                    .map(|l| {
                        transform_windows_path(l, &settings.ide_path_mode)
                            .unwrap_or_else(|| l.to_string())
                    })
                    .collect();
                let transformed = lines.join("\n");
                if transformed != base_text {
                    let rule_desc = match (settings.ide_path_mode.as_str(), is_en) {
                        ("forward-slash", true) => "Converted path separators to /",
                        ("forward-slash", false) => "路径已自动转为正斜杠 /",
                        ("quoted", true) => "Wrapped path in double quotes",
                        ("quoted", false) => "路径已自动加双引号",
                        (_, true) => "Converted path to / and quoted",
                        (_, false) => "路径已转为 / 并加双引号",
                    };
                    return TransformedPaste {
                        text: transformed,
                        html: None,
                        rtf: None,
                        paste_as_image: false,
                        applied_rule: Some(if is_en {
                            format!("{rule_desc} ({})", fg.workspace)
                        } else {
                            format!("{rule_desc}（{}）", fg.workspace)
                        }),
                    };
                }
            }

            // 2. Clean PDF line breaks & full-width symbols for messy prose pasted into IDE/Terminal
            if settings.clean_pdf_in_ide
                && matches!(item.item_type.as_str(), "text" | "long-text")
                && looks_like_messy_pdf_or_fullwidth(&base_text)
            {
                let cleaned = normalize_fullwidth_for_code(&clean_pdf_and_web_text(&base_text));
                if cleaned != base_text {
                    return TransformedPaste {
                        text: cleaned,
                        html: None,
                        rtf: None,
                        paste_as_image: false,
                        applied_rule: Some(if is_en {
                            format!(
                                "Reflowed line breaks and normalized punctuation for {}",
                                fg.workspace
                            )
                        } else {
                            format!("已清理断行与全角符号后粘贴到 {}", fg.workspace)
                        }),
                    };
                }
            }

            TransformedPaste {
                text: base_text,
                html: None,
                rtf: None,
                paste_as_image: false,
                applied_rule: if item.html.is_some() || item.rtf.is_some() {
                    Some(if is_en {
                        format!("Pasted as plain text to {}", fg.workspace)
                    } else {
                        format!("已以纯文本粘贴到 {}", fg.workspace)
                    })
                } else {
                    None
                },
            }
        }
        TargetAppProfile::MarkdownEditor => {
            if item.item_type == "image" && settings.markdown_image_enabled && !plain_text_only {
                if let Some(md_img) = save_markdown_asset_image(item, settings, images) {
                    return TransformedPaste {
                        text: md_img,
                        html: None,
                        rtf: None,
                        paste_as_image: false,
                        applied_rule: Some(if is_en {
                            format!(
                                "Saved image to assets folder and pasted Markdown link ({})",
                                fg.workspace
                            )
                        } else {
                            format!(
                                "已保存图片至素材目录并贴出 Markdown 引用（{}）",
                                fg.workspace
                            )
                        }),
                    };
                }
            }
            TransformedPaste {
                text: base_text,
                html: None,
                rtf: None,
                paste_as_image: item.item_type == "image" && !plain_text_only,
                applied_rule: None,
            }
        }
        TargetAppProfile::OfficeRichText
        | TargetAppProfile::Browser
        | TargetAppProfile::General => TransformedPaste {
            text: base_text,
            html: default_html,
            rtf: default_rtf,
            paste_as_image: item.item_type == "image" && !plain_text_only,
            applied_rule: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::crypto::AppCipher;

    fn dummy_item(item_type: &str, content: &str, html: Option<&str>) -> ClipboardItem {
        ClipboardItem {
            id: "1".to_string(),
            title: None,
            content: content.to_string(),
            html: html.map(String::from),
            rtf: None,
            has_html: html.is_some(),
            has_rtf: false,
            item_type: item_type.to_string(),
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

    fn dummy_target(app_key: &str, workspace: &str) -> ForegroundTarget {
        ForegroundTarget {
            hwnd: "1".to_string(),
            process_id: 99,
            process_name: app_key.to_string(),
            application_key: app_key.to_string(),
            workspace: workspace.to_string(),
            captured_at: 1,
            is_elevated: false,
            window_title: None,
        }
    }

    #[test]
    fn strips_rich_text_for_wechat_and_converts_paths_for_vscode() {
        let dir = std::env::temp_dir().join(format!("cm-ctx-test-{}", uuid::Uuid::new_v4()));
        let images = ImagePipeline::new(dir.clone(), AppCipher::from_raw_key([1u8; 32])).unwrap();
        let settings = ContextPasteSettings::default();

        let rich = dummy_item("text", "hello", Some("<b>hello</b>"));
        let wechat = dummy_target("wechat", "WeChat");
        let res = transform_for_target(
            &rich,
            "hello".to_string(),
            false,
            Some(&wechat),
            &settings,
            &images,
            false,
        );
        assert!(res.html.is_none());
        assert!(res.applied_rule.is_some());

        let res_en = transform_for_target(
            &rich,
            "hello".to_string(),
            false,
            Some(&wechat),
            &settings,
            &images,
            true,
        );
        assert!(res_en
            .applied_rule
            .as_deref()
            .unwrap()
            .contains("Stripped rich formatting"));

        let path_item = dummy_item("file-path", r"C:\Users\Dev\my app\main.rs", None);
        let vscode = dummy_target("code", "VS Code");
        let res2 = transform_for_target(
            &path_item,
            path_item.content.clone(),
            false,
            Some(&vscode),
            &settings,
            &images,
            false,
        );
        assert_eq!(res2.text, "C:/Users/Dev/my app/main.rs");
        assert!(res2.applied_rule.is_some());

        let mut quoted_cfg = settings.clone();
        quoted_cfg.ide_path_mode = "forward-slash-quoted".to_string();
        let res3 = transform_for_target(
            &path_item,
            path_item.content.clone(),
            false,
            Some(&vscode),
            &quoted_cfg,
            &images,
            false,
        );
        assert_eq!(res3.text, "\"C:/Users/Dev/my app/main.rs\"");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_markdown_image_asset_for_obsidian() {
        let dir = std::env::temp_dir().join(format!("cm-md-test-{}", uuid::Uuid::new_v4()));
        let assets_dir = dir.join("md_assets");
        let images =
            ImagePipeline::new(dir.join("cache"), AppCipher::from_raw_key([2u8; 32])).unwrap();

        // Generate a tiny valid 2x2 PNG in memory
        let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let saved = images.import_raw_image_bytes(&png).unwrap();

        let mut item = dummy_item("image", "[图片]", None);
        item.image_path = Some(saved.path);

        let settings = ContextPasteSettings {
            markdown_assets_dir: assets_dir.to_string_lossy().into_owned(),
            markdown_link_prefix: "assets/".to_string(),
            ..Default::default()
        };

        let obsidian = dummy_target("obsidian", "Obsidian");
        let res = transform_for_target(
            &item,
            item.content.clone(),
            false,
            Some(&obsidian),
            &settings,
            &images,
            false,
        );
        assert!(!res.paste_as_image);
        assert!(res.text.starts_with("![img](assets/clip-"));
        assert!(res.text.ends_with(".png)"));
        assert!(std::fs::read_dir(&assets_dir).unwrap().count() == 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolves_custom_app_paste_methods_and_context_rules() {
        use crate::models::{AppPasteRule, CustomContextRule};

        let dir = std::env::temp_dir().join(format!("cm-custom-ctx-{}", uuid::Uuid::new_v4()));
        let images = ImagePipeline::new(dir.clone(), AppCipher::from_raw_key([4u8; 32])).unwrap();

        let settings = ContextPasteSettings {
            app_paste_rules: vec![AppPasteRule {
                id: "r1".to_string(),
                app_pattern: "mintty".to_string(),
                paste_method: "shift-insert".to_string(),
                enabled: true,
            }],
            custom_rules: vec![CustomContextRule {
                id: "c1".to_string(),
                name: "MyTerm".to_string(),
                app_pattern: "myterm".to_string(),
                strip_rich: true,
                clean_pdf: false,
                ide_path_mode: "forward-slash-quoted".to_string(),
                enabled: true,
            }],
            ..Default::default()
        };

        let mintty = dummy_target("mintty", "Mintty");
        assert_eq!(
            resolve_paste_method(Some(&mintty), &settings),
            "shift-insert"
        );
        let chrome = dummy_target("chrome", "Chrome");
        assert_eq!(resolve_paste_method(Some(&chrome), &settings), "ctrl-v");

        let myterm = dummy_target("myterm", "MyTerm");
        let item = dummy_item("file-path", r"C:\Work\demo.txt", Some("<b>x</b>"));
        let res = transform_for_target(
            &item,
            item.content.clone(),
            false,
            Some(&myterm),
            &settings,
            &images,
            true,
        );
        assert!(res.html.is_none());
        assert_eq!(res.text, "\"C:/Work/demo.txt\"");
        assert!(res.applied_rule.is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
