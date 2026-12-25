use super::datetime::{
    format_timestamp_iso, format_timestamp_local, parse_datetime_to_unix, parse_unix_timestamp,
};
use super::decode::{decode_jwt_localized, try_decode_base64_utf8};
use super::json_codegen::{json_to_rust_struct, json_to_typescript, json_to_yaml};
use super::text_format::{clean_pdf_and_web_text, is_han, pangu_spacing, strip_blank_lines};
use super::url::{clean_tracking_url, url_decode, url_encode};
use crate::core::redactor::{redact_text, redact_text_localized};
use crate::core::template::{has_template_variables, render_template};
use crate::models::{ClipboardItem, RedactorRules, SmartActionPreview};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::Value;

fn truncate_preview(s: &str, max_chars: usize) -> String {
    let single = s.replace('\r', "");
    let count = single.chars().count();
    if count <= max_chars {
        single
    } else {
        let head: String = single.chars().take(max_chars).collect();
        format!("{head}…")
    }
}

pub fn detect_smart_actions(
    item: Option<&ClipboardItem>,
    raw_text: &str,
    redactor_rules: &RedactorRules,
    live_clipboard: &str,
    active_app: Option<&str>,
    is_en: bool,
) -> Vec<SmartActionPreview> {
    let mut actions = Vec::new();
    let trimmed = raw_text.trim();
    let pick = |zh: &'static str, en: &'static str| if is_en { en } else { zh }.to_string();

    // 0. Image OCR action
    if let Some(it) = item {
        if it.item_type == "image" {
            if let Some(ref ocr) = it.ocr_text {
                if !ocr.trim().is_empty() {
                    let count = ocr.chars().count();
                    actions.push(SmartActionPreview {
                        id: "ocr_copy_text".to_string(),
                        category: "OCR".to_string(),
                        title: pick("一键复制图中文字", "Copy text from image"),
                        subtitle: if is_en {
                            format!("{count} characters extracted offline")
                        } else {
                            format!("已离线提取 {count} 个字符")
                        },
                        preview: truncate_preview(ocr, 260),
                        badge: Some("OCR".to_string()),
                    });
                }
            }
            return actions;
        }
    }

    if trimmed.is_empty() {
        return actions;
    }

    // 1. Dynamic template variables
    if has_template_variables(raw_text) {
        let rendered = render_template(raw_text, live_clipboard, redactor_rules, active_app);
        actions.push(SmartActionPreview {
            id: "template_render".to_string(),
            category: pick("模板", "Template"),
            title: pick("渲染动态模板并贴出", "Render dynamic template"),
            subtitle: if is_en {
                format!("Variables: {}", rendered.variables.join(", "))
            } else {
                format!("变量：{}", rendered.variables.join(", "))
            },
            preview: truncate_preview(&rendered.rendered, 280),
            badge: Some("Prompt".to_string()),
        });
    }

    // 2. Privacy Redactor preview (when sensitive entities exist)
    let red = redact_text(raw_text, redactor_rules);
    if red.total_redactions > 0 {
        let n = red.total_redactions;
        actions.push(SmartActionPreview {
            id: "redact_copy".to_string(),
            category: pick("脱敏", "Redact"),
            title: pick(
                "一键脱敏复制（发给 AI / 同事）",
                "Copy redacted (safe to share)",
            ),
            subtitle: if is_en {
                format!("Replaces {n} sensitive item(s)")
            } else {
                format!("自动替换 {n} 处敏感信息")
            },
            preview: truncate_preview(&red.redacted, 280),
            badge: Some(if is_en {
                format!("{n} found")
            } else {
                format!("{n} 处敏感")
            }),
        });
    }

    // 3. Timestamp <-> Date
    if let Some((val, is_ms)) = parse_unix_timestamp(trimmed) {
        if let Some(local) = format_timestamp_local(val, is_ms) {
            actions.push(SmartActionPreview {
                id: "ts_to_local".to_string(),
                category: pick("时间", "Time"),
                title: if is_en {
                    format!("To local time: {local}")
                } else {
                    format!("转为本地时间：{local}")
                },
                subtitle: if is_ms {
                    pick("13 位毫秒时间戳", "13-digit ms timestamp")
                } else {
                    pick("10 位秒级时间戳", "10-digit sec timestamp")
                },
                preview: local,
                badge: Some(pick("时间戳", "Epoch")),
            });
        }
        if let Some(iso) = format_timestamp_iso(val, is_ms) {
            actions.push(SmartActionPreview {
                id: "ts_to_iso".to_string(),
                category: pick("时间", "Time"),
                title: pick("转为 ISO 8601 (UTC)", "To ISO 8601 (UTC)"),
                subtitle: pick("标准 RFC3339 时间格式", "Standard RFC3339 format"),
                preview: iso,
                badge: Some("ISO".to_string()),
            });
        }
    } else if let Some((sec, ms)) = parse_datetime_to_unix(trimmed) {
        actions.push(SmartActionPreview {
            id: "date_to_ts_sec".to_string(),
            category: pick("时间", "Time"),
            title: if is_en {
                format!("To Unix seconds: {sec}")
            } else {
                format!("转为 Unix 秒级时间戳：{sec}")
            },
            subtitle: pick("10 位 Unix Epoch 秒", "10-digit Unix Epoch seconds"),
            preview: sec.to_string(),
            badge: Some("Unix".to_string()),
        });
        actions.push(SmartActionPreview {
            id: "date_to_ts_ms".to_string(),
            category: pick("时间", "Time"),
            title: if is_en {
                format!("To Unix milliseconds: {ms}")
            } else {
                format!("转为 Unix 毫秒时间戳：{ms}")
            },
            subtitle: pick("13 位 Unix Epoch 毫秒", "13-digit Unix Epoch ms"),
            preview: ms.to_string(),
            badge: Some("ms".to_string()),
        });
    }

    // 4. JWT auto-decode
    if let Some(jwt) = decode_jwt_localized(trimmed, is_en) {
        actions.push(SmartActionPreview {
            id: "jwt_decode_payload".to_string(),
            category: pick("解码", "Decode"),
            title: pick("解码 JWT Payload", "Decode JWT Payload"),
            subtitle: jwt.summary.clone(),
            preview: truncate_preview(&jwt.payload_pretty, 320),
            badge: Some("JWT".to_string()),
        });
        actions.push(SmartActionPreview {
            id: "jwt_decode_full".to_string(),
            category: pick("解码", "Decode"),
            title: pick(
                "复制完整 JWT Header + Payload",
                "Copy full JWT Header + Payload",
            ),
            subtitle: pick("含过期状态与签名头", "Includes expiry status and header"),
            preview: truncate_preview(&jwt.full_report, 320),
            badge: None,
        });
    }

    // 5. JSON transforms
    if (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
    {
        if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
            if let Ok(ts) = json_to_typescript(trimmed) {
                actions.push(SmartActionPreview {
                    id: "json_to_ts".to_string(),
                    category: "JSON".to_string(),
                    title: "JSON → TypeScript Interface".to_string(),
                    subtitle: pick(
                        "自动推导嵌套接口与数组类型",
                        "Infers nested interfaces and arrays",
                    ),
                    preview: truncate_preview(&ts, 320),
                    badge: Some("TS".to_string()),
                });
            }
            if let Ok(rs) = json_to_rust_struct(trimmed) {
                actions.push(SmartActionPreview {
                    id: "json_to_rust".to_string(),
                    category: "JSON".to_string(),
                    title: "JSON → Rust Struct (serde)".to_string(),
                    subtitle: pick(
                        "自动转 snake_case 并附 serde(rename)",
                        "Converts to snake_case with serde(rename)",
                    ),
                    preview: truncate_preview(&rs, 320),
                    badge: Some("Rust".to_string()),
                });
            }
            if let Ok(yml) = json_to_yaml(trimmed) {
                actions.push(SmartActionPreview {
                    id: "json_to_yaml".to_string(),
                    category: "JSON".to_string(),
                    title: "JSON → YAML".to_string(),
                    subtitle: pick("规范 2 空格缩进 YAML", "2-space indented YAML"),
                    preview: truncate_preview(&yml, 320),
                    badge: Some("YAML".to_string()),
                });
            }
            if let Ok(pretty) = serde_json::to_string_pretty(&parsed) {
                actions.push(SmartActionPreview {
                    id: "json_pretty".to_string(),
                    category: "JSON".to_string(),
                    title: pick("格式化 JSON（2 空格缩进）", "Format JSON (2-space indent)"),
                    subtitle: pick("美化可读性", "Pretty print"),
                    preview: truncate_preview(&pretty, 280),
                    badge: None,
                });
            }
            if let Ok(min) = serde_json::to_string(&parsed) {
                actions.push(SmartActionPreview {
                    id: "json_minify".to_string(),
                    category: "JSON".to_string(),
                    title: pick("压缩 JSON（单行紧凑）", "Minify JSON (single line)"),
                    subtitle: if is_en {
                        format!("{} bytes minified", min.len())
                    } else {
                        format!("压缩后 {} 字节", min.len())
                    },
                    preview: truncate_preview(&min, 240),
                    badge: None,
                });
            }
        }
    }

    // 6. URL tracking stripper & URL decode/encode
    if let Some(cleaned) = clean_tracking_url(trimmed) {
        actions.push(SmartActionPreview {
            id: "url_clean".to_string(),
            category: pick("链接", "Link"),
            title: pick(
                "净化链接（去除 utm/spm/vd_source 等追踪参数）",
                "Clean URL (strip utm/spm/tracking params)",
            ),
            subtitle: pick("保留核心路径与业务参数", "Preserves path and query params"),
            preview: truncate_preview(&cleaned, 240),
            badge: Some(pick("净化", "Clean")),
        });
    }
    if let Some(decoded) = url_decode(trimmed) {
        actions.push(SmartActionPreview {
            id: "url_decode".to_string(),
            category: pick("解码", "Decode"),
            title: pick("URL 解码 (Percent-Decode)", "URL Decode (Percent-Decode)"),
            subtitle: pick("还原中文与特殊字符", "Restore UTF-8 and special characters"),
            preview: truncate_preview(&decoded, 240),
            badge: Some("URL".to_string()),
        });
    }

    // 7. Base64 auto-decode
    if let Some(decoded) = try_decode_base64_utf8(trimmed) {
        actions.push(SmartActionPreview {
            id: "base64_decode".to_string(),
            category: pick("解码", "Decode"),
            title: pick("Base64 解码", "Base64 Decode"),
            subtitle: pick("已识别为有效 Base64 文本", "Valid UTF-8 Base64 detected"),
            preview: truncate_preview(&decoded, 260),
            badge: Some("Base64".to_string()),
        });
    }

    // 8. Windows File Path helpers
    if item.map(|i| i.item_type == "file-path").unwrap_or(false)
        || (trimmed.len() >= 3 && trimmed.as_bytes()[1] == b':' && trimmed.contains('\\'))
    {
        let posix = trimmed.replace('\\', "/");
        actions.push(SmartActionPreview {
            id: "path_posix".to_string(),
            category: pick("路径", "Path"),
            title: pick(
                "Windows 路径转为正斜杠 (/)",
                "Convert path to forward slashes (/)",
            ),
            subtitle: pick(
                "适用于 Git Bash / WSL / 代码配置",
                "Useful for Git Bash / WSL / configs",
            ),
            preview: posix,
            badge: Some("Path".to_string()),
        });
        let quoted = format!("\"{}\"", trimmed.trim_matches('"'));
        actions.push(SmartActionPreview {
            id: "path_quote".to_string(),
            category: pick("路径", "Path"),
            title: pick("路径加双引号", "Wrap path in double quotes"),
            subtitle: pick("防止终端空格路径截断", "Prevents splitting on spaces"),
            preview: quoted,
            badge: None,
        });
    }

    // 9. PDF / Messy text cleanup + Pangu spacing
    let has_newlines = raw_text.contains('\n');
    let has_cjk = raw_text.chars().any(is_han);
    let has_ascii_an = raw_text.chars().any(|c| c.is_ascii_alphanumeric());
    if has_newlines || (has_cjk && has_ascii_an) {
        let cleaned_pdf = clean_pdf_and_web_text(raw_text);
        if cleaned_pdf != raw_text {
            actions.push(SmartActionPreview {
                id: "clean_pdf_text".to_string(),
                category: pick("排版", "Format"),
                title: pick(
                    "去除多余换行 + 中英文自动加空格",
                    "Reflow line breaks + CJK/Latin spacing",
                ),
                subtitle: pick(
                    "一键整理 PDF / 网页复制的乱排版文本",
                    "Clean messy wraps from PDFs and web pages",
                ),
                preview: truncate_preview(&cleaned_pdf, 260),
                badge: Some(pick("排版", "Format")),
            });
        }
    }
    if has_cjk && has_ascii_an {
        let spaced = pangu_spacing(raw_text);
        if spaced != raw_text {
            actions.push(SmartActionPreview {
                id: "pangu_spacing".to_string(),
                category: pick("排版", "Format"),
                title: pick(
                    "盘古之白（仅在中英文间加空格）",
                    "Pangu spacing (CJK / Latin gaps)",
                ),
                subtitle: pick("保留原有段落与换行结构", "Preserves existing line breaks"),
                preview: truncate_preview(&spaced, 260),
                badge: None,
            });
        }
    }
    if has_newlines {
        let no_blank = strip_blank_lines(raw_text);
        if no_blank != raw_text {
            actions.push(SmartActionPreview {
                id: "strip_blank_lines".to_string(),
                category: pick("排版", "Format"),
                title: pick("去除空行与行尾空格", "Strip blank lines & trailing spaces"),
                subtitle: pick("紧凑化多行文本", "Compact multi-line text"),
                preview: truncate_preview(&no_blank, 240),
                badge: None,
            });
        }
    }

    // 10. Secondary universal encoders
    if trimmed.len() <= 8192 {
        actions.push(SmartActionPreview {
            id: "base64_encode".to_string(),
            category: pick("编码", "Encode"),
            title: pick("Base64 编码", "Base64 Encode"),
            subtitle: pick("将当前文本编码为 Base64", "Encode current text as Base64"),
            preview: truncate_preview(&STANDARD.encode(raw_text.as_bytes()), 180),
            badge: None,
        });
        if trimmed.len() <= 2048 && !trimmed.contains('\n') {
            actions.push(SmartActionPreview {
                id: "url_encode".to_string(),
                category: pick("编码", "Encode"),
                title: pick("URL 编码 (Percent-Encode)", "URL Encode (Percent-Encode)"),
                subtitle: pick("编码为安全查询参数", "Encode for safe query strings"),
                preview: truncate_preview(&url_encode(trimmed), 180),
                badge: None,
            });
        }
    }

    actions
}

pub fn execute_smart_action(
    item: Option<&ClipboardItem>,
    raw_text: &str,
    action_id: &str,
    redactor_rules: &RedactorRules,
    live_clipboard: &str,
    active_app: Option<&str>,
    is_en: bool,
) -> Result<(String, String), String> {
    let trimmed = raw_text.trim();
    let pick = |zh: &'static str, en: &'static str| if is_en { en } else { zh }.to_string();
    match action_id {
        "ocr_copy_text" => {
            let text = item
                .and_then(|i| i.ocr_text.clone())
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| pick("当前图片暂无 OCR 文字", "No OCR text for this image"))?;
            Ok((pick("已复制图中文字", "Copied OCR text"), text))
        }
        "template_render" => {
            let r = render_template(raw_text, live_clipboard, redactor_rules, active_app);
            Ok((pick("已渲染动态模板", "Rendered template"), r.rendered))
        }
        "redact_copy" => {
            let r = redact_text_localized(raw_text, redactor_rules, is_en);
            let msg = if is_en {
                format!("Redacted {} sensitive item(s)", r.total_redactions)
            } else {
                format!("已脱敏 {} 处敏感信息", r.total_redactions)
            };
            Ok((msg, r.redacted))
        }
        "ts_to_local" => {
            let (v, is_ms) = parse_unix_timestamp(trimmed)
                .ok_or_else(|| pick("不是有效的时间戳", "Invalid Unix timestamp"))?;
            let out = format_timestamp_local(v, is_ms)
                .ok_or_else(|| pick("时间戳超出范围", "Timestamp out of range"))?;
            Ok((pick("已转为本地时间", "Converted to local time"), out))
        }
        "ts_to_iso" => {
            let (v, is_ms) = parse_unix_timestamp(trimmed)
                .ok_or_else(|| pick("不是有效的时间戳", "Invalid Unix timestamp"))?;
            let out = format_timestamp_iso(v, is_ms)
                .ok_or_else(|| pick("时间戳超出范围", "Timestamp out of range"))?;
            Ok((pick("已转为 ISO 8601", "Converted to ISO 8601"), out))
        }
        "date_to_ts_sec" => {
            let (sec, _) = parse_datetime_to_unix(trimmed)
                .ok_or_else(|| pick("无法解析日期时间", "Could not parse date/time"))?;
            Ok((
                pick("已转为秒级时间戳", "Converted to Unix seconds"),
                sec.to_string(),
            ))
        }
        "date_to_ts_ms" => {
            let (_, ms) = parse_datetime_to_unix(trimmed)
                .ok_or_else(|| pick("无法解析日期时间", "Could not parse date/time"))?;
            Ok((
                pick("已转为毫秒时间戳", "Converted to Unix ms"),
                ms.to_string(),
            ))
        }
        "jwt_decode_payload" => {
            let jwt = decode_jwt_localized(trimmed, is_en)
                .ok_or_else(|| pick("不是有效的 JWT", "Invalid JWT"))?;
            Ok((
                pick("已解码 JWT Payload", "Decoded JWT Payload"),
                jwt.payload_pretty,
            ))
        }
        "jwt_decode_full" => {
            let jwt = decode_jwt_localized(trimmed, is_en)
                .ok_or_else(|| pick("不是有效的 JWT", "Invalid JWT"))?;
            Ok((pick("已解码完整 JWT", "Decoded full JWT"), jwt.full_report))
        }
        "json_to_ts" => Ok((
            "JSON → TypeScript".to_string(),
            json_to_typescript(trimmed)?,
        )),
        "json_to_rust" => Ok((
            "JSON → Rust Struct".to_string(),
            json_to_rust_struct(trimmed)?,
        )),
        "json_to_yaml" => Ok(("JSON → YAML".to_string(), json_to_yaml(trimmed)?)),
        "json_pretty" => {
            let v: Value =
                serde_json::from_str(trimmed).map_err(|e| format!("Invalid JSON: {e}"))?;
            let out = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
            Ok((pick("已格式化 JSON", "Formatted JSON"), out))
        }
        "json_minify" => {
            let v: Value =
                serde_json::from_str(trimmed).map_err(|e| format!("Invalid JSON: {e}"))?;
            let out = serde_json::to_string(&v).map_err(|e| e.to_string())?;
            Ok((pick("已压缩 JSON", "Minified JSON"), out))
        }
        "url_clean" => {
            let out = clean_tracking_url(trimmed).unwrap_or_else(|| trimmed.to_string());
            Ok((pick("已净化链接追踪参数", "Cleaned URL"), out))
        }
        "url_decode" => {
            let out = url_decode(trimmed).unwrap_or_else(|| trimmed.to_string());
            Ok((pick("已执行 URL 解码", "URL decoded"), out))
        }
        "url_encode" => Ok((pick("已执行 URL 编码", "URL encoded"), url_encode(trimmed))),
        "base64_decode" => {
            let out = try_decode_base64_utf8(trimmed)
                .ok_or_else(|| pick("无法解码为 UTF-8 文本", "Cannot decode as UTF-8"))?;
            Ok((pick("已执行 Base64 解码", "Base64 decoded"), out))
        }
        "base64_encode" => Ok((
            pick("已执行 Base64 编码", "Base64 encoded"),
            STANDARD.encode(raw_text.as_bytes()),
        )),
        "path_posix" => Ok((
            pick("路径已转为 /", "Converted path to /"),
            trimmed.replace('\\', "/"),
        )),
        "path_quote" => Ok((
            pick("路径已加双引号", "Quoted path"),
            format!("\"{}\"", trimmed.trim_matches('"')),
        )),
        "clean_pdf_text" => Ok((
            pick(
                "已清理断行并添加中英文空格",
                "Reflowed wraps & added spacing",
            ),
            clean_pdf_and_web_text(raw_text),
        )),
        "pangu_spacing" => Ok((
            pick("已添加中英文空格", "Applied Pangu spacing"),
            pangu_spacing(raw_text),
        )),
        "strip_blank_lines" => Ok((
            pick("已去除多余空行", "Stripped blank lines"),
            strip_blank_lines(raw_text),
        )),
        _ => Err(format!("Unknown smart action: {action_id}")),
    }
}
