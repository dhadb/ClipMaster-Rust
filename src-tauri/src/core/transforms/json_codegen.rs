use serde_json::Value;
use std::collections::BTreeMap;

fn to_pascal_case(key: &str) -> String {
    let mut out = String::new();
    let mut cap = true;
    for ch in key.chars() {
        if ch.is_ascii_alphanumeric() {
            if cap {
                out.push(ch.to_ascii_uppercase());
                cap = false;
            } else {
                out.push(ch);
            }
        } else {
            cap = true;
        }
    }
    if out.is_empty()
        || out
            .chars()
            .next()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false)
    {
        format!("Item{out}")
    } else {
        out
    }
}

fn to_snake_case(key: &str) -> String {
    let mut out = String::new();
    let mut prev_lower_or_digit = false;
    for ch in key.chars() {
        if ch.is_ascii_uppercase() {
            if prev_lower_or_digit && !out.ends_with('_') {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
            prev_lower_or_digit = false;
        } else if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_lower_or_digit = true;
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
            prev_lower_or_digit = false;
        }
    }
    let cleaned = out.trim_matches('_').to_string();
    let rust_kw = matches!(
        cleaned.as_str(),
        "type"
            | "match"
            | "ref"
            | "mod"
            | "fn"
            | "struct"
            | "enum"
            | "in"
            | "as"
            | "loop"
            | "move"
            | "use"
            | "self"
    );
    if cleaned.is_empty() {
        "field".to_string()
    } else if rust_kw {
        format!("r#{cleaned}")
    } else if cleaned
        .chars()
        .next()
        .map(|c| c.is_ascii_digit())
        .unwrap_or(false)
    {
        format!("f_{cleaned}")
    } else {
        cleaned
    }
}

fn ts_ident(key: &str) -> String {
    let valid = !key.is_empty()
        && key
            .chars()
            .next()
            .map(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
            .unwrap_or(false)
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    if valid {
        key.to_string()
    } else {
        serde_json::to_string(key).unwrap_or_else(|_| format!("\"{key}\""))
    }
}

fn infer_ts_type(val: &Value, hint_name: &str, interfaces: &mut Vec<(String, String)>) -> String {
    match val {
        Value::Null => "null".to_string(),
        Value::Bool(_) => "boolean".to_string(),
        Value::Number(_) => "number".to_string(),
        Value::String(_) => "string".to_string(),
        Value::Array(arr) => {
            if arr.is_empty() {
                "unknown[]".to_string()
            } else if arr.iter().all(|v| v.is_object()) {
                let mut merged = serde_json::Map::new();
                for item in arr {
                    if let Some(obj) = item.as_object() {
                        for (k, v) in obj {
                            merged.entry(k.clone()).or_insert_with(|| v.clone());
                        }
                    }
                }
                let item_name = to_pascal_case(hint_name);
                let inner = infer_ts_type(&Value::Object(merged), &item_name, interfaces);
                format!("{inner}[]")
            } else {
                let mut types: Vec<String> = Vec::new();
                for v in arr.iter().take(16) {
                    let t = infer_ts_type(v, hint_name, interfaces);
                    if !types.contains(&t) {
                        types.push(t);
                    }
                }
                if types.len() == 1 {
                    format!("{}[]", types[0])
                } else {
                    format!("({})[]", types.join(" | "))
                }
            }
        }
        Value::Object(map) => {
            let name = to_pascal_case(hint_name);
            let mut body = String::new();
            let ordered: BTreeMap<&String, &Value> = map.iter().collect();
            for (k, v) in ordered {
                let field_type = infer_ts_type(v, k, interfaces);
                body.push_str(&format!("  {}: {};\n", ts_ident(k), field_type));
            }
            let def = format!("export interface {name} {{\n{body}}}");
            if !interfaces.iter().any(|(n, _)| n == &name) {
                interfaces.push((name.clone(), def));
            }
            name
        }
    }
}

pub fn json_to_typescript(raw: &str) -> Result<String, String> {
    let val: Value = serde_json::from_str(raw.trim()).map_err(|e| format!("Invalid JSON: {e}"))?;
    let mut interfaces = Vec::new();
    let root_type = infer_ts_type(&val, "Root", &mut interfaces);
    if interfaces.is_empty() {
        return Ok(format!("export type Root = {root_type};"));
    }
    interfaces.reverse();
    let mut out = interfaces
        .into_iter()
        .map(|(_, def)| def)
        .collect::<Vec<_>>()
        .join("\n\n");
    if !matches!(val, Value::Object(_)) {
        out.push_str(&format!("\n\nexport type RootPayload = {root_type};"));
    }
    Ok(out)
}

fn infer_rust_type(val: &Value, hint_name: &str, structs: &mut Vec<(String, String)>) -> String {
    match val {
        Value::Null => "Option<serde_json::Value>".to_string(),
        Value::Bool(_) => "bool".to_string(),
        Value::Number(n) => {
            if n.is_i64() || n.is_u64() {
                "i64".to_string()
            } else {
                "f64".to_string()
            }
        }
        Value::String(_) => "String".to_string(),
        Value::Array(arr) => {
            if arr.is_empty() {
                "Vec<serde_json::Value>".to_string()
            } else if arr.iter().all(|v| v.is_object()) {
                let mut merged = serde_json::Map::new();
                for item in arr {
                    if let Some(obj) = item.as_object() {
                        for (k, v) in obj {
                            merged.entry(k.clone()).or_insert_with(|| v.clone());
                        }
                    }
                }
                let item_name = to_pascal_case(hint_name);
                let inner = infer_rust_type(&Value::Object(merged), &item_name, structs);
                format!("Vec<{inner}>")
            } else {
                let first = infer_rust_type(&arr[0], hint_name, structs);
                format!("Vec<{first}>")
            }
        }
        Value::Object(map) => {
            let name = to_pascal_case(hint_name);
            let mut body = String::new();
            let ordered: BTreeMap<&String, &Value> = map.iter().collect();
            for (k, v) in ordered {
                let field_name = to_snake_case(k);
                let field_type = infer_rust_type(v, k, structs);
                if field_name.trim_start_matches("r#") != k {
                    body.push_str(&format!("    #[serde(rename = \"{k}\")]\n"));
                }
                body.push_str(&format!("    pub {field_name}: {field_type},\n"));
            }
            let def = format!(
                "#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]\npub struct {name} {{\n{body}}}"
            );
            if !structs.iter().any(|(n, _)| n == &name) {
                structs.push((name.clone(), def));
            }
            name
        }
    }
}

pub fn json_to_rust_struct(raw: &str) -> Result<String, String> {
    let val: Value = serde_json::from_str(raw.trim()).map_err(|e| format!("Invalid JSON: {e}"))?;
    let mut structs = Vec::new();
    let root_type = infer_rust_type(&val, "Root", &mut structs);
    if structs.is_empty() {
        return Ok(format!("pub type Root = {root_type};"));
    }
    structs.reverse();
    let mut out = structs
        .into_iter()
        .map(|(_, def)| def)
        .collect::<Vec<_>>()
        .join("\n\n");
    if !matches!(val, Value::Object(_)) {
        out.push_str(&format!("\n\npub type RootPayload = {root_type};"));
    }
    Ok(out)
}

fn yaml_scalar(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    let needs_quote = s.is_empty()
        || matches!(
            lower.as_str(),
            "true" | "false" | "null" | "~" | "yes" | "no" | "on" | "off"
        )
        || s.starts_with(' ')
        || s.ends_with(' ')
        || s.starts_with('-')
        || s.starts_with('?')
        || s.starts_with(':')
        || s.starts_with('#')
        || s.starts_with('&')
        || s.starts_with('*')
        || s.starts_with('!')
        || s.starts_with('%')
        || s.starts_with('@')
        || s.starts_with('`')
        || s.contains(": ")
        || s.contains(" #")
        || s.contains('\n')
        || s.contains('\r')
        || s.contains('"')
        || s.contains('\'')
        || s.contains('{')
        || s.contains('}')
        || s.contains('[')
        || s.contains(']')
        || s.parse::<f64>().is_ok();
    if needs_quote {
        serde_json::to_string(s).unwrap_or_else(|_| format!("\"{s}\""))
    } else {
        s.to_string()
    }
}

fn write_yaml(val: &Value, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);
    match val {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => out.push_str(&yaml_scalar(s)),
        Value::Array(arr) => {
            if arr.is_empty() {
                out.push_str("[]");
                return;
            }
            for (idx, item) in arr.iter().enumerate() {
                if idx > 0 {
                    out.push('\n');
                    out.push_str(&pad);
                }
                match item {
                    Value::Object(m) if !m.is_empty() => {
                        out.push_str("- ");
                        let mut first = true;
                        for (k, v) in m {
                            if !first {
                                out.push('\n');
                                out.push_str(&" ".repeat(indent + 2));
                            }
                            first = false;
                            out.push_str(&yaml_scalar(k));
                            match v {
                                Value::Object(sub) if !sub.is_empty() => {
                                    out.push_str(":\n");
                                    out.push_str(&" ".repeat(indent + 4));
                                    write_yaml(v, indent + 4, out);
                                }
                                Value::Array(sub) if !sub.is_empty() => {
                                    out.push_str(":\n");
                                    out.push_str(&" ".repeat(indent + 4));
                                    write_yaml(v, indent + 4, out);
                                }
                                _ => {
                                    out.push_str(": ");
                                    write_yaml(v, indent + 4, out);
                                }
                            }
                        }
                    }
                    Value::Array(sub) if !sub.is_empty() => {
                        out.push_str("-\n");
                        out.push_str(&" ".repeat(indent + 2));
                        write_yaml(item, indent + 2, out);
                    }
                    _ => {
                        out.push_str("- ");
                        write_yaml(item, indent + 2, out);
                    }
                }
            }
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            for (idx, (k, v)) in map.iter().enumerate() {
                if idx > 0 {
                    out.push('\n');
                    out.push_str(&pad);
                }
                out.push_str(&yaml_scalar(k));
                match v {
                    Value::Object(sub) if !sub.is_empty() => {
                        out.push_str(":\n");
                        out.push_str(&" ".repeat(indent + 2));
                        write_yaml(v, indent + 2, out);
                    }
                    Value::Array(sub) if !sub.is_empty() => {
                        out.push_str(":\n");
                        out.push_str(&" ".repeat(indent + 2));
                        write_yaml(v, indent + 2, out);
                    }
                    _ => {
                        out.push_str(": ");
                        write_yaml(v, indent + 2, out);
                    }
                }
            }
        }
    }
}

pub fn json_to_yaml(raw: &str) -> Result<String, String> {
    let val: Value = serde_json::from_str(raw.trim()).map_err(|e| format!("Invalid JSON: {e}"))?;
    let mut out = String::new();
    write_yaml(&val, 0, &mut out);
    Ok(out)
}
