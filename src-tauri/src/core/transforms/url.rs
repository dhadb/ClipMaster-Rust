const TRACKING_EXACT_KEYS: &[&str] = &[
    "fbclid",
    "gclid",
    "dclid",
    "msclkid",
    "yclid",
    "mc_cid",
    "mc_eid",
    "igshid",
    "spm",
    "spm_id_from",
    "vd_source",
    "share_source",
    "share_medium",
    "share_plat",
    "share_session_id",
    "share_from",
    "share_tag",
    "from",
    "from_spmid",
    "ref",
    "ref_src",
    "ref_url",
    "_hsenc",
    "_hsmi",
    "mkt_tok",
    "si",
    "feature",
    "source_type",
    "sourcetype",
    "suid",
    "ut_sk",
    "sp_tk",
    "bxsign",
    "share_crt_v",
    "buvid",
    "mid",
    "up_id",
    "unique_k",
    "bbid",
    "ts",
    "xsec_source",
];

fn is_tracking_param(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    lower.starts_with("utm_")
        || lower.starts_with("ga_")
        || lower.starts_with("hsa_")
        || lower.starts_with("pk_")
        || lower.starts_with("mtm_")
        || TRACKING_EXACT_KEYS.contains(&lower.as_str())
}

/// Strip tracking query parameters from an HTTP(S) URL. Returns `Some(cleaned)` only if changed.
pub fn clean_tracking_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return None;
    }
    if trimmed.contains(char::is_whitespace) {
        return None;
    }

    let (before_hash, hash) = match trimmed.find('#') {
        Some(idx) => (&trimmed[..idx], Some(&trimmed[idx..])),
        None => (trimmed, None),
    };
    let q_idx = before_hash.find('?')?;
    let base = &before_hash[..q_idx];
    let query = &before_hash[q_idx + 1..];
    if query.is_empty() {
        return None;
    }

    let mut kept: Vec<&str> = Vec::new();
    let mut removed_any = false;
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let key = pair.split('=').next().unwrap_or("");
        if is_tracking_param(key) {
            removed_any = true;
        } else {
            kept.push(pair);
        }
    }
    if !removed_any {
        return None;
    }

    let mut out = String::from(base);
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(h) = hash {
        out.push_str(h);
    }
    Some(out)
}

pub fn url_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let mut changed = false;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h1 = (bytes[i + 1] as char).to_digit(16);
            let h2 = (bytes[i + 2] as char).to_digit(16);
            if let (Some(a), Some(b)) = (h1, h2) {
                out.push(((a << 4) | b) as u8);
                i += 3;
                changed = true;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    if !changed {
        return None;
    }
    String::from_utf8(out).ok()
}

pub fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}
