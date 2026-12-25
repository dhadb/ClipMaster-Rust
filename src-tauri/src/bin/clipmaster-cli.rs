//! Local developer CLI reusing `clipmaster_rust_lib` directly (zero extra deps).
//!
//! Subcommands:
//!   redact [--file <path>]
//!   template render [<template> | --file <path>] [--var key=val ...]
//!   list [--limit N] [--json]
//!   search <query> [--limit N] [--json]
//!   copy [--redact] [--stdin | <text>]
//!   --help | --version

use clipmaster_rust_lib::core::redactor::redact_text;
use clipmaster_rust_lib::core::state::resolve_data_dir;
use clipmaster_rust_lib::core::template::render_template_with_inputs;
use clipmaster_rust_lib::models::Settings;
use clipmaster_rust_lib::storage::crypto::AppCipher;
use clipmaster_rust_lib::storage::db::Database;
use clipmaster_rust_lib::win32::clipboard_monitor::write_clipboard_text;
use std::collections::HashMap;
use std::io::{self, Read};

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
         Local privacy clipboard CLI (reuses ClipMaster offline redactor & template engine)\n\n\
         USAGE:\n\
         \tclipmaster-cli redact [--file <path>]\n\
         \tclipmaster-cli template render [<template> | --file <path>] [--var key=val ...]\n\
         \tclipmaster-cli list [--limit N] [--json]\n\
         \tclipmaster-cli search <query> [--limit N] [--json]\n\
         \tclipmaster-cli copy [--redact] [--stdin | <text>]\n\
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
        "copy" => cmd_copy(&args[1..]),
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
        return Err("Usage: clipmaster-cli template render [<template> | --file <path>] [--var key=val ...]".to_string());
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
        .load_all_items()?
        .into_iter()
        .filter(|it| !it.vault)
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
        .load_all_items()?
        .into_iter()
        .filter(|it| {
            !it.vault
                && (it.content.to_lowercase().contains(&q)
                    || it
                        .title
                        .as_deref()
                        .is_some_and(|t| t.to_lowercase().contains(&q))
                    || it
                        .ocr_text
                        .as_deref()
                        .is_some_and(|o| o.to_lowercase().contains(&q)))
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
