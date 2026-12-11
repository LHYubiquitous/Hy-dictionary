//! Opt-in desktop loopback HTTP bridge for the Hy-dictionary browser extension.
//!
//! Security properties:
//! - Strictly binds `127.0.0.1:<port>` (never `0.0.0.0`).
//! - Disabled by default (`enabled = false`); user opts in via Settings -> Browser Extension.
//! - Rejects any `Origin` header that is not `chrome-extension://*`, `safari-web-extension://*`,
//!   or `moz-extension://*` with `403 Forbidden` (including `OPTIONS` and `/v1/health`).
//! - Requires `Authorization: Bearer <32-byte-hex-token>` (constant-time compared) on all
//!   endpoints except `GET /v1/health` and CORS `OPTIONS` preflight.
//! - Bounds header size (16 KiB), body size (64 KiB), and concurrent connections (16).
//! - Never logs dictionary content, queries, or tokens.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub const DEFAULT_PORT: u16 = 18423;
pub const MIN_PORT: u16 = 1024;
const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 64 * 1024;
const MAX_VISION_BODY_BYTES: usize = 7 * 1024 * 1024;
const MAX_CONCURRENT_CONNS: usize = 16;
const READ_TIMEOUT: Duration = Duration::from_secs(5);
const WRITE_TIMEOUT: Duration = Duration::from_secs(65);
const API_VERSION: &str = env!("CARGO_PKG_VERSION");

const ALLOWED_ORIGIN_PREFIXES: &[&str] = &[
    "chrome-extension://",
    "safari-web-extension://",
    "moz-extension://",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub token: String,
}

fn default_port() -> u16 {
    DEFAULT_PORT
}

impl Default for BridgeSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            port: DEFAULT_PORT,
            token: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BridgeStatusDto {
    pub enabled: bool,
    pub port: u16,
    pub token: String,
    pub running: bool,
    pub bind_url: String,
    pub error: Option<String>,
}

pub trait BridgeBackend: Send + Sync + 'static {
    fn source_count(&self) -> usize;
    fn search(&self, query: &str) -> serde_json::Value;
    fn translate(&self, query: &str, force_sentence: bool) -> serde_json::Value;
    fn translate_with_target(
        &self,
        query: &str,
        force_sentence: bool,
        _target_lang: Option<&str>,
    ) -> serde_json::Value {
        self.translate(query, force_sentence)
    }
    fn ai_supplement(
        &self,
        tasks: Vec<String>,
        query: String,
        context: Option<String>,
        profile_id: Option<String>,
    ) -> Result<serde_json::Value, String>;
    fn open_in_desktop(&self, query: &str) -> Result<(), String>;
    fn has_native_ocr(&self) -> bool {
        false
    }
    fn translate_photo(
        &self,
        _image_data_url: String,
        _target_lang: String,
        _engine: Option<String>,
        _profile_id: Option<String>,
    ) -> Result<serde_json::Value, String> {
        Err("Photo translation is not supported on this bridge.".to_owned())
    }
}

/// Validates that `token` is a 64-character lowercase hex string (32 random bytes).
pub fn is_valid_token(token: &str) -> bool {
    token.len() == 64 && token.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Generates a cryptographically strong 32-byte random Bearer token (64 lowercase hex chars).
pub fn generate_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    fill_os_random(&mut bytes)?;
    let mut hex = String::with_capacity(64);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for &b in &bytes {
        hex.push(HEX[(b >> 4) as usize] as char);
        hex.push(HEX[(b & 0x0f) as usize] as char);
    }
    Ok(hex)
}

#[cfg(unix)]
fn fill_os_random(buf: &mut [u8]) -> Result<(), String> {
    let mut f = std::fs::File::open("/dev/urandom")
        .map_err(|e| format!("failed to open /dev/urandom: {e}"))?;
    f.read_exact(buf)
        .map_err(|e| format!("failed to read /dev/urandom: {e}"))
}

#[cfg(target_os = "windows")]
fn fill_os_random(buf: &mut [u8]) -> Result<(), String> {
    use std::ffi::c_void;
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;

    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(
            h_algorithm: *mut c_void,
            pb_buffer: *mut u8,
            cb_buffer: u32,
            dw_flags: u32,
        ) -> i32;
    }

    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(format!("BCryptGenRandom failed with NTSTATUS 0x{status:08x}"))
    }
}

#[cfg(not(any(unix, target_os = "windows")))]
fn fill_os_random(_buf: &mut [u8]) -> Result<(), String> {
    Err("OS CSPRNG not supported on this platform".to_owned())
}

/// Constant-time equality for Bearer token checks.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Strictly allows only browser extension origins (`chrome-extension://`,
/// `safari-web-extension://`, `moz-extension://`) with a clean host identifier.
pub fn is_allowed_extension_origin(origin: &str) -> bool {
    if origin.is_empty() || origin.len() > 256 {
        return false;
    }
    if origin
        .bytes()
        .any(|b| b <= 0x20 || b == 0x7f || b == b'\r' || b == b'\n')
    {
        return false;
    }
    for prefix in ALLOWED_ORIGIN_PREFIXES {
        if let Some(host) = origin.strip_prefix(prefix) {
            return !host.is_empty()
                && host.bytes().all(|b| {
                    b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.'
                });
        }
    }
    false
}

fn extract_bearer(auth: &str) -> Option<&str> {
    let trimmed = auth.trim();
    if trimmed.len() <= 7 || !trimmed[..7].eq_ignore_ascii_case("bearer ") {
        return None;
    }
    let token = trimmed[7..].trim();
    (!token.is_empty()).then_some(token)
}

pub fn load_or_init_settings(path: &Path) -> BridgeSettings {
    let mut cfg = std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<BridgeSettings>(&s).ok())
        .unwrap_or_default();

    let mut dirty = false;
    if cfg.port < MIN_PORT {
        cfg.port = DEFAULT_PORT;
        dirty = true;
    }
    if !is_valid_token(&cfg.token) {
        if let Ok(tok) = generate_token() {
            cfg.token = tok;
            dirty = true;
        }
    }
    if dirty {
        let _ = save_settings(path, &cfg);
    }
    cfg
}

pub fn save_settings(path: &Path, cfg: &BridgeSettings) -> Result<(), String> {
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    crate::platform::atomic_write(path, text.as_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub struct BridgeServer {
    port: u16,
    shutdown: Arc<AtomicBool>,
    token: Arc<RwLock<String>>,
    join: Option<JoinHandle<()>>,
}

impl BridgeServer {
    /// Starts the loopback-only HTTP server on `127.0.0.1:<port>`.
    /// Pass `port = 0` in tests to bind an ephemeral loopback port.
    pub fn start(
        port: u16,
        token: String,
        backend: Arc<dyn BridgeBackend>,
    ) -> Result<Self, String> {
        if !is_valid_token(&token) {
            return Err("Bridge token must be a 64-character hex string.".to_owned());
        }
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let listener = TcpListener::bind(addr)
            .map_err(|e| format!("Failed to bind 127.0.0.1:{port}: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("Failed to configure non-blocking listener: {e}"))?;
        let bound_port = listener
            .local_addr()
            .map_err(|e| format!("Failed to inspect local_addr: {e}"))?
            .port();

        let shutdown = Arc::new(AtomicBool::new(false));
        let token_lock = Arc::new(RwLock::new(token));
        let active_conns = Arc::new(AtomicUsize::new(0));

        let sd = Arc::clone(&shutdown);
        let tk = Arc::clone(&token_lock);
        let ac = Arc::clone(&active_conns);

        let join = thread::Builder::new()
            .name("hy-bridge-listener".to_owned())
            .spawn(move || {
                while !sd.load(Ordering::Acquire) {
                    let stream = match listener.accept() {
                        Ok((s, _)) => s,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(10));
                            continue;
                        }
                        Err(_) => {
                            thread::sleep(Duration::from_millis(10));
                            continue;
                        }
                    };
                    if sd.load(Ordering::Acquire) {
                        break;
                    }
                    let _ = stream.set_nonblocking(false);
                    if ac.fetch_add(1, Ordering::AcqRel) >= MAX_CONCURRENT_CONNS {
                        ac.fetch_sub(1, Ordering::AcqRel);
                        let mut s = stream;
                        let _ = write_json_response(
                            &mut s,
                            503,
                            "Service Unavailable",
                            None,
                            &serde_json::json!({ "error": "bridge busy" }),
                        );
                        continue;
                    }
                    let tk_c = Arc::clone(&tk);
                    let bk_c = Arc::clone(&backend);
                    let ac_c = Arc::clone(&ac);
                    let _ = thread::Builder::new()
                        .name("hy-bridge-conn".to_owned())
                        .spawn(move || {
                            handle_connection(stream, &tk_c, &bk_c);
                            ac_c.fetch_sub(1, Ordering::AcqRel);
                        });
                }
            })
            .map_err(|e| format!("Failed to spawn bridge listener thread: {e}"))?;

        Ok(Self {
            port: bound_port,
            shutdown,
            token: token_lock,
            join: Some(join),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn update_token(&self, new_token: String) {
        if let Ok(mut guard) = self.token.write() {
            *guard = new_token;
        }
    }

    pub fn stop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for BridgeServer {
    fn drop(&mut self) {
        self.stop();
    }
}

pub struct BridgeManager {
    settings_path: PathBuf,
    settings: BridgeSettings,
    server: Option<BridgeServer>,
    last_error: Option<String>,
    backend: Arc<dyn BridgeBackend>,
}

impl BridgeManager {
    pub fn init(settings_path: PathBuf, backend: Arc<dyn BridgeBackend>) -> Self {
        let settings = load_or_init_settings(&settings_path);
        let mut mgr = Self {
            settings_path,
            settings,
            server: None,
            last_error: None,
            backend,
        };
        if mgr.settings.enabled {
            mgr.start_locked();
        }
        mgr
    }

    fn start_locked(&mut self) {
        self.stop_locked();
        if !is_valid_token(&self.settings.token) {
            match generate_token() {
                Ok(t) => {
                    self.settings.token = t;
                    let _ = save_settings(&self.settings_path, &self.settings);
                }
                Err(e) => {
                    self.last_error = Some(e);
                    return;
                }
            }
        }
        match BridgeServer::start(
            self.settings.port,
            self.settings.token.clone(),
            Arc::clone(&self.backend),
        ) {
            Ok(srv) => {
                self.server = Some(srv);
                self.last_error = None;
            }
            Err(e) => {
                self.last_error = Some(e);
            }
        }
    }

    fn stop_locked(&mut self) {
        if let Some(mut srv) = self.server.take() {
            srv.stop();
        }
    }

    pub fn status(&self) -> BridgeStatusDto {
        BridgeStatusDto {
            enabled: self.settings.enabled,
            port: self.settings.port,
            token: self.settings.token.clone(),
            running: self.server.is_some(),
            bind_url: format!("http://127.0.0.1:{}", self.settings.port),
            error: self.last_error.clone(),
        }
    }

    pub fn update(&mut self, enabled: bool, port: u16) -> Result<BridgeStatusDto, String> {
        if port < MIN_PORT {
            return Err(format!("Port must be between {MIN_PORT} and 65535."));
        }
        self.settings.enabled = enabled;
        self.settings.port = port;
        if !is_valid_token(&self.settings.token) {
            self.settings.token = generate_token()?;
        }
        save_settings(&self.settings_path, &self.settings)?;
        if enabled {
            self.start_locked();
        } else {
            self.stop_locked();
            self.last_error = None;
        }
        Ok(self.status())
    }

    pub fn regenerate_token(&mut self) -> Result<BridgeStatusDto, String> {
        let new_token = generate_token()?;
        self.settings.token = new_token.clone();
        save_settings(&self.settings_path, &self.settings)?;
        if let Some(srv) = &self.server {
            srv.update_token(new_token);
        }
        Ok(self.status())
    }
}

struct ParsedRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

enum ParseError {
    BadRequest(&'static str),
    PayloadTooLarge,
    Io,
}

fn read_http_request(stream: &mut TcpStream) -> Result<ParsedRequest, ParseError> {
    let mut buf = Vec::with_capacity(1024);
    let mut tmp = [0u8; 2048];
    let header_end = loop {
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
        if buf.len() >= MAX_HEADER_BYTES {
            return Err(ParseError::PayloadTooLarge);
        }
        let n = stream.read(&mut tmp).map_err(|_| ParseError::Io)?;
        if n == 0 {
            return Err(ParseError::Io);
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.len() > MAX_HEADER_BYTES && find_header_end(&buf).is_none() {
            return Err(ParseError::PayloadTooLarge);
        }
    };

    let header_str =
        std::str::from_utf8(&buf[..header_end]).map_err(|_| ParseError::BadRequest("invalid utf-8 headers"))?;
    let mut lines = header_str.split("\r\n");
    let req_line = lines.next().ok_or(ParseError::BadRequest("missing request line"))?;
    let mut parts = req_line.split_whitespace();
    let method = parts
        .next()
        .ok_or(ParseError::BadRequest("missing method"))?
        .to_ascii_uppercase();
    let raw_target = parts.next().ok_or(ParseError::BadRequest("missing path"))?;
    let path = raw_target
        .split_once('?')
        .map(|(p, _)| p)
        .unwrap_or(raw_target)
        .to_owned();

    let mut headers = HashMap::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }

    if let Some(te) = headers.get("transfer-encoding") {
        if !te.eq_ignore_ascii_case("identity") {
            return Err(ParseError::BadRequest("chunked transfer-encoding not supported"));
        }
    }

    let content_len = match headers.get("content-length") {
        Some(v) => v
            .parse::<usize>()
            .map_err(|_| ParseError::BadRequest("invalid content-length"))?,
        None => 0,
    };
    let max_body = if path == "/v1/vision" {
        MAX_VISION_BODY_BYTES
    } else {
        MAX_BODY_BYTES
    };
    if content_len > max_body {
        return Err(ParseError::PayloadTooLarge);
    }

    let body_start = header_end + 4;
    let mut body = Vec::with_capacity(content_len);
    if body_start < buf.len() {
        let already = &buf[body_start..];
        let take = already.len().min(content_len);
        body.extend_from_slice(&already[..take]);
    }
    while body.len() < content_len {
        let remaining = content_len - body.len();
        let to_read = remaining.min(tmp.len());
        let n = stream
            .read(&mut tmp[..to_read])
            .map_err(|_| ParseError::Io)?;
        if n == 0 {
            return Err(ParseError::BadRequest("truncated request body"));
        }
        body.extend_from_slice(&tmp[..n]);
    }

    Ok(ParsedRequest {
        method,
        path,
        headers,
        body,
    })
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

#[derive(Deserialize)]
struct SearchPayload {
    query: String,
}

#[derive(Deserialize)]
struct TranslatePayload {
    query: String,
    #[serde(default)]
    force_sentence: Option<bool>,
    #[serde(default)]
    target_lang: Option<String>,
}

#[derive(Deserialize)]
struct AiPayload {
    #[serde(default)]
    tasks: Vec<String>,
    query: String,
    #[serde(default)]
    context: Option<String>,
    #[serde(default)]
    profile_id: Option<String>,
}

#[derive(Deserialize)]
struct OpenPayload {
    query: String,
}

#[derive(Deserialize)]
struct VisionPayload {
    image_data_url: String,
    #[serde(default)]
    target_lang: Option<String>,
    #[serde(default)]
    engine: Option<String>,
    #[serde(default)]
    profile_id: Option<String>,
}

fn handle_connection(
    mut stream: TcpStream,
    token_lock: &RwLock<String>,
    backend: &Arc<dyn BridgeBackend>,
) {
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
    let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));

    let req = match read_http_request(&mut stream) {
        Ok(r) => r,
        Err(ParseError::Io) => return,
        Err(ParseError::PayloadTooLarge) => {
            let _ = write_json_response(
                &mut stream,
                413,
                "Payload Too Large",
                None,
                &serde_json::json!({ "error": "request exceeds size limit" }),
            );
            return;
        }
        Err(ParseError::BadRequest(msg)) => {
            let _ = write_json_response(
                &mut stream,
                400,
                "Bad Request",
                None,
                &serde_json::json!({ "error": msg }),
            );
            return;
        }
    };

    // Strict extension-only Origin enforcement on ALL endpoints (including OPTIONS and /v1/health).
    let cors_origin: Option<&str> = match req.headers.get("origin") {
        Some(origin) => {
            if !is_allowed_extension_origin(origin) {
                let _ = write_json_response(
                    &mut stream,
                    403,
                    "Forbidden",
                    None,
                    &serde_json::json!({ "error": "origin not allowed" }),
                );
                return;
            }
            Some(origin.as_str())
        }
        None => None,
    };

    if req.method == "OPTIONS" {
        let _ = write_empty_response(&mut stream, 204, "No Content", cors_origin);
        return;
    }

    // Public loopback health endpoint (no auth, leaks zero dictionary content).
    if req.method == "GET" && req.path == "/v1/health" {
        let sources = backend.source_count();
        let _ = write_json_response(
            &mut stream,
            200,
            "OK",
            cors_origin,
            &serde_json::json!({
                "ok": true,
                "version": API_VERSION,
                "sources": sources,
                "vision": true,
                "has_native_ocr": backend.has_native_ocr(),
            }),
        );
        return;
    }

    // All other endpoints require a valid Bearer token.
    let expected_token = match token_lock.read() {
        Ok(g) => g.clone(),
        Err(_) => {
            let _ = write_json_response(
                &mut stream,
                500,
                "Internal Server Error",
                cors_origin,
                &serde_json::json!({ "error": "bridge auth lock poisoned" }),
            );
            return;
        }
    };
    let supplied = req
        .headers
        .get("authorization")
        .and_then(|v| extract_bearer(v));
    let authorized = match supplied {
        Some(tok) if !expected_token.is_empty() => {
            constant_time_eq(tok.as_bytes(), expected_token.as_bytes())
        }
        _ => false,
    };
    if !authorized {
        let _ = write_json_response(
            &mut stream,
            401,
            "Unauthorized",
            cors_origin,
            &serde_json::json!({ "error": "missing or invalid bearer token" }),
        );
        return;
    }

    match (req.method.as_str(), req.path.as_str()) {
        ("POST", "/v1/search") => {
            let payload: SearchPayload = match serde_json::from_slice(&req.body) {
                Ok(p) => p,
                Err(_) => {
                    let _ = write_json_response(
                        &mut stream,
                        400,
                        "Bad Request",
                        cors_origin,
                        &serde_json::json!({ "error": "invalid JSON body; expected { query }" }),
                    );
                    return;
                }
            };
            let q = payload.query.trim();
            if q.is_empty() {
                let _ = write_json_response(
                    &mut stream,
                    400,
                    "Bad Request",
                    cors_origin,
                    &serde_json::json!({ "error": "query is required" }),
                );
                return;
            }
            let res = backend.search(q);
            let _ = write_json_response(&mut stream, 200, "OK", cors_origin, &res);
        }
        ("POST", "/v1/translate") => {
            let payload: TranslatePayload = match serde_json::from_slice(&req.body) {
                Ok(p) => p,
                Err(_) => {
                    let _ = write_json_response(
                        &mut stream,
                        400,
                        "Bad Request",
                        cors_origin,
                        &serde_json::json!({ "error": "invalid JSON body; expected { query, force_sentence? }" }),
                    );
                    return;
                }
            };
            let q = payload.query.trim();
            if q.is_empty() {
                let _ = write_json_response(
                    &mut stream,
                    400,
                    "Bad Request",
                    cors_origin,
                    &serde_json::json!({ "error": "query is required" }),
                );
                return;
            }
            let force = payload.force_sentence.unwrap_or(true);
            let res = backend.translate_with_target(q, force, payload.target_lang.as_deref());
            let _ = write_json_response(&mut stream, 200, "OK", cors_origin, &res);
        }
        ("POST", "/v1/ai") => {
            let payload: AiPayload = match serde_json::from_slice(&req.body) {
                Ok(p) => p,
                Err(_) => {
                    let _ = write_json_response(
                        &mut stream,
                        400,
                        "Bad Request",
                        cors_origin,
                        &serde_json::json!({ "error": "invalid JSON body; expected { tasks, query, context?, profile_id? }" }),
                    );
                    return;
                }
            };
            let q = payload.query.trim().to_owned();
            if q.is_empty() {
                let _ = write_json_response(
                    &mut stream,
                    400,
                    "Bad Request",
                    cors_origin,
                    &serde_json::json!({ "error": "query is required" }),
                );
                return;
            }
            match backend.ai_supplement(payload.tasks, q, payload.context, payload.profile_id) {
                Ok(res) => {
                    let _ = write_json_response(&mut stream, 200, "OK", cors_origin, &res);
                }
                Err(msg) => {
                    let _ = write_json_response(
                        &mut stream,
                        500,
                        "Internal Server Error",
                        cors_origin,
                        &serde_json::json!({ "error": msg }),
                    );
                }
            }
        }
        ("POST", "/v1/open") => {
            let payload: OpenPayload = match serde_json::from_slice(&req.body) {
                Ok(p) => p,
                Err(_) => {
                    let _ = write_json_response(
                        &mut stream,
                        400,
                        "Bad Request",
                        cors_origin,
                        &serde_json::json!({ "error": "invalid JSON body; expected { query }" }),
                    );
                    return;
                }
            };
            let q = payload.query.trim();
            if q.is_empty() {
                let _ = write_json_response(
                    &mut stream,
                    400,
                    "Bad Request",
                    cors_origin,
                    &serde_json::json!({ "error": "query is required" }),
                );
                return;
            }
            match backend.open_in_desktop(q) {
                Ok(()) => {
                    let _ = write_json_response(
                        &mut stream,
                        200,
                        "OK",
                        cors_origin,
                        &serde_json::json!({ "ok": true }),
                    );
                }
                Err(msg) => {
                    let _ = write_json_response(
                        &mut stream,
                        500,
                        "Internal Server Error",
                        cors_origin,
                        &serde_json::json!({ "error": msg }),
                    );
                }
            }
        }
        ("POST", "/v1/vision") => {
            let payload: VisionPayload = match serde_json::from_slice(&req.body) {
                Ok(p) => p,
                Err(_) => {
                    let _ = write_json_response(
                        &mut stream,
                        400,
                        "Bad Request",
                        cors_origin,
                        &serde_json::json!({ "error": "invalid JSON body; expected { image_data_url, target_lang?, engine?, profile_id? }" }),
                    );
                    return;
                }
            };
            let img = payload.image_data_url.trim().to_owned();
            if img.is_empty() {
                let _ = write_json_response(
                    &mut stream,
                    400,
                    "Bad Request",
                    cors_origin,
                    &serde_json::json!({ "error": "image_data_url is required" }),
                );
                return;
            }
            let target_lang = payload
                .target_lang
                .unwrap_or_else(|| "auto".to_owned());
            match backend.translate_photo(img, target_lang, payload.engine, payload.profile_id) {
                Ok(res) => {
                    let _ = write_json_response(&mut stream, 200, "OK", cors_origin, &res);
                }
                Err(msg) => {
                    let _ = write_json_response(
                        &mut stream,
                        500,
                        "Internal Server Error",
                        cors_origin,
                        &serde_json::json!({ "error": msg }),
                    );
                }
            }
        }
        _ => {
            let _ = write_json_response(
                &mut stream,
                404,
                "Not Found",
                cors_origin,
                &serde_json::json!({ "error": "endpoint not found" }),
            );
        }
    }
}

fn write_cors_headers(out: &mut String, cors_origin: Option<&str>) {
    if let Some(origin) = cors_origin {
        out.push_str("Access-Control-Allow-Origin: ");
        out.push_str(origin);
        out.push_str("\r\nVary: Origin\r\n");
        out.push_str("Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n");
        out.push_str("Access-Control-Allow-Headers: Authorization, Content-Type\r\n");
        out.push_str("Access-Control-Max-Age: 600\r\n");
    }
}

fn write_empty_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    cors_origin: Option<&str>,
) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Length: 0\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n"
    );
    write_cors_headers(&mut head, cors_origin);
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.flush()
}

fn write_json_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    cors_origin: Option<&str>,
    body: &serde_json::Value,
) -> std::io::Result<()> {
    let payload = serde_json::to_vec(body).unwrap_or_else(|_| b"{}".to_vec());
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n",
        payload.len()
    );
    write_cors_headers(&mut head, cors_origin);
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(&payload)?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct FakeBackend {
        sources: usize,
        opened: Mutex<Vec<String>>,
    }

    impl BridgeBackend for FakeBackend {
        fn source_count(&self) -> usize {
            self.sources
        }

        fn search(&self, query: &str) -> serde_json::Value {
            serde_json::json!({
                "hits": [{
                    "source_id": 1,
                    "source_name": "Synthetic Dict",
                    "headword": query,
                    "raw": format!("<entry>{query}</entry>"),
                    "structured": { "status": "structured", "senses": [] },
                    "redirect": "none",
                    "redirected_from": null,
                    "match_kind": "exact",
                    "matched_via": null
                }],
                "hidden_hits": 0,
                "source_errors": []
            })
        }

        fn translate(&self, query: &str, force_sentence: bool) -> serde_json::Value {
            serde_json::json!({
                "is_sentence": force_sentence,
                "tokens": [],
                "translation": {
                    "source": query,
                    "translation": "合成译文",
                    "segments": [],
                    "status": "translated",
                    "provider": "argos-local",
                    "provenance": "translation",
                    "network": "offline",
                    "message": null
                }
            })
        }

        fn ai_supplement(
            &self,
            tasks: Vec<String>,
            query: String,
            _context: Option<String>,
            _profile_id: Option<String>,
        ) -> Result<serde_json::Value, String> {
            Ok(serde_json::json!({
                "status": "not_configured",
                "provenance": "ai-supplement",
                "profile_name": "Gemini",
                "model": "",
                "tasks": tasks,
                "output": null,
                "message": format!("No model configured for {query}"),
                "cached": false
            }))
        }

        fn open_in_desktop(&self, query: &str) -> Result<(), String> {
            self.opened.lock().unwrap().push(query.to_owned());
            Ok(())
        }
    }

    fn send_raw_http(port: u16, raw_req: &str) -> (u16, HashMap<String, String>, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect loopback");
        stream.write_all(raw_req.as_bytes()).expect("write req");
        stream.flush().expect("flush");
        let mut resp = Vec::new();
        stream.read_to_end(&mut resp).expect("read resp");
        let text = String::from_utf8(resp).expect("utf-8 response");
        let (head, body) = text.split_once("\r\n\r\n").expect("http separator");
        let mut lines = head.split("\r\n");
        let status_line = lines.next().expect("status line");
        let code: u16 = status_line
            .split_whitespace()
            .nth(1)
            .expect("status code")
            .parse()
            .expect("u16 code");
        let mut headers = HashMap::new();
        for l in lines {
            if let Some((k, v)) = l.split_once(':') {
                headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
            }
        }
        (code, headers, body.to_owned())
    }

    #[test]
    fn validates_allowed_extension_origins_only() {
        assert!(is_allowed_extension_origin(
            "chrome-extension://abcdefghijklmnopabcdefghijklmnop"
        ));
        assert!(is_allowed_extension_origin(
            "safari-web-extension://12345678-ABCD-1234-ABCD-1234567890AB"
        ));
        assert!(is_allowed_extension_origin(
            "moz-extension://a1b2c3d4-e5f6-7890-abcd-ef1234567890"
        ));

        assert!(!is_allowed_extension_origin("https://evil.com"));
        assert!(!is_allowed_extension_origin("http://127.0.0.1:3000"));
        assert!(!is_allowed_extension_origin("http://localhost:8080"));
        assert!(!is_allowed_extension_origin("null"));
        assert!(!is_allowed_extension_origin("file://"));
        assert!(!is_allowed_extension_origin("chrome-extension://"));
        assert!(!is_allowed_extension_origin("chrome-extension://abc/evil"));
        assert!(!is_allowed_extension_origin("chrome-extension://abc\r\nX-Injected: 1"));
    }

    #[test]
    fn generates_random_64_hex_tokens() {
        let t1 = generate_token().expect("token 1");
        let t2 = generate_token().expect("token 2");
        assert!(is_valid_token(&t1));
        assert!(is_valid_token(&t2));
        assert_ne!(t1, t2);
        assert!(constant_time_eq(t1.as_bytes(), t1.as_bytes()));
        assert!(!constant_time_eq(t1.as_bytes(), t2.as_bytes()));
    }

    #[test]
    fn loopback_bridge_enforces_auth_origin_and_endpoints() {
        let token = generate_token().expect("token");
        let backend = Arc::new(FakeBackend {
            sources: 2,
            opened: Mutex::new(Vec::new()),
        });
        let mut server =
            BridgeServer::start(0, token.clone(), Arc::clone(&backend) as Arc<dyn BridgeBackend>)
                .expect("start loopback bridge");
        let port = server.port();

        // 1. /v1/health succeeds without auth and leaks no dictionary data
        let (code, headers, body) = send_raw_http(
            port,
            "GET /v1/health HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: chrome-extension://testext123\r\n\r\n",
        );
        assert_eq!(code, 200);
        assert_eq!(
            headers.get("access-control-allow-origin").map(String::as_str),
            Some("chrome-extension://testext123")
        );
        let health: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(health["ok"], true);
        assert_eq!(health["sources"], 2);
        assert_eq!(health["version"], API_VERSION);

        // 2. Non-extension Origin (https://evil.com) gets 403 on health, OPTIONS, and POST even with token
        let (code, headers, _) = send_raw_http(
            port,
            "GET /v1/health HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://evil.com\r\n\r\n",
        );
        assert_eq!(code, 403);
        assert!(!headers.contains_key("access-control-allow-origin"));

        let (code, _, _) = send_raw_http(
            port,
            "OPTIONS /v1/search HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://evil.com\r\n\r\n",
        );
        assert_eq!(code, 403);

        let search_body = r#"{"query":"back out of"}"#;
        let (code, _, _) = send_raw_http(
            port,
            &format!(
                "POST /v1/search HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://evil.com\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{search_body}",
                search_body.len()
            ),
        );
        assert_eq!(code, 403);

        // 3. Valid Safari extension OPTIONS preflight returns 204 + CORS headers
        let (code, headers, _) = send_raw_http(
            port,
            "OPTIONS /v1/search HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: safari-web-extension://1234-ABCD\r\n\r\n",
        );
        assert_eq!(code, 204);
        assert_eq!(
            headers.get("access-control-allow-origin").map(String::as_str),
            Some("safari-web-extension://1234-ABCD")
        );

        // 4. Missing or wrong Bearer token returns 401
        let (code, _, _) = send_raw_http(
            port,
            &format!(
                "POST /v1/search HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: chrome-extension://testext123\r\nContent-Length: {}\r\n\r\n{search_body}",
                search_body.len()
            ),
        );
        assert_eq!(code, 401);

        let (code, _, _) = send_raw_http(
            port,
            &format!(
                "POST /v1/search HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: chrome-extension://testext123\r\nAuthorization: Bearer wrongtoken\r\nContent-Length: {}\r\n\r\n{search_body}",
                search_body.len()
            ),
        );
        assert_eq!(code, 401);

        // 5. Authorized /v1/search returns 200 with structured + raw hit
        let (code, _, body) = send_raw_http(
            port,
            &format!(
                "POST /v1/search HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: chrome-extension://testext123\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{search_body}",
                search_body.len()
            ),
        );
        assert_eq!(code, 200);
        let search_json: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(search_json["hits"][0]["headword"], "back out of");
        assert_eq!(search_json["hits"][0]["match_kind"], "exact");

        // 6. Authorized /v1/translate returns 200
        let tr_body = r#"{"query":"She decided to back out of the deal.","force_sentence":true}"#;
        let (code, _, body) = send_raw_http(
            port,
            &format!(
                "POST /v1/translate HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: chrome-extension://testext123\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{tr_body}",
                tr_body.len()
            ),
        );
        assert_eq!(code, 200);
        let tr_json: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(tr_json["is_sentence"], true);
        assert_eq!(tr_json["translation"]["status"], "translated");
        assert_eq!(tr_json["translation"]["network"], "offline");

        // 7. Authorized /v1/ai returns 200
        let ai_body = r#"{"tasks":["term"],"query":"back out of","context":null,"profile_id":null}"#;
        let (code, _, body) = send_raw_http(
            port,
            &format!(
                "POST /v1/ai HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: chrome-extension://testext123\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{ai_body}",
                ai_body.len()
            ),
        );
        assert_eq!(code, 200);
        let ai_json: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(ai_json["provenance"], "ai-supplement");

        // 8. Authorized /v1/open invokes desktop open callback
        let open_body = r#"{"query":"back out of"}"#;
        let (code, _, body) = send_raw_http(
            port,
            &format!(
                "POST /v1/open HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: chrome-extension://testext123\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{open_body}",
                open_body.len()
            ),
        );
        assert_eq!(code, 200);
        let open_json: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(open_json["ok"], true);
        assert_eq!(*backend.opened.lock().unwrap(), vec!["back out of".to_owned()]);

        // 9. Live token rotation invalidates old token and accepts new token
        let new_token = generate_token().expect("new token");
        server.update_token(new_token.clone());
        let (code, _, _) = send_raw_http(
            port,
            &format!(
                "POST /v1/search HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{search_body}",
                search_body.len()
            ),
        );
        assert_eq!(code, 401);
        let (code, _, _) = send_raw_http(
            port,
            &format!(
                "POST /v1/search HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {new_token}\r\nContent-Length: {}\r\n\r\n{search_body}",
                search_body.len()
            ),
        );
        assert_eq!(code, 200);

        // 10. Oversized body gets 413
        let (code, _, _) = send_raw_http(
            port,
            &format!(
                "POST /v1/search HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {new_token}\r\nContent-Length: {}\r\n\r\n",
                MAX_BODY_BYTES + 1
            ),
        );
        assert_eq!(code, 413);

        server.stop();
    }

    #[test]
    fn settings_default_disabled_and_persist_atomically() {
        let dir = std::env::temp_dir().join(format!("hy-bridge-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("bridge.json");

        let cfg = load_or_init_settings(&path);
        assert!(!cfg.enabled);
        assert_eq!(cfg.port, DEFAULT_PORT);
        assert!(is_valid_token(&cfg.token));
        assert!(path.exists());

        // Reloading reuses the same generated token
        let reloaded = load_or_init_settings(&path);
        assert_eq!(reloaded, cfg);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
