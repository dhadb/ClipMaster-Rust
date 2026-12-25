//! On-demand, zero-persistent-port LAN transfer HTTP server (`std::net::TcpListener`).
//!
//! Strictly opt-in: nothing binds or listens until the user explicitly opens
//! the LAN Transfer modal. A fresh 128-bit token protects every endpoint, idle
//! sessions auto-stop after 10 minutes, and locking the app immediately tears
//! down the socket.

use crate::core::qr::generate_qr_svg;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const MAX_LAN_TEXT_BYTES: usize = 1024 * 1024; // 1 MB
pub const MAX_LAN_IMAGE_BYTES: usize = 10 * 1024 * 1024; // 10 MB
pub const LAN_IDLE_TIMEOUT_MS: i64 = 10 * 60 * 1000; // 10 min
const MAX_CONCURRENT_CONNS: usize = 16;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LanTransferStatus {
    pub running: bool,
    pub url: Option<String>,
    pub port: Option<u16>,
    pub qr_svg: Option<String>,
    pub received_count: u64,
    pub shared_preview: Option<String>,
    pub has_shared_image: bool,
    pub expires_at: Option<i64>,
}

#[derive(Clone, Default)]
pub struct LanSharedPayload {
    pub text: Option<String>,
    pub image_png: Option<Vec<u8>>,
}

pub type OnLanText = Arc<dyn Fn(String) -> Result<(), String> + Send + Sync>;
pub type OnLanImage = Arc<dyn Fn(Vec<u8>) -> Result<(), String> + Send + Sync>;

struct ActiveSession {
    port: u16,
    url: String,
    qr_svg: String,
    stop: Arc<AtomicBool>,
    received_count: Arc<AtomicU64>,
    last_activity_ms: Arc<AtomicI64>,
    shared: Arc<Mutex<LanSharedPayload>>,
}

struct ParsedHttpHeaders {
    method: String,
    target: String,
    token_header: String,
    content_length: usize,
    initial_body: Vec<u8>,
}

#[derive(Default)]
pub struct LanTransferManager {
    session: Mutex<Option<ActiveSession>>,
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn detect_lan_ipv4() -> String {
    // Connecting a UDP socket sends zero packets; probe WAN then RFC1918 subnets
    // so offline LANs still resolve a usable private IPv4 address.
    for probe in [
        "8.8.8.8:80",
        "192.168.1.1:80",
        "10.0.0.1:80",
        "172.16.0.1:80",
    ] {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(probe).is_ok() {
                if let Ok(addr) = sock.local_addr() {
                    let ip = addr.ip();
                    if ip.is_ipv4() && !ip.is_loopback() && !ip.is_unspecified() {
                        return ip.to_string();
                    }
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn extract_query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(v);
            }
        }
    }
    None
}

fn build_mobile_html(token: &str) -> String {
    format!(
        r#"<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>ClipMaster LAN Transfer</title>
<style>
body{{font-family:system-ui,-apple-system,sans-serif;background:#0f1115;color:#eef1f6;margin:0;padding:20px;}}
.card{{max-width:480px;margin:0 auto 16px;background:#171a21;border:1px solid #2a2f3a;border-radius:14px;padding:16px;}}
h1{{font-size:18px;margin:0 0 6px;}}p{{font-size:13px;color:#9aa3b2;margin:0 0 12px;}}
textarea{{width:100%;box-sizing:border-box;min-height:110px;border-radius:10px;border:1px solid #2a2f3a;background:#0f1115;color:#eef1f6;padding:10px;font-size:14px;}}
button{{width:100%;margin-top:10px;padding:11px;border:0;border-radius:10px;background:#6d5dfc;color:#fff;font-size:14px;font-weight:600;cursor:pointer;}}
button.sec{{background:#262b36;color:#eef1f6;}}
.status{{font-size:12px;margin-top:8px;min-height:18px;color:#4ade80;}}
pre{{white-space:pre-wrap;word-break:break-word;background:#0f1115;padding:10px;border-radius:10px;font-size:13px;max-height:220px;overflow:auto;}}
input[type=file]{{width:100%;margin-top:6px;color:#9aa3b2;}}
</style></head><body>
<div class="card"><h1>ClipMaster 局域网快传</h1><p>临时点对点连接，关闭窗口或 10 分钟无操作自动停止。</p></div>
<div class="card"><h1>发送到电脑</h1>
<textarea id="txt" placeholder="输入或粘贴文字发送到电脑剪贴板…"></textarea>
<button onclick="sendText()">发送文字</button>
<input id="img" type="file" accept="image/*">
<button class="sec" onclick="sendImg()">发送图片</button>
<div class="status" id="st"></div></div>
<div class="card"><h1>电脑当前分享</h1>
<pre id="shared">加载中…</pre>
<button class="sec" onclick="copyShared()">复制文字</button>
<div id="imgWrap"></div></div>
<script>
const TOKEN={token:?};
async function loadShared(){{
  const r=await fetch('/api/shared',{{headers:{{'X-ClipMaster-Token':TOKEN}}}});
  if(!r.ok){{document.getElementById('shared').textContent='会话已过期';return;}}
  const d=await r.json();
  document.getElementById('shared').textContent=d.text||'（暂无分享文字）';
  if(d.imageAvailable){{
    const w=document.getElementById('imgWrap');
    w.innerHTML='<img style="max-width:100%;border-radius:10px;margin-top:10px" src="/api/shared/image?t='+encodeURIComponent(TOKEN)+'">';
  }}
}}
async function sendText(){{
  const v=document.getElementById('txt').value;
  if(!v.trim())return;
  const r=await fetch('/api/text',{{method:'POST',headers:{{'X-ClipMaster-Token':TOKEN,'Content-Type':'text/plain;charset=utf-8'}},body:v}});
  document.getElementById('st').textContent=r.ok?'已发送到电脑剪贴板':'发送失败 ('+r.status+')';
  if(r.ok)document.getElementById('txt').value='';
}}
async function sendImg(){{
  const f=document.getElementById('img').files[0];
  if(!f)return;
  const r=await fetch('/api/image',{{method:'POST',headers:{{'X-ClipMaster-Token':TOKEN,'Content-Type':f.type||'application/octet-stream'}},body:f}});
  document.getElementById('st').textContent=r.ok?'图片已发送到电脑':'发送失败 ('+r.status+')';
}}
function copyShared(){{
  const t=document.getElementById('shared').textContent;
  const st=document.getElementById('st');
  const fallback=()=>{{
    const ta=document.createElement('textarea');
    ta.value=t;ta.style.position='fixed';ta.style.opacity='0';
    document.body.appendChild(ta);ta.select();
    let ok=false;try{{ok=document.execCommand('copy');}}catch{{ok=false;}}
    document.body.removeChild(ta);
    st.textContent=ok?'已复制到手机剪贴板':'请长按上方文字手动复制';
  }};
  if(navigator.clipboard&&window.isSecureContext){{
    navigator.clipboard.writeText(t).then(()=>{{st.textContent='已复制到手机剪贴板';}}).catch(fallback);
  }}else{{fallback();}}
}}
loadShared();
</script></body></html>"#
    )
}

fn write_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn read_http_headers(stream: &mut TcpStream) -> Result<ParsedHttpHeaders, (u16, &'static str)> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let n = stream
            .read(&mut chunk)
            .map_err(|_| (400u16, "Read error"))?;
        if n == 0 {
            return Err((400, "Empty request"));
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buf.len() > 32 * 1024 {
            return Err((431, "Headers too large"));
        }
    };

    let header_str = std::str::from_utf8(&buf[..header_end]).map_err(|_| (400, "Invalid UTF-8"))?;
    let mut lines = header_str.split("\r\n");
    let req_line = lines.next().ok_or((400, "Missing request line"))?;
    let mut req_parts = req_line.split_whitespace();
    let method = req_parts.next().ok_or((400, "Missing method"))?.to_string();
    let target = req_parts.next().ok_or((400, "Missing target"))?.to_string();

    let mut content_length: usize = 0;
    let mut token_header = String::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let vv = v.trim();
            if kl == "content-length" {
                content_length = vv
                    .parse::<usize>()
                    .map_err(|_| (400, "Bad content-length"))?;
            } else if kl == "x-clipmaster-token" {
                token_header = vv.to_string();
            }
        }
    }

    Ok(ParsedHttpHeaders {
        method,
        target,
        token_header,
        content_length,
        initial_body: buf[header_end + 4..].to_vec(),
    })
}

fn read_http_body(
    stream: &mut TcpStream,
    mut body: Vec<u8>,
    content_length: usize,
    max_body: usize,
) -> Result<Vec<u8>, (u16, &'static str)> {
    if content_length > max_body || body.len() > max_body {
        return Err((413, "Payload too large"));
    }
    let mut chunk = [0u8; 4096];
    while body.len() < content_length {
        let remain = content_length - body.len();
        let to_read = remain.min(chunk.len());
        let n = stream
            .read(&mut chunk[..to_read])
            .map_err(|_| (400, "Body read error"))?;
        if n == 0 {
            return Err((400, "Incomplete request body"));
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);
    Ok(body)
}

#[allow(clippy::too_many_arguments)]
fn handle_connection(
    mut stream: TcpStream,
    expected_token: &str,
    shared: &Arc<Mutex<LanSharedPayload>>,
    received_count: &Arc<AtomicU64>,
    last_activity_ms: &Arc<AtomicI64>,
    on_text: &OnLanText,
    on_image: &OnLanImage,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    // Authenticate headers BEFORE reading any potentially large request body.
    let headers = match read_http_headers(&mut stream) {
        Ok(v) => v,
        Err((431, msg)) => {
            write_response(
                &mut stream,
                "431 Request Header Fields Too Large",
                "text/plain",
                msg.as_bytes(),
            );
            return;
        }
        Err((_, msg)) => {
            write_response(&mut stream, "400 Bad Request", "text/plain", msg.as_bytes());
            return;
        }
    };

    let (path, query) = headers
        .target
        .split_once('?')
        .unwrap_or((&headers.target, ""));
    let candidate_token = if !headers.token_header.is_empty() {
        headers.token_header.as_str()
    } else {
        extract_query_param(query, "t").unwrap_or("")
    };
    if !constant_time_eq(candidate_token, expected_token) {
        write_response(
            &mut stream,
            "401 Unauthorized",
            "text/plain",
            b"Invalid token",
        );
        return;
    }

    last_activity_ms.store(now_ms(), Ordering::SeqCst);
    let max_for_route = match (headers.method.as_str(), path) {
        ("POST", "/api/text") => MAX_LAN_TEXT_BYTES,
        ("POST", "/api/image") => MAX_LAN_IMAGE_BYTES,
        _ => 0,
    };
    let body = match read_http_body(
        &mut stream,
        headers.initial_body,
        headers.content_length,
        max_for_route,
    ) {
        Ok(b) => b,
        Err((413, msg)) => {
            write_response(
                &mut stream,
                "413 Payload Too Large",
                "text/plain",
                msg.as_bytes(),
            );
            return;
        }
        Err((_, msg)) => {
            write_response(&mut stream, "400 Bad Request", "text/plain", msg.as_bytes());
            return;
        }
    };
    let method = headers.method;

    match (method.as_str(), path) {
        ("GET", "/") => {
            let html = build_mobile_html(expected_token);
            write_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                html.as_bytes(),
            );
        }
        ("GET", "/api/shared") => {
            let guard = shared.lock();
            let payload = serde_json::json!({
                "text": guard.text,
                "imageAvailable": guard.image_png.is_some(),
            });
            let json = serde_json::to_vec(&payload).unwrap_or_default();
            write_response(&mut stream, "200 OK", "application/json", &json);
        }
        ("GET", "/api/shared/image") => {
            let img = shared.lock().image_png.clone();
            if let Some(png) = img {
                write_response(&mut stream, "200 OK", "image/png", &png);
            } else {
                write_response(&mut stream, "404 Not Found", "text/plain", b"No image");
            }
        }
        ("POST", "/api/text") => {
            if body.len() > MAX_LAN_TEXT_BYTES {
                write_response(
                    &mut stream,
                    "413 Payload Too Large",
                    "text/plain",
                    b"Text exceeds 1 MB",
                );
                return;
            }
            let Ok(text) = std::str::from_utf8(&body) else {
                write_response(
                    &mut stream,
                    "400 Bad Request",
                    "text/plain",
                    b"Invalid UTF-8",
                );
                return;
            };
            if text.trim().is_empty() {
                write_response(&mut stream, "400 Bad Request", "text/plain", b"Empty text");
                return;
            }
            match on_text(text.to_string()) {
                Ok(()) => {
                    received_count.fetch_add(1, Ordering::SeqCst);
                    write_response(&mut stream, "200 OK", "application/json", br#"{"ok":true}"#);
                }
                Err(e) => {
                    write_response(
                        &mut stream,
                        "500 Internal Server Error",
                        "text/plain",
                        e.as_bytes(),
                    );
                }
            }
        }
        ("POST", "/api/image") => {
            if body.is_empty() {
                write_response(&mut stream, "400 Bad Request", "text/plain", b"Empty image");
                return;
            }
            match on_image(body) {
                Ok(()) => {
                    received_count.fetch_add(1, Ordering::SeqCst);
                    write_response(&mut stream, "200 OK", "application/json", br#"{"ok":true}"#);
                }
                Err(e) => {
                    write_response(&mut stream, "400 Bad Request", "text/plain", e.as_bytes());
                }
            }
        }
        _ => {
            write_response(&mut stream, "404 Not Found", "text/plain", b"Not found");
        }
    }
}

impl LanTransferManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn start(
        &self,
        shared_payload: LanSharedPayload,
        bind_loopback_only: bool,
        on_text: OnLanText,
        on_image: OnLanImage,
    ) -> Result<LanTransferStatus, String> {
        self.stop();

        let bind_addr = if bind_loopback_only {
            "127.0.0.1:0"
        } else {
            "0.0.0.0:0"
        };
        let listener = TcpListener::bind(bind_addr)
            .map_err(|e| format!("Failed to start temporary LAN server: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("Failed to read bound port: {e}"))?
            .port();
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("Failed to configure listener: {e}"))?;

        let host = if bind_loopback_only {
            "127.0.0.1".to_string()
        } else {
            detect_lan_ipv4()
        };
        let token = uuid::Uuid::new_v4().simple().to_string();
        let url = format!("http://{host}:{port}/?t={token}");
        let qr_svg = generate_qr_svg(&url)?;

        let stop = Arc::new(AtomicBool::new(false));
        let received_count = Arc::new(AtomicU64::new(0));
        let last_activity_ms = Arc::new(AtomicI64::new(now_ms()));
        let shared = Arc::new(Mutex::new(shared_payload));

        let stop_t = stop.clone();
        let recv_t = received_count.clone();
        let act_t = last_activity_ms.clone();
        let shared_t = shared.clone();
        let token_t = token.clone();
        let active_conns = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        std::thread::Builder::new()
            .name("clipmaster-lan-transfer".to_string())
            .spawn(move || loop {
                if stop_t.load(Ordering::SeqCst) {
                    break;
                }
                if now_ms().saturating_sub(act_t.load(Ordering::SeqCst)) > LAN_IDLE_TIMEOUT_MS {
                    stop_t.store(true, Ordering::SeqCst);
                    break;
                }
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        if active_conns.fetch_add(1, Ordering::SeqCst) >= MAX_CONCURRENT_CONNS {
                            active_conns.fetch_sub(1, Ordering::SeqCst);
                            write_response(
                                &mut stream,
                                "503 Service Unavailable",
                                "text/plain",
                                b"Too many connections",
                            );
                            continue;
                        }
                        let _ = stream.set_nonblocking(false);
                        let tok = token_t.clone();
                        let sh = shared_t.clone();
                        let rc = recv_t.clone();
                        let ac = act_t.clone();
                        let ot = on_text.clone();
                        let oi = on_image.clone();
                        let conns = active_conns.clone();
                        std::thread::spawn(move || {
                            struct ConnGuard(Arc<std::sync::atomic::AtomicUsize>);
                            impl Drop for ConnGuard {
                                fn drop(&mut self) {
                                    self.0.fetch_sub(1, Ordering::SeqCst);
                                }
                            }
                            let _guard = ConnGuard(conns);
                            handle_connection(stream, &tok, &sh, &rc, &ac, &ot, &oi);
                        });
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(80));
                    }
                    Err(_) => {
                        std::thread::sleep(Duration::from_millis(120));
                    }
                }
            })
            .map_err(|e| format!("Failed to spawn LAN transfer thread: {e}"))?;

        *self.session.lock() = Some(ActiveSession {
            port,
            url,
            qr_svg,
            stop,
            received_count,
            last_activity_ms,
            shared,
        });
        Ok(self.status())
    }

    pub fn stop(&self) {
        if let Some(sess) = self.session.lock().take() {
            sess.stop.store(true, Ordering::SeqCst);
            let _ = TcpStream::connect_timeout(
                &format!("127.0.0.1:{}", sess.port).parse().unwrap(),
                Duration::from_millis(150),
            );
        }
    }

    pub fn status(&self) -> LanTransferStatus {
        let mut guard = self.session.lock();
        if let Some(ref sess) = *guard {
            if sess.stop.load(Ordering::SeqCst) {
                *guard = None;
                return LanTransferStatus::default();
            }
            let sh = sess.shared.lock();
            let shared_preview = sh.text.as_deref().map(|t| {
                let mut s: String = t.chars().take(120).collect();
                if t.chars().count() > 120 {
                    s.push('…');
                }
                s
            });
            return LanTransferStatus {
                running: true,
                url: Some(sess.url.clone()),
                port: Some(sess.port),
                qr_svg: Some(sess.qr_svg.clone()),
                received_count: sess.received_count.load(Ordering::SeqCst),
                shared_preview,
                has_shared_image: sh.image_png.is_some(),
                expires_at: Some(
                    sess.last_activity_ms
                        .load(Ordering::SeqCst)
                        .saturating_add(LAN_IDLE_TIMEOUT_MS),
                ),
            };
        }
        LanTransferStatus::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http_raw(port: u16, req: &[u8]) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        s.write_all(req).unwrap();
        s.flush().unwrap();
        let mut out = Vec::new();
        let _ = s.read_to_end(&mut out);
        String::from_utf8_lossy(&out).into_owned()
    }

    #[test]
    fn lan_server_authenticates_transfers_text_and_stops_cleanly() {
        assert!(constant_time_eq("abc123", "abc123"));
        assert!(!constant_time_eq("abc123", "abc124"));
        assert!(!constant_time_eq("abc", "abcd"));

        let received = Arc::new(Mutex::new(Vec::<String>::new()));
        let rec_cb = received.clone();
        let mgr = LanTransferManager::new();
        let st = mgr
            .start(
                LanSharedPayload {
                    text: Some("hello phone".to_string()),
                    image_png: None,
                },
                true,
                Arc::new(move |t| {
                    rec_cb.lock().push(t);
                    Ok(())
                }),
                Arc::new(|_| Ok(())),
            )
            .unwrap();
        assert!(st.running);
        let port = st.port.unwrap();
        let url = st.url.unwrap();
        let token = url.split("?t=").nth(1).unwrap();

        let unauth = http_raw(port, b"GET /api/shared HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(unauth.starts_with("HTTP/1.1 401"));

        let shared_resp = http_raw(
            port,
            format!("GET /api/shared HTTP/1.1\r\nHost: 127.0.0.1\r\nX-ClipMaster-Token: {token}\r\n\r\n")
                .as_bytes(),
        );
        assert!(shared_resp.starts_with("HTTP/1.1 200"));
        assert!(shared_resp.contains("hello phone"));

        let body = "from mobile";
        let post_resp = http_raw(
            port,
            format!(
                "POST /api/text HTTP/1.1\r\nHost: 127.0.0.1\r\nX-ClipMaster-Token: {token}\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        );
        assert!(post_resp.starts_with("HTTP/1.1 200"));
        assert_eq!(*received.lock(), vec!["from mobile".to_string()]);
        assert_eq!(mgr.status().received_count, 1);

        mgr.stop();
        assert!(!mgr.status().running);
    }
}
