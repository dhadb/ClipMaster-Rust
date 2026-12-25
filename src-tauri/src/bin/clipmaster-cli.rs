//! Local developer CLI & offline stdio MCP server reusing `clipmaster_rust_lib`.
//!
//! Subcommands:
//!   redact [--file <path>]
//!   template render [<template> | --file <path>] [--var key=val ...]
//!   list [--limit N] [--json]
//!   search <query> [--limit N] [--json]
//!   get <id> [--redact] [--json]
//!   copy [--redact] [--stdin | <text>]
//!   paste [--redact]
//!   watch [--json] [--redact] [--interval-ms N]
//!   mcp
//!   completions powershell
//!   --help | --version

use clipmaster_rust_lib::core::mcp::{
    find_public_item_by_id_or_prefix, handle_mcp_request, McpBackend,
};
use clipmaster_rust_lib::core::redactor::redact_text;
use clipmaster_rust_lib::core::state::resolve_data_dir;
use clipmaster_rust_lib::core::template::render_template_with_inputs;
use clipmaster_rust_lib::models::{ClipboardItem, RedactorRules, Settings};
use clipmaster_rust_lib::storage::crypto::AppCipher;
use clipmaster_rust_lib::storage::db::Database;
use clipmaster_rust_lib::win32::clipboard_monitor::{
    current_sequence_number, read_clipboard_snapshot, write_clipboard_text,
};
use std::collections::HashMap;
use std::io::{self, BufRead, Read, Write};
use std::time::Duration;

fn open_db_and_settings() -> Result<(Database, Settings), String> {
    let (data_dir, _) = resolve_data_dir();
    let db_path = data_dir.join("clipmaster.db");
    let key_path = data_dir.join("master.key");
    if !db_path.exists() || !key_path.exists() {
        return Err("ClipMaster database not found".to_string());
    }
    let cipher = AppCipher::load_or_create(&key_path)?;
    let db = Database::open(&db_path, cipher)?;
    let settings = db.load_settings();
    Ok((db, settings))
}

fn load_settings_best_effort() -> Settings {
    open_db_and_settings().map(|(_, s)| s).unwrap_or_default()
}

fn read_stdin_utf8() -> Result<String, String> {
    let mut buf = String::new();
    io::stdin()
        .read_to_string(&mut buf)
        .map_err(|e| format!("Failed to read stdin: {e}"))?;
    Ok(buf)
}

fn print_help() {
    println!(
        "clipmaster-cli {}\n\
         Local privacy clipboard CLI & offline stdio MCP server\n\n\
         USAGE:\n\
         \tclipmaster-cli redact [--file <path>]\n\
         \tclipmaster-cli template render [<template> | --file <path>] [--var key=val ...]\n\
         \tclipmaster-cli list [--limit N] [--json]\n\
         \tclipmaster-cli search <query> [--limit N] [--json]\n\
         \tclipmaster-cli get <id> [--redact] [--json]\n\
         \tclipmaster-cli copy [--redact] [--stdin | <text>]\n\
         \tclipmaster-cli paste [--redact]\n\
         \tclipmaster-cli watch [--json] [--redact] [--interval-ms N]\n\
         \tclipmaster-cli mcp\n\
         \tclipmaster-cli completions powershell\n\
         \tclipmaster-cli --help | --version",
        env!("CARGO_PKG_VERSION")
    );
}

fn ensure_unlocked_for_read(settings: &Settings) -> Result<(), String> {
    if settings.app_lock_enabled && !settings.app_lock_vault_only {
        return Err(
            "ClipMaster app lock is enabled; disable full-app lock or switch to vault-only mode to read history via CLI."
                .to_string(),
        );
    }
    Ok(())
}

struct LiveMcpBackend;

impl McpBackend for LiveMcpBackend {
    fn load_public_items_and_settings(&self) -> Result<(Vec<ClipboardItem>, Settings), String> {
        let (db, settings) = open_db_and_settings()?;
        ensure_unlocked_for_read(&settings)?;
        let items = db.load_public_items()?;
        Ok((items, settings))
    }

    fn load_settings_best_effort(&self) -> Settings {
        load_settings_best_effort()
    }

    fn read_live_clipboard_redacted(&self, rules: &RedactorRules) -> String {
        match read_clipboard_snapshot(false) {
            Ok(snap) if !snap.excluded_from_history && !snap.text.is_empty() => {
                redact_text(&snap.text, rules).redacted
            }
            _ => String::new(),
        }
    }

    fn write_clipboard(&self, text: &str) -> Result<(), String> {
        write_clipboard_text(text, None, None).map(|_| ())
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return;
    }
    if args[0] == "--version" || args[0] == "-V" {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return;
    }

    let result = match args[0].as_str() {
        "redact" => cmd_redact(&args[1..]),
        "template" => cmd_template(&args[1..]),
        "list" => cmd_list(&args[1..]),
        "search" => cmd_search(&args[1..]),
        "get" => cmd_get(&args[1..]),
        "copy" => cmd_copy(&args[1..]),
        "paste" => cmd_paste(&args[1..]),
        "watch" => cmd_watch(&args[1..]),
        "mcp" => cmd_mcp(),
        "completions" => cmd_completions(&args[1..]),
        other => Err(format!(
            "Unknown subcommand '{other}'. Run --help for usage."
        )),
    };

    if let Err(err) = result {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

fn cmd_redact(args: &[String]) -> Result<(), String> {
    let mut file_path: Option<&str> = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--file" && i + 1 < args.len() {
            file_path = Some(&args[i + 1]);
            i += 2;
        } else {
            return Err(format!("Unexpected argument: {}", args[i]));
        }
    }
    let input = match file_path {
        Some(p) => std::fs::read_to_string(p).map_err(|e| format!("Failed to read {p}: {e}"))?,
        None => read_stdin_utf8()?,
    };
    let settings = load_settings_best_effort();
    let res = redact_text(&input, &settings.redactor_rules);
    print!("{}", res.redacted);
    Ok(())
}

fn cmd_template(args: &[String]) -> Result<(), String> {
    if args.first().map(String::as_str) != Some("render") {
        return Err(
            "Usage: clipmaster-cli template render [<template> | --file <path>] [--var key=val ...]"
                .to_string(),
        );
    }
    let mut file_path: Option<&str> = None;
    let mut inline_tpl: Option<String> = None;
    let mut vars = HashMap::new();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--file" if i + 1 < args.len() => {
                file_path = Some(&args[i + 1]);
                i += 2;
            }
            "--var" if i + 1 < args.len() => {
                let kv = &args[i + 1];
                let (k, v) = kv
                    .split_once('=')
                    .ok_or_else(|| format!("Invalid --var '{kv}', expected key=value"))?;
                vars.insert(k.to_string(), v.to_string());
                vars.insert(format!("input:{k}"), v.to_string());
                i += 2;
            }
            val if !val.starts_with("--") && inline_tpl.is_none() => {
                inline_tpl = Some(val.to_string());
                i += 1;
            }
            other => return Err(format!("Unexpected argument: {other}")),
        }
    }
    let tpl = if let Some(p) = file_path {
        std::fs::read_to_string(p).map_err(|e| format!("Failed to read {p}: {e}"))?
    } else if let Some(t) = inline_tpl {
        t
    } else {
        read_stdin_utf8()?
    };
    let settings = load_settings_best_effort();
    let rendered = render_template_with_inputs(
        &tpl,
        "",
        &settings.redactor_rules,
        Some("clipmaster-cli"),
        (!vars.is_empty()).then_some(&vars),
    );
    print!("{}", rendered.rendered);
    Ok(())
}

fn cmd_list(args: &[String]) -> Result<(), String> {
    let mut limit: usize = 20;
    let mut as_json = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--limit" if i + 1 < args.len() => {
                limit = args[i + 1]
                    .parse::<usize>()
                    .map_err(|_| "Invalid --limit value".to_string())?
                    .clamp(1, 500);
                i += 2;
            }
            "--json" => {
                as_json = true;
                i += 1;
            }
            other => return Err(format!("Unexpected argument: {other}")),
        }
    }
    let (db, settings) = open_db_and_settings()?;
    ensure_unlocked_for_read(&settings)?;
    let items: Vec<_> = db
        .load_public_items()?
        .into_iter()
        .take(limit)
        .map(|it| it.to_summary())
        .collect();
    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&items).map_err(|e| e.to_string())?
        );
    } else {
        for it in items {
            let preview: String = it
                .content
                .replace(['\r', '\n'], " ")
                .chars()
                .take(80)
                .collect();
            println!(
                "[{}] ({}) {}",
                it.id.chars().take(8).collect::<String>(),
                it.item_type,
                preview
            );
        }
    }
    Ok(())
}

fn cmd_search(args: &[String]) -> Result<(), String> {
    let mut query: Option<String> = None;
    let mut limit: usize = 20;
    let mut as_json = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--limit" if i + 1 < args.len() => {
                limit = args[i + 1]
                    .parse::<usize>()
                    .map_err(|_| "Invalid --limit value".to_string())?
                    .clamp(1, 500);
                i += 2;
            }
            "--json" => {
                as_json = true;
                i += 1;
            }
            val if !val.starts_with("--") && query.is_none() => {
                query = Some(val.to_string());
                i += 1;
            }
            other => return Err(format!("Unexpected argument: {other}")),
        }
    }
    let q = query
        .ok_or_else(|| "Usage: clipmaster-cli search <query> [--limit N] [--json]".to_string())?
        .to_lowercase();
    let (db, settings) = open_db_and_settings()?;
    ensure_unlocked_for_read(&settings)?;
    let items: Vec<_> = db
        .load_public_items()?
        .into_iter()
        .filter(|it| {
            it.content.to_lowercase().contains(&q)
                || it
                    .title
                    .as_deref()
                    .is_some_and(|t| t.to_lowercase().contains(&q))
                || it
                    .ocr_text
                    .as_deref()
                    .is_some_and(|o| o.to_lowercase().contains(&q))
                || it
                    .source_url
                    .as_deref()
                    .is_some_and(|u| u.to_lowercase().contains(&q))
        })
        .take(limit)
        .map(|it| it.to_summary())
        .collect();
    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&items).map_err(|e| e.to_string())?
        );
    } else {
        for it in items {
            let preview: String = it
                .content
                .replace(['\r', '\n'], " ")
                .chars()
                .take(80)
                .collect();
            println!(
                "[{}] ({}) {}",
                it.id.chars().take(8).collect::<String>(),
                it.item_type,
                preview
            );
        }
    }
    Ok(())
}

fn cmd_get(args: &[String]) -> Result<(), String> {
    let mut id_query: Option<String> = None;
    let mut use_redact = false;
    let mut as_json = false;
    for arg in args {
        match arg.as_str() {
            "--redact" => use_redact = true,
            "--json" => as_json = true,
            val if !val.starts_with("--") && id_query.is_none() => {
                id_query = Some(val.to_string());
            }
            other => return Err(format!("Unexpected argument: {other}")),
        }
    }
    let id_q =
        id_query.ok_or_else(|| "Usage: clipmaster-cli get <id> [--redact] [--json]".to_string())?;
    let (db, settings) = open_db_and_settings()?;
    ensure_unlocked_for_read(&settings)?;
    let items = db.load_public_items()?;
    let mut item = find_public_item_by_id_or_prefix(&items, &id_q)?.clone();
    if item.rich_lazy {
        if let Ok((h, r)) = db.load_item_rich_fields(&item.id, None) {
            item.html = h;
            item.rtf = r;
            item.rich_lazy = false;
        }
    }
    if use_redact {
        item.content = redact_text(&item.content, &settings.redactor_rules).redacted;
        if let Some(ref o) = item.ocr_text {
            item.ocr_text = Some(redact_text(o, &settings.redactor_rules).redacted);
        }
    }
    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&item).map_err(|e| e.to_string())?
        );
    } else {
        print!("{}", item.content);
    }
    Ok(())
}

fn cmd_copy(args: &[String]) -> Result<(), String> {
    let mut use_redact = false;
    let mut use_stdin = false;
    let mut inline_text: Option<String> = None;
    for arg in args {
        match arg.as_str() {
            "--redact" => use_redact = true,
            "--stdin" => use_stdin = true,
            val if !val.starts_with("--") && inline_text.is_none() => {
                inline_text = Some(val.to_string());
            }
            other => return Err(format!("Unexpected argument: {other}")),
        }
    }
    let raw = if use_stdin || inline_text.is_none() {
        read_stdin_utf8()?
    } else {
        inline_text.unwrap_or_default()
    };
    let final_text = if use_redact {
        let settings = load_settings_best_effort();
        redact_text(&raw, &settings.redactor_rules).redacted
    } else {
        raw
    };
    write_clipboard_text(&final_text, None, None)?;
    Ok(())
}

fn cmd_paste(args: &[String]) -> Result<(), String> {
    let mut use_redact = false;
    for arg in args {
        match arg.as_str() {
            "--redact" => use_redact = true,
            other => return Err(format!("Unexpected argument: {other}")),
        }
    }
    let snap = read_clipboard_snapshot(false)?;
    if snap.excluded_from_history {
        return Err("Clipboard content is marked private/excluded by source app".to_string());
    }
    if snap.text.is_empty() {
        return Err("Clipboard does not contain text".to_string());
    }
    let out = if use_redact {
        let settings = load_settings_best_effort();
        redact_text(&snap.text, &settings.redactor_rules).redacted
    } else {
        snap.text
    };
    print!("{out}");
    Ok(())
}

fn cmd_watch(args: &[String]) -> Result<(), String> {
    let mut as_json = false;
    let mut use_redact = false;
    let mut interval_ms: u64 = 250;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => {
                as_json = true;
                i += 1;
            }
            "--redact" => {
                use_redact = true;
                i += 1;
            }
            "--interval-ms" if i + 1 < args.len() => {
                interval_ms = args[i + 1]
                    .parse::<u64>()
                    .map_err(|_| "Invalid --interval-ms value".to_string())?
                    .clamp(50, 5000);
                i += 2;
            }
            other => return Err(format!("Unexpected argument: {other}")),
        }
    }
    let rules = if use_redact {
        load_settings_best_effort().redactor_rules
    } else {
        RedactorRules::default()
    };
    let mut last_seq = current_sequence_number();
    let stdout = io::stdout();
    loop {
        std::thread::sleep(Duration::from_millis(interval_ms));
        let seq = current_sequence_number();
        if seq == 0 || seq == last_seq {
            continue;
        }
        last_seq = seq;
        let Ok(snap) = read_clipboard_snapshot(false) else {
            continue;
        };
        if snap.excluded_from_history || snap.text.is_empty() {
            continue;
        }
        let text = if use_redact {
            redact_text(&snap.text, &rules).redacted
        } else {
            snap.text
        };
        let mut handle = stdout.lock();
        let write_res = if as_json {
            let line = serde_json::json!({
                "sequence": seq,
                "timestamp": chrono::Utc::now().timestamp_millis(),
                "sourceUrl": snap.source_url,
                "text": text,
            })
            .to_string();
            writeln!(handle, "{line}")
        } else {
            writeln!(handle, "{text}")
        };
        if write_res.is_err() || handle.flush().is_err() {
            // Broken pipe — exit cleanly.
            break;
        }
    }
    Ok(())
}

fn cmd_mcp() -> Result<(), String> {
    let backend = LiveMcpBackend;
    let stdin = io::stdin();
    let stdout = io::stdout();
    for line_res in stdin.lock().lines() {
        let line = match line_res {
            Ok(l) => l,
            Err(e) => {
                eprintln!("mcp stdin error: {e}");
                break;
            }
        };
        if let Some(resp) = handle_mcp_request(&line, &backend) {
            let mut out = stdout.lock();
            if writeln!(out, "{resp}").is_err() || out.flush().is_err() {
                break;
            }
        }
    }
    Ok(())
}

fn cmd_completions(args: &[String]) -> Result<(), String> {
    if args.first().map(String::as_str) != Some("powershell") {
        return Err("Usage: clipmaster-cli completions powershell".to_string());
    }
    print!(
        r#"Register-ArgumentCompleter -Native -CommandName @('clipmaster-cli', 'clipmaster-cli.exe') -ScriptBlock {{
    param($wordToComplete, $commandAst, $cursorPosition)
    $elements = $commandAst.CommandElements
    $sub = if ($elements.Count -ge 2) {{ $elements[1].Value }} else {{ '' }}
    $choices = switch ($sub) {{
        'redact'      {{ @('--file') }}
        'template'    {{ @('render', '--file', '--var') }}
        'list'        {{ @('--limit', '--json') }}
        'search'      {{ @('--limit', '--json') }}
        'get'         {{ @('--redact', '--json') }}
        'copy'        {{ @('--redact', '--stdin') }}
        'paste'       {{ @('--redact') }}
        'watch'       {{ @('--json', '--redact', '--interval-ms') }}
        'completions' {{ @('powershell') }}
        default       {{ @('redact', 'template', 'list', 'search', 'get', 'copy', 'paste', 'watch', 'mcp', 'completions', '--help', '--version') }}
    }}
    $choices | Where-Object {{ $_ -like "$wordToComplete*" }} | ForEach-Object {{
        [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterValue', $_)
    }}
}}
"#
    );
    Ok(())
}
