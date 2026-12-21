//! Pure-Rust HTTP/HTTPS and SSE streaming client (`reqwest` + `rustls`/`ring` + `webpki-roots`).
//!
//! Replaces `curl` subprocess calls across desktop and mobile (iOS & Android),
//! avoiding subprocess restrictions on iOS/Android and avoiding `rustls-platform-verifier`
//! JNI initialization panics on Android by explicitly using `webpki-roots`.

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// Returns true for loopback, RFC-1918 LAN, Docker host, or `.local` mDNS HTTP endpoints.
/// Used to bypass system proxies and allow optional API keys for local/LAN LLM servers.
pub fn is_local_or_lan_endpoint(url: &str) -> bool {
    let low = url.trim().to_ascii_lowercase();
    let Some(rest) = low.strip_prefix("http://") else {
        return false;
    };
    let host_port = rest.split('/').next().unwrap_or("");
    let host = if host_port.starts_with('[') {
        host_port
            .split(']')
            .next()
            .map(|h| format!("{h}]"))
            .unwrap_or_default()
    } else {
        host_port.split(':').next().unwrap_or("").to_owned()
    };

    if matches!(
        host.as_str(),
        "127.0.0.1" | "localhost" | "[::1]" | "0.0.0.0" | "host.docker.internal"
    ) {
        return true;
    }
    if host.starts_with("192.168.") || host.starts_with("10.") || host.ends_with(".local") {
        return true;
    }
    if let Some(after_172) = host.strip_prefix("172.") {
        if let Some(octet) = after_172.split('.').next().and_then(|s| s.parse::<u8>().ok()) {
            if (16..=31).contains(&octet) {
                return true;
            }
        }
    }
    false
}

fn runtime() -> Result<&'static tokio::runtime::Runtime, String> {
    static RT: OnceLock<Result<tokio::runtime::Runtime, String>> = OnceLock::new();
    match RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("hy-http")
            .enable_all()
            .build()
            .map_err(|e| format!("Failed to initialize HTTP runtime: {e}"))
    }) {
        Ok(rt) => Ok(rt),
        Err(e) => Err(e.clone()),
    }
}

#[allow(deprecated)]
fn build_tls_config() -> rustls::ClientConfig {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let _ = rustls::crypto::ring::default_provider().install_default();
    let root_store = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let mut cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("rustls default protocol versions")
        .with_root_certificates(root_store)
        .with_no_client_auth();
    cfg.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    cfg
}

fn strip_url_queries(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(scheme_idx) = rest.find("http://").or_else(|| rest.find("https://")) {
        out.push_str(&rest[..scheme_idx]);
        let after_scheme = &rest[scheme_idx..];
        let url_end = after_scheme
            .find(|c: char| c.is_whitespace() || matches!(c, ')' | ']' | '"' | '\'' | ','))
            .unwrap_or(after_scheme.len());
        let url_part = &after_scheme[..url_end];
        if let Some(q_idx) = url_part.find('?') {
            out.push_str(&url_part[..q_idx]);
        } else {
            out.push_str(url_part);
        }
        rest = &after_scheme[url_end..];
    }
    out.push_str(rest);
    out
}

/// Returns a concise, URL-query-free root cause string for a `reqwest::Error`.
pub fn describe_reqwest_error(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        return "request timed out".to_owned();
    }
    let mut deepest: Option<String> = None;
    let mut src: Option<&dyn std::error::Error> = std::error::Error::source(e);
    while let Some(inner) = src {
        let msg = inner.to_string();
        if !msg.trim().is_empty() {
            deepest = Some(msg);
        }
        src = inner.source();
    }
    let raw = deepest.unwrap_or_else(|| {
        if e.is_connect() {
            "connection error".to_owned()
        } else {
            e.to_string()
        }
    });
    let cleaned = strip_url_queries(raw.trim());
    if cleaned.is_empty() {
        "connection error".to_owned()
    } else {
        cleaned
    }
}

/// Client builder shared by every platform (and by the regression tests, so they
/// exercise the exact TLS configuration the mobile apps ship).
fn base_client_builder() -> reqwest::ClientBuilder {
    let builder = reqwest::Client::builder();
    // Apple-native TLS avoids the HTTP 429 response Google Free returns to the
    // rustls client on iOS; Android still needs the explicit webpki roots.
    #[cfg(target_os = "ios")]
    let builder = builder.use_native_tls();
    #[cfg(not(target_os = "ios"))]
    let builder = builder.use_preconfigured_tls(build_tls_config());
    builder
        .connect_timeout(Duration::from_secs(15))
        .tcp_keepalive(Duration::from_secs(30))
}

fn build_client(no_proxy: bool) -> Result<reqwest::Client, String> {
    let mut builder = base_client_builder();
    if no_proxy {
        builder = builder.no_proxy();
    } else {
        // reqwest's system-proxy feature reads OS settings on macOS/Windows,
        // but only environment variables on iOS. Tauri apps normally have no
        // proxy environment, so honor the iPhone's manual Wi-Fi proxy here.
        #[cfg(target_os = "ios")]
        if !ios_proxy::has_proxy_environment() {
            builder = builder.proxy(reqwest::Proxy::custom(ios_proxy::for_url));
        }
    }
    builder
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))
}

/// Builds the proxy URL for an OS-reported manual proxy.
///
/// CFNetwork's `kCFProxyTypeHTTP` and `kCFProxyTypeHTTPS` both describe a
/// *plaintext* HTTP proxy: the "HTTPS" variant only says the proxy accepts
/// `CONNECT` for `https://` destinations. The client must therefore always
/// speak plain HTTP to the proxy (scheme `http://`) and tunnel the TLS session
/// to the destination through `CONNECT`. Using an `https://` proxy scheme makes
/// the app start a TLS handshake with the proxy port itself, which such proxies
/// reject (observed on iOS as `received fatal alert: UnsupportedCertificate` or
/// a connection reset).
pub(crate) fn manual_proxy_url(host: &str, port: i32) -> Option<reqwest::Url> {
    if !(1..=65535).contains(&port) || host.trim().is_empty() {
        return None;
    }
    let mut proxy = reqwest::Url::parse(&format!("http://localhost:{port}")).ok()?;
    proxy.set_host(Some(host.trim())).ok()?;
    Some(proxy)
}

#[cfg(target_os = "ios")]
mod ios_proxy {
    use std::ffi::c_void;

    type CFRef = *const c_void;
    const UTF8: u32 = 0x0800_0100;
    const SINT32: i32 = 3;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(value: CFRef);
        fn CFEqual(left: CFRef, right: CFRef) -> u8;
        fn CFURLCreateWithBytes(
            allocator: CFRef,
            bytes: *const u8,
            length: isize,
            encoding: u32,
            base_url: CFRef,
        ) -> CFRef;
        fn CFArrayGetCount(array: CFRef) -> isize;
        fn CFArrayGetValueAtIndex(array: CFRef, index: isize) -> CFRef;
        fn CFDictionaryGetValue(dict: CFRef, key: CFRef) -> CFRef;
        fn CFStringGetCString(value: CFRef, buffer: *mut i8, length: isize, encoding: u32) -> u8;
        fn CFNumberGetValue(number: CFRef, number_type: i32, value: *mut c_void) -> u8;
    }

    #[link(name = "CFNetwork", kind = "framework")]
    unsafe extern "C" {
        static kCFProxyTypeKey: CFRef;
        static kCFProxyTypeHTTP: CFRef;
        static kCFProxyTypeHTTPS: CFRef;
        static kCFProxyHostNameKey: CFRef;
        static kCFProxyPortNumberKey: CFRef;
        fn CFNetworkCopySystemProxySettings() -> CFRef;
        fn CFNetworkCopyProxiesForURL(url: CFRef, settings: CFRef) -> CFRef;
    }

    struct Owned(CFRef);
    impl Drop for Owned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) };
            }
        }
    }

    pub(super) fn has_proxy_environment() -> bool {
        [
            "ALL_PROXY", "all_proxy", "HTTP_PROXY", "http_proxy", "HTTPS_PROXY", "https_proxy",
        ]
        .iter()
        .any(|name| std::env::var_os(name).is_some())
    }

    fn cf_string(value: CFRef) -> Option<String> {
        if value.is_null() {
            return None;
        }
        let mut bytes = vec![0i8; 4096];
        if unsafe { CFStringGetCString(value, bytes.as_mut_ptr(), bytes.len() as isize, UTF8) } == 0 {
            return None;
        }
        let end = bytes.iter().position(|&b| b == 0)?;
        String::from_utf8(bytes[..end].iter().map(|&b| b as u8).collect()).ok()
    }

    /// Resolve a manual iOS system proxy for each destination, so changes in
    /// Wi-Fi settings are picked up without restarting the application.
    pub(super) fn for_url(url: &reqwest::Url) -> Option<reqwest::Url> {
        let raw = url.as_str().as_bytes();
        let cf_url = Owned(unsafe {
            CFURLCreateWithBytes(
                std::ptr::null(), raw.as_ptr(), raw.len() as isize, UTF8, std::ptr::null(),
            )
        });
        if cf_url.0.is_null() {
            return None;
        }
        let settings = Owned(unsafe { CFNetworkCopySystemProxySettings() });
        if settings.0.is_null() {
            return None;
        }
        let proxies = Owned(unsafe { CFNetworkCopyProxiesForURL(cf_url.0, settings.0) });
        if proxies.0.is_null() || unsafe { CFArrayGetCount(proxies.0) } == 0 {
            return None;
        }
        let first = unsafe { CFArrayGetValueAtIndex(proxies.0, 0) };
        if first.is_null() {
            return None;
        }
        let kind = unsafe { CFDictionaryGetValue(first, kCFProxyTypeKey) };
        // Both kinds are plaintext HTTP proxies; see `manual_proxy_url`.
        let is_http_proxy = !kind.is_null()
            && (unsafe { CFEqual(kind, kCFProxyTypeHTTP) } != 0
                || unsafe { CFEqual(kind, kCFProxyTypeHTTPS) } != 0);
        if !is_http_proxy {
            // Direct, PAC and SOCKS configurations need no manual HTTP proxy here.
            return None;
        }
        let host = cf_string(unsafe { CFDictionaryGetValue(first, kCFProxyHostNameKey) })?;
        let port_ref = unsafe { CFDictionaryGetValue(first, kCFProxyPortNumberKey) };
        let mut port = 0i32;
        if port_ref.is_null()
            || unsafe { CFNumberGetValue(port_ref, SINT32, (&mut port as *mut i32).cast()) } == 0
            || !(1..=65535).contains(&port)
        {
            return None;
        }
        super::manual_proxy_url(&host, port)
    }
}

fn client(no_proxy: bool) -> Result<&'static reqwest::Client, String> {
    static LOCAL_CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    static REMOTE_CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    let slot = if no_proxy { &LOCAL_CLIENT } else { &REMOTE_CLIENT };
    match slot.get_or_init(|| build_client(no_proxy)) {
        Ok(c) => Ok(c),
        Err(e) => Err(e.clone()),
    }
}

fn build_headers(headers: &[(&str, &str)]) -> Result<HeaderMap, String> {
    let mut map = HeaderMap::new();
    for &(k, v) in headers {
        let name = HeaderName::from_bytes(k.as_bytes())
            .map_err(|e| format!("Invalid header name `{k}`: {e}"))?;
        let val = HeaderValue::from_str(v)
            .map_err(|e| format!("Invalid header value for `{k}`: {e}"))?;
        map.insert(name, val);
    }
    Ok(map)
}

/// Performs an HTTP(S) GET request and returns `(status, body)`.
pub fn get_bytes(
    url: &str,
    headers: &[(&str, &str)],
    timeout_secs: u64,
    no_proxy: bool,
) -> Result<HttpResponse, String> {
    let c = client(no_proxy)?;
    let hdrs = build_headers(headers)?;
    let url = url.to_owned();
    let timeout = Duration::from_secs(timeout_secs.max(1));

    runtime()?.block_on(async move {
        let resp = c
            .get(&url)
            .headers(hdrs)
            .timeout(timeout)
            .send()
            .await
            .map_err(|e| format!("HTTP GET error: {}", describe_reqwest_error(&e)))?;
        let status = resp.status().as_u16();
        let body = resp
            .bytes()
            .await
            .map_err(|e| format!("HTTP response read error: {}", describe_reqwest_error(&e)))?
            .to_vec();
        Ok(HttpResponse { status, body })
    })
}

/// Performs an HTTP(S) POST with a JSON body and returns `(status, body)`.
pub fn post_json(
    url: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    timeout_secs: u64,
    no_proxy: bool,
) -> Result<HttpResponse, String> {
    let c = client(no_proxy)?;
    let mut hdrs = build_headers(headers)?;
    hdrs.entry(reqwest::header::CONTENT_TYPE)
        .or_insert_with(|| HeaderValue::from_static("application/json"));
    let url = url.to_owned();
    let payload = body.to_vec();
    let timeout = Duration::from_secs(timeout_secs.max(1));

    runtime()?.block_on(async move {
        let resp = c
            .post(&url)
            .headers(hdrs)
            .timeout(timeout)
            .body(payload)
            .send()
            .await
            .map_err(|e| format!("HTTP POST error: {}", describe_reqwest_error(&e)))?;
        let status = resp.status().as_u16();
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("HTTP response read error: {}", describe_reqwest_error(&e)))?
            .to_vec();
        Ok(HttpResponse {
            status,
            body: bytes,
        })
    })
}

/// Incremental line splitter for SSE byte chunks.
struct LineBuffer {
    pending: Vec<u8>,
}

impl LineBuffer {
    fn new() -> Self {
        Self {
            pending: Vec::new(),
        }
    }

    fn push_chunk<F>(&mut self, chunk: &[u8], on_line: &mut F)
    where
        F: FnMut(&str),
    {
        self.pending.extend_from_slice(chunk);
        while let Some(pos) = self.pending.iter().position(|&b| b == b'\n') {
            let mut line_bytes = self.pending.drain(..=pos).collect::<Vec<u8>>();
            if line_bytes.last() == Some(&b'\n') {
                line_bytes.pop();
            }
            if line_bytes.last() == Some(&b'\r') {
                line_bytes.pop();
            }
            let line = String::from_utf8_lossy(&line_bytes);
            on_line(&line);
        }
    }

    fn finish<F>(&mut self, on_line: &mut F)
    where
        F: FnMut(&str),
    {
        if !self.pending.is_empty() {
            if self.pending.last() == Some(&b'\r') {
                self.pending.pop();
            }
            let line = String::from_utf8_lossy(&self.pending);
            on_line(&line);
            self.pending.clear();
        }
    }
}

/// Performs an HTTP(S) POST with a JSON body and streams response lines incrementally.
/// Returns the HTTP status code once the response stream finishes.
pub fn post_sse_lines<F>(
    url: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    timeout_secs: u64,
    no_proxy: bool,
    mut on_line: F,
) -> Result<u16, String>
where
    F: FnMut(&str),
{
    let c = client(no_proxy)?;
    let mut hdrs = build_headers(headers)?;
    hdrs.entry(reqwest::header::CONTENT_TYPE)
        .or_insert_with(|| HeaderValue::from_static("application/json"));
    hdrs.entry(reqwest::header::ACCEPT)
        .or_insert_with(|| HeaderValue::from_static("text/event-stream"));
    let url = url.to_owned();
    let payload = body.to_vec();
    let timeout = Duration::from_secs(timeout_secs.max(1));

    runtime()?.block_on(async move {
        let mut resp = c
            .post(&url)
            .headers(hdrs)
            .timeout(timeout)
            .body(payload)
            .send()
            .await
            .map_err(|e| format!("HTTP stream request error: {}", describe_reqwest_error(&e)))?;
        let status = resp.status().as_u16();
        let mut lines = LineBuffer::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| format!("HTTP stream read error: {}", describe_reqwest_error(&e)))?
        {
            lines.push_chunk(&chunk, &mut on_line);
        }
        lines.finish(&mut on_line);
        Ok(status)
    })
}

pub const DOWNLOAD_CANCELLED_ERR: &str = "Download cancelled";

#[derive(Debug, Clone, Copy)]
struct DownloadPolicy {
    idle_timeout: Duration,
    request_timeout: Duration,
    max_zero_progress_retries: usize,
    max_attempts: usize,
    progress_reset_bytes: u64,
    backoff_base_ms: u64,
    backoff_cap_ms: u64,
}

impl DownloadPolicy {
    fn production(idle_timeout_secs: u64) -> Self {
        let idle_timeout = Duration::from_secs(idle_timeout_secs.max(5));
        Self {
            idle_timeout,
            request_timeout: idle_timeout,
            max_zero_progress_retries: 5,
            max_attempts: 20,
            progress_reset_bytes: 1024 * 1024,
            backoff_base_ms: 1000,
            backoff_cap_ms: 8000,
        }
    }

    // Argos and voice models support mirror/multi-host failover. Move to the
    // next host promptly when a connection produces no bytes, while retaining
    // the longer idle allowance once a large model is streaming.
    fn argos_model() -> Self {
        Self {
            idle_timeout: Duration::from_secs(45),
            request_timeout: Duration::from_secs(15),
            max_zero_progress_retries: 1,
            max_attempts: 20,
            progress_reset_bytes: 1024 * 1024,
            backoff_base_ms: 1000,
            backoff_cap_ms: 8000,
        }
    }

    fn backoff_for(&self, consecutive_failures: usize) -> Duration {
        let shift = consecutive_failures.saturating_sub(1).min(10) as u32;
        let ms = self
            .backoff_base_ms
            .saturating_mul(1u64 << shift)
            .min(self.backoff_cap_ms);
        Duration::from_millis(ms)
    }
}

enum AwaitOutcome<T> {
    Ready(T),
    TimedOut,
    Cancelled,
}

async fn await_with_timeout_and_cancel<T, F>(
    fut: F,
    idle_timeout: Duration,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> AwaitOutcome<T>
where
    F: std::future::Future<Output = T>,
{
    let deadline = tokio::time::Instant::now() + idle_timeout;
    let mut fut = Box::pin(fut);
    loop {
        if cancel.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
            return AwaitOutcome::Cancelled;
        }
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return AwaitOutcome::TimedOut;
        }
        let remaining = deadline - now;
        let slice = if cancel.is_some() {
            remaining.min(Duration::from_millis(100))
        } else {
            remaining
        };
        match tokio::time::timeout(slice, fut.as_mut()).await {
            Ok(val) => return AwaitOutcome::Ready(val),
            Err(_) => {
                if tokio::time::Instant::now() >= deadline {
                    if cancel.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
                        return AwaitOutcome::Cancelled;
                    }
                    return AwaitOutcome::TimedOut;
                }
            }
        }
    }
}

async fn sleep_or_cancel(
    duration: Duration,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Result<(), String> {
    let deadline = tokio::time::Instant::now() + duration;
    loop {
        if cancel.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed)) {
            return Err(DOWNLOAD_CANCELLED_ERR.to_owned());
        }
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return Ok(());
        }
        let step = (deadline - now).min(Duration::from_millis(50));
        tokio::time::sleep(step).await;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParsedContentRange {
    Range {
        start: u64,
        end: u64,
        total: Option<u64>,
    },
    Unsatisfied {
        total: u64,
    },
}

fn parse_content_range(header: &str) -> Option<ParsedContentRange> {
    let trimmed = header.trim();
    if trimmed.len() < 6 || !trimmed[..5].eq_ignore_ascii_case("bytes") {
        return None;
    }
    if !trimmed.as_bytes()[5].is_ascii_whitespace() {
        return None;
    }
    let rest = trimmed[5..].trim_start();
    let (range_part, total_part) = rest.split_once('/')?;
    let range_part = range_part.trim();
    let total_part = total_part.trim();
    if range_part == "*" {
        let total = total_part.parse::<u64>().ok()?;
        return Some(ParsedContentRange::Unsatisfied { total });
    }
    let (start_s, end_s) = range_part.split_once('-')?;
    let start = start_s.trim().parse::<u64>().ok()?;
    let end = end_s.trim().parse::<u64>().ok()?;
    if end < start {
        return None;
    }
    let total = if total_part == "*" {
        None
    } else {
        let t = total_part.parse::<u64>().ok()?;
        if end >= t {
            return None;
        }
        Some(t)
    };
    Some(ParsedContentRange::Range { start, end, total })
}

fn strong_etag(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(reqwest::header::ETAG)?.to_str().ok()?.trim();
    if raw.is_empty() || raw.starts_with("W/") || raw.starts_with("w/") {
        return None;
    }
    Some(raw.to_owned())
}

fn is_retryable_reqwest_error(e: &reqwest::Error) -> bool {
    if e.is_builder() || e.is_redirect() {
        return false;
    }
    let low = describe_reqwest_error(e).to_ascii_lowercase();
    if low.contains("certificate")
        || low.contains("unknownissuer")
        || low.contains("badsignature")
        || low.contains("invalid url")
    {
        return false;
    }
    true
}

fn is_retryable_http_status(code: u16) -> bool {
    matches!(code, 408 | 429 | 500 | 502 | 503 | 504)
}

/// Streams an HTTP(S) GET response directly to `dest` on disk while invoking `on_progress`
/// with `(downloaded_bytes, total_bytes)` and computing a full-file SHA-256 hex digest.
///
/// Uses per-operation idle read timeouts (`idle_timeout_secs` on response headers and on each
/// received chunk) rather than a cumulative wall-clock deadline, and automatically resumes
/// partial files across transient disconnects/timeouts via HTTP `Range` + `If-Range`.
/// When `cancel` is set to `true`, aborts promptly (<= 100 ms), deletes the partial file,
/// and returns `DOWNLOAD_CANCELLED_ERR`.
pub fn download_to_file_with_progress<F>(
    url: &str,
    dest: &std::path::Path,
    idle_timeout_secs: u64,
    max_bytes: u64,
    no_proxy: bool,
    required_final_url: Option<&str>,
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    on_progress: F,
) -> Result<(u64, String), String>
where
    F: FnMut(u64, Option<u64>),
{
    download_to_file_with_policy(
        url,
        dest,
        DownloadPolicy::production(idle_timeout_secs),
        max_bytes,
        no_proxy,
        required_final_url,
        cancel,
        on_progress,
    )
}

/// Model download policy: allow a long streaming idle period (45 s) once bytes
/// flow, but bound an unresponsive host (15 s request/first-byte timeout, 1
/// zero-progress retry) so multi-host / mirror callers fail over promptly.
pub fn download_argos_model_with_progress<F>(
    url: &str,
    dest: &std::path::Path,
    max_bytes: u64,
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    on_progress: F,
) -> Result<(u64, String), String>
where
    F: FnMut(u64, Option<u64>),
{
    download_to_file_with_policy(
        url,
        dest,
        DownloadPolicy::argos_model(),
        max_bytes,
        false,
        None,
        cancel,
        on_progress,
    )
}

#[allow(clippy::too_many_arguments)]
fn download_to_file_with_policy<F>(
    url: &str,
    dest: &std::path::Path,
    policy: DownloadPolicy,
    max_bytes: u64,
    no_proxy: bool,
    required_final_url: Option<&str>,
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    mut on_progress: F,
) -> Result<(u64, String), String>
where
    F: FnMut(u64, Option<u64>),
{
    use std::io::{BufWriter, Seek, SeekFrom, Write};
    use std::sync::atomic::Ordering;

    let is_cancelled = |flag: Option<&std::sync::atomic::AtomicBool>| {
        flag.is_some_and(|f| f.load(Ordering::Relaxed))
    };
    if is_cancelled(cancel.as_deref()) {
        let _ = std::fs::remove_file(dest);
        return Err(DOWNLOAD_CANCELLED_ERR.to_owned());
    }

    let c = client(no_proxy)?;
    let url = url.to_owned();
    let required_final_url = required_final_url.map(str::to_owned);
    let dest = dest.to_path_buf();

    runtime()?.block_on(async move {
        let mut saved_etag: Option<String> = None;
        let mut expected_total: Option<u64> = None;
        let mut attempt: usize = 0;
        let mut consecutive_no_progress: usize = 0;

        enum AttemptOutcome {
            Done((u64, String)),
            Retry { err: String, progress: u64 },
        }

        loop {
            if is_cancelled(cancel.as_deref()) {
                let _ = std::fs::remove_file(&dest);
                return Err(DOWNLOAD_CANCELLED_ERR.to_owned());
            }
            attempt += 1;

            let mut existing_len = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
            if existing_len > max_bytes {
                let _ = std::fs::remove_file(&dest);
                existing_len = 0;
                saved_etag = None;
                expected_total = None;
            }

            let outcome: AttemptOutcome = 'attempt: {
                let mut req = c.get(&url);
                if existing_len > 0 {
                    req = req.header(reqwest::header::RANGE, format!("bytes={existing_len}-"));
                    if let Some(ref etag) = saved_etag {
                        req = req.header(reqwest::header::IF_RANGE, etag.as_str());
                    }
                }

                let mut resp = match await_with_timeout_and_cancel(
                    req.send(),
                    policy.request_timeout,
                    cancel.as_deref(),
                )
                .await
                {
                    AwaitOutcome::Cancelled => {
                        let _ = std::fs::remove_file(&dest);
                        return Err(DOWNLOAD_CANCELLED_ERR.to_owned());
                    }
                    AwaitOutcome::TimedOut => {
                        break 'attempt AttemptOutcome::Retry {
                            err: "Download request failed: idle read timeout".to_owned(),
                            progress: 0,
                        };
                    }
                    AwaitOutcome::Ready(Ok(r)) => r,
                    AwaitOutcome::Ready(Err(e)) => {
                        let msg = format!("Download request failed: {}", describe_reqwest_error(&e));
                        if is_retryable_reqwest_error(&e) {
                            break 'attempt AttemptOutcome::Retry {
                                err: msg,
                                progress: 0,
                            };
                        }
                        return Err(msg);
                    }
                };

                if required_final_url
                    .as_deref()
                    .is_some_and(|expected| resp.url().as_str() != expected)
                {
                    return Err("Dictionary download redirected away from its official source".to_owned());
                }

                let status = resp.status();
                let code = status.as_u16();

                if code == reqwest::StatusCode::RANGE_NOT_SATISFIABLE.as_u16() {
                    let parsed = resp
                        .headers()
                        .get(reqwest::header::CONTENT_RANGE)
                        .and_then(|v| v.to_str().ok())
                        .and_then(parse_content_range);
                    if let Some(ParsedContentRange::Unsatisfied { total }) = parsed {
                        if existing_len > 0 && existing_len == total {
                            if total > max_bytes {
                                let _ = std::fs::remove_file(&dest);
                                return Err(format!(
                                    "Pack exceeds maximum allowed size ({max_bytes} bytes)"
                                ));
                            }
                            on_progress(existing_len, Some(total));
                            let sha = crate::dict_packs::Sha256::hash_file(&dest)?;
                            break 'attempt AttemptOutcome::Done((existing_len, sha));
                        }
                    }
                    if existing_len == 0 {
                        return Err("Download failed with HTTP 416".to_owned());
                    }
                    // Stale or oversized partial file on disk; reset and restart cleanly from 0.
                    let _ = std::fs::remove_file(&dest);
                    saved_etag = None;
                    expected_total = None;
                    break 'attempt AttemptOutcome::Retry {
                        err: "Download range not satisfiable; restarting from byte 0".to_owned(),
                        progress: 0,
                    };
                }

                if !status.is_success() {
                    let msg = format!("Download failed with HTTP {code}");
                    if is_retryable_http_status(code) {
                        break 'attempt AttemptOutcome::Retry {
                            err: msg,
                            progress: 0,
                        };
                    }
                    return Err(msg);
                }

                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("Failed to create dir: {e}"))?;
                }

                let (file, mut downloaded, need_full_file_hash) =
                    if code == reqwest::StatusCode::PARTIAL_CONTENT.as_u16() {
                        let parsed = resp
                            .headers()
                            .get(reqwest::header::CONTENT_RANGE)
                            .and_then(|v| v.to_str().ok())
                            .and_then(parse_content_range);
                        let Some(ParsedContentRange::Range { start, end, total }) = parsed else {
                            let _ = std::fs::remove_file(&dest);
                            saved_etag = None;
                            expected_total = None;
                            break 'attempt AttemptOutcome::Retry {
                                err: "Download received HTTP 206 without valid Content-Range".to_owned(),
                                progress: 0,
                            };
                        };
                        if start != existing_len {
                            let _ = std::fs::remove_file(&dest);
                            saved_etag = None;
                            expected_total = None;
                            break 'attempt AttemptOutcome::Retry {
                                err: format!(
                                    "Download Content-Range start ({start}) did not match offset ({existing_len})"
                                ),
                                progress: 0,
                            };
                        }
                        let resp_total = total.or_else(|| {
                            resp.content_length()
                                .and_then(|cl| start.checked_add(cl))
                        });
                        if resp_total.is_some_and(|t| t > max_bytes)
                            || end.checked_add(1).is_none_or(|e| e > max_bytes)
                        {
                            let _ = std::fs::remove_file(&dest);
                            return Err(format!(
                                "Pack exceeds maximum allowed size ({max_bytes} bytes)"
                            ));
                        }
                        expected_total = resp_total.or(expected_total);
                        if let Some(et) = strong_etag(resp.headers()) {
                            saved_etag = Some(et);
                        }
                        let mut f = std::fs::OpenOptions::new()
                            .write(true)
                            .create(existing_len == 0)
                            .open(&dest)
                            .map_err(|e| format!("Failed to open staging file for resume: {e}"))?;
                        f.set_len(existing_len)
                            .map_err(|e| format!("Failed to align staging file length: {e}"))?;
                        f.seek(SeekFrom::Start(existing_len))
                            .map_err(|e| format!("Failed to seek staging file for resume: {e}"))?;
                        (f, existing_len, true)
                    } else {
                        // HTTP 200 OK (or non-206 2xx): truncate and write from byte 0.
                        let resp_total = resp.content_length();
                        if resp_total.is_some_and(|len| len > max_bytes) {
                            return Err(format!(
                                "Pack exceeds maximum allowed size ({max_bytes} bytes)"
                            ));
                        }
                        expected_total = resp_total;
                        saved_etag = strong_etag(resp.headers());
                        let f = std::fs::File::create(&dest)
                            .map_err(|e| format!("Failed to create staging file: {e}"))?;
                        (f, 0u64, false)
                    };

                let attempt_start_bytes = downloaded;
                let mut writer = BufWriter::with_capacity(128 * 1024, file);
                let mut hasher = crate::dict_packs::Sha256::new();
                on_progress(downloaded, expected_total);

                let stream_err: Option<String> = loop {
                    match await_with_timeout_and_cancel(
                        resp.chunk(),
                        if downloaded == attempt_start_bytes {
                            policy.request_timeout
                        } else {
                            policy.idle_timeout
                        },
                        cancel.as_deref(),
                    )
                    .await
                    {
                        AwaitOutcome::Cancelled => {
                            drop(writer);
                            let _ = std::fs::remove_file(&dest);
                            return Err(DOWNLOAD_CANCELLED_ERR.to_owned());
                        }
                        AwaitOutcome::TimedOut => {
                            break Some("Download stream interrupted: idle read timeout".to_owned());
                        }
                        AwaitOutcome::Ready(Err(e)) => {
                            let msg = format!(
                                "Download stream interrupted: {}",
                                describe_reqwest_error(&e)
                            );
                            if !is_retryable_reqwest_error(&e) {
                                let _ = writer.flush();
                                return Err(msg);
                            }
                            break Some(msg);
                        }
                        AwaitOutcome::Ready(Ok(None)) => break None,
                        AwaitOutcome::Ready(Ok(Some(chunk))) => {
                            if is_cancelled(cancel.as_deref()) {
                                drop(writer);
                                let _ = std::fs::remove_file(&dest);
                                return Err(DOWNLOAD_CANCELLED_ERR.to_owned());
                            }
                            downloaded = downloaded
                                .checked_add(chunk.len() as u64)
                                .ok_or_else(|| "Download size overflow".to_owned())?;
                            if downloaded > max_bytes {
                                drop(writer);
                                let _ = std::fs::remove_file(&dest);
                                return Err(format!(
                                    "Pack exceeds maximum allowed size ({max_bytes} bytes)"
                                ));
                            }
                            writer
                                .write_all(&chunk)
                                .map_err(|e| format!("Failed writing staging file: {e}"))?;
                            if !need_full_file_hash {
                                hasher.update(&chunk);
                            }
                            on_progress(downloaded, expected_total);
                        }
                    }
                };

                writer
                    .flush()
                    .map_err(|e| format!("Failed flushing staging file: {e}"))?;
                drop(writer);

                let progress = downloaded.saturating_sub(attempt_start_bytes);
                if let Some(err) = stream_err {
                    break 'attempt AttemptOutcome::Retry { err, progress };
                }

                let disk_len = std::fs::metadata(&dest)
                    .map(|m| m.len())
                    .map_err(|e| format!("Failed checking staging file size: {e}"))?;
                if disk_len != downloaded {
                    let _ = std::fs::remove_file(&dest);
                    saved_etag = None;
                    expected_total = None;
                    break 'attempt AttemptOutcome::Retry {
                        err: format!(
                            "Staging file size mismatch on disk ({disk_len} vs {downloaded} bytes)"
                        ),
                        progress: 0,
                    };
                }

                if let Some(total) = expected_total {
                    if disk_len < total {
                        break 'attempt AttemptOutcome::Retry {
                            err: format!("Download ended prematurely at {disk_len}/{total} bytes"),
                            progress,
                        };
                    }
                    if disk_len > total {
                        let _ = std::fs::remove_file(&dest);
                        saved_etag = None;
                        expected_total = None;
                        break 'attempt AttemptOutcome::Retry {
                            err: format!(
                                "Downloaded size ({disk_len} bytes) exceeded expected total ({total} bytes)"
                            ),
                            progress: 0,
                        };
                    }
                }

                let sha = if need_full_file_hash {
                    crate::dict_packs::Sha256::hash_file(&dest)?
                } else {
                    hasher.finalize_hex()
                };
                AttemptOutcome::Done((disk_len, sha))
            };

            match outcome {
                AttemptOutcome::Done(res) => return Ok(res),
                AttemptOutcome::Retry { err, progress } => {
                    if progress >= policy.progress_reset_bytes {
                        consecutive_no_progress = 0;
                    } else {
                        consecutive_no_progress += 1;
                    }
                    if attempt >= policy.max_attempts
                        || consecutive_no_progress > policy.max_zero_progress_retries
                    {
                        return Err(err);
                    }
                    let delay = policy.backoff_for(consecutive_no_progress);
                    if let Err(cancel_err) = sleep_or_cancel(delay, cancel.as_deref()).await {
                        let _ = std::fs::remove_file(&dest);
                        return Err(cancel_err);
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn detects_local_and_lan_endpoints() {
        assert!(is_local_or_lan_endpoint("http://127.0.0.1:11434/v1"));
        assert!(is_local_or_lan_endpoint("http://localhost:8045/v1"));
        assert!(is_local_or_lan_endpoint("http://[::1]:11434/v1"));
        assert!(is_local_or_lan_endpoint("http://192.168.1.42:11434/v1"));
        assert!(is_local_or_lan_endpoint("http://10.0.0.5:8080/v1"));
        assert!(is_local_or_lan_endpoint("http://172.16.0.9:11434/v1"));
        assert!(is_local_or_lan_endpoint("http://172.31.255.1:11434/v1"));
        assert!(is_local_or_lan_endpoint("http://macbook.local:11434/v1"));

        assert!(!is_local_or_lan_endpoint("http://172.32.0.1:11434/v1"));
        assert!(!is_local_or_lan_endpoint("https://api.openai.com/v1"));
        assert!(!is_local_or_lan_endpoint("https://127.0.0.1:11434/v1"));
    }

    #[test]
    fn line_buffer_handles_split_chunks_and_crlf() {
        let mut lb = LineBuffer::new();
        let mut out = Vec::new();
        lb.push_chunk(b"data: {\"a\":1}\r\nda", &mut |l| out.push(l.to_owned()));
        lb.push_chunk(b"ta: [DONE]\nlast-no-nl", &mut |l| out.push(l.to_owned()));
        lb.finish(&mut |l| out.push(l.to_owned()));
        assert_eq!(out, vec!["data: {\"a\":1}", "data: [DONE]", "last-no-nl"]);
    }

    #[test]
    fn loopback_get_post_and_sse_stream_work_end_to_end() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().unwrap();

        let server = std::thread::spawn(move || {
            for idx in 0..3 {
                let (mut sock, _) = listener.accept().unwrap();
                let mut req_buf = [0u8; 2048];
                let _ = sock.read(&mut req_buf);
                let resp = match idx {
                    0 => {
                        let body = r#"{"ok":"get"}"#;
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        )
                    }
                    1 => {
                        let body = r#"{"ok":"post"}"#;
                        format!(
                            "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        )
                    }
                    _ => concat!(
                        "HTTP/1.1 200 OK\r\n",
                        "Content-Type: text/event-stream\r\n",
                        "Connection: close\r\n\r\n",
                        "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                        "data: [DONE]\n"
                    )
                    .to_owned(),
                };
                sock.write_all(resp.as_bytes()).unwrap();
                sock.flush().unwrap();
            }
        });

        let base = format!("http://{addr}");
        let r1 = get_bytes(&format!("{base}/models"), &[], 5, true).unwrap();
        assert_eq!(r1.status, 200);
        assert_eq!(String::from_utf8_lossy(&r1.body), r#"{"ok":"get"}"#);

        let r2 = post_json(&format!("{base}/translate"), &[], b"{}", 5, true).unwrap();
        assert_eq!(r2.status, 201);
        assert_eq!(String::from_utf8_lossy(&r2.body), r#"{"ok":"post"}"#);

        let mut sse_lines = Vec::new();
        let code = post_sse_lines(&format!("{base}/chat"), &[], b"{}", 5, true, |line| {
            if !line.is_empty() {
                sse_lines.push(line.to_owned());
            }
        })
        .unwrap();
        assert_eq!(code, 200);
        assert_eq!(sse_lines.len(), 2);
        assert!(sse_lines[0].contains("\"Hi\""));
        assert_eq!(sse_lines[1], "data: [DONE]");

        server.join().unwrap();
    }

    #[test]
    fn strip_url_queries_removes_sensitive_query_strings_and_timeout_errors_are_concise() {
        let cleaned = strip_url_queries(
            "error sending request for url (https://api.mymemory.translated.net/get?q=secret&langpair=en|zh)",
        );
        assert_eq!(
            cleaned,
            "error sending request for url (https://api.mymemory.translated.net/get)"
        );
        assert!(!cleaned.contains("secret"));

        // Exercise describe_reqwest_error on an actual unreachable local port (connection refused).
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        let url = format!("http://{addr}/translate?key=supersecret");
        let err = get_bytes(&url, &[], 3, true).unwrap_err();
        assert!(err.starts_with("HTTP GET error: "), "got: {err}");
        assert!(!err.contains("supersecret"), "error leaked query: {err}");
    }

    // ---- Mobile TLS / proxy regression tests -------------------------------------------------

    /// Accepts one connection, captures up to the first 512 bytes the client sends, optionally
    /// writes `reply`, and returns the captured bytes.
    fn capture_first_bytes(reply: &'static [u8]) -> (u16, std::thread::JoinHandle<Vec<u8>>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            sock.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut buf = [0u8; 512];
            let n = sock.read(&mut buf).unwrap_or(0);
            let _ = sock.write_all(reply);
            let _ = sock.flush();
            std::thread::sleep(Duration::from_millis(100));
            buf[..n].to_vec()
        });
        (port, h)
    }

    fn get_via(proxy_url: reqwest::Url, target: &str) -> Result<u16, String> {
        let client = base_client_builder()
            .no_proxy()
            .proxy(reqwest::Proxy::custom(move |_| Some(proxy_url.clone())))
            .build()
            .unwrap();
        runtime().unwrap().block_on(async {
            client
                .get(target)
                .timeout(Duration::from_secs(5))
                .send()
                .await
                .map(|r| r.status().as_u16())
                .map_err(|e| format!("HTTP GET error: {}", describe_reqwest_error(&e)))
        })
    }

    #[test]
    fn manual_proxy_url_is_always_a_plaintext_http_proxy() {
        // CFNetwork reports both kCFProxyTypeHTTP and kCFProxyTypeHTTPS for plaintext
        // proxies; neither may become an `https://` proxy (TLS to the proxy itself).
        let u = manual_proxy_url("127.0.0.1", 12451).unwrap();
        assert_eq!(u.scheme(), "http");
        assert_eq!(u.host_str(), Some("127.0.0.1"));
        assert_eq!(u.port(), Some(12451));
        let u = manual_proxy_url("proxy.corp.example", 8080).unwrap();
        assert_eq!(u.as_str(), "http://proxy.corp.example:8080/");
        assert!(manual_proxy_url("127.0.0.1", 0).is_none());
        assert!(manual_proxy_url("127.0.0.1", 70000).is_none());
        assert!(manual_proxy_url("  ", 8080).is_none());
    }

    #[test]
    fn https_destination_through_manual_proxy_uses_connect_not_tls_to_proxy() {
        // Mock plaintext proxy: records what the client sends first, then refuses.
        let (port, h) = capture_first_bytes(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
        let proxy = manual_proxy_url("127.0.0.1", i32::from(port)).unwrap();
        let _ = get_via(proxy, "https://api.deepseek.com/v1/models");
        let first = h.join().unwrap();
        let head = String::from_utf8_lossy(&first);
        assert!(
            head.starts_with("CONNECT api.deepseek.com:443 HTTP/1.1"),
            "client must open with a plaintext CONNECT, got {:02x?}",
            &first[..first.len().min(16)]
        );
    }

    #[test]
    fn https_scheme_proxy_is_the_ios_regression_and_surfaces_peer_alert() {
        // Negative control for the v0.3.1 bug: an `https://` proxy URL makes the client send a
        // TLS ClientHello (record type 0x16) to the proxy port. A proxy/VPN that answers with
        // TLS alert 43 (unsupported_certificate) yields exactly the message the owner saw.
        let alert: &'static [u8] = &[0x15, 0x03, 0x03, 0x00, 0x02, 0x02, 0x2b];
        let (port, h) = capture_first_bytes(alert);
        let bad = reqwest::Url::parse(&format!("https://127.0.0.1:{port}")).unwrap();
        let err = get_via(bad, "https://api.deepseek.com/v1/models").unwrap_err();
        let first = h.join().unwrap();
        assert_eq!(first.first(), Some(&0x16), "https:// proxy => TLS ClientHello to proxy");
        assert!(
            err.starts_with("HTTP GET error: ") && err.contains("UnsupportedCertificate"),
            "got: {err}"
        );
    }

    #[test]
    fn mobile_tls_config_presents_no_client_certificate_and_negotiates_h2_or_h1() {
        let cfg = build_tls_config();
        assert!(!cfg.client_auth_cert_resolver.has_certs());
        assert_eq!(cfg.alpn_protocols, vec![b"h2".to_vec(), b"http/1.1".to_vec()]);
        assert!(!webpki_roots::TLS_SERVER_ROOTS.is_empty());
    }

    // ---- Resumable download & per-chunk idle timeout tests -----------------------------------

    fn read_http_request(sock: &mut std::net::TcpStream) -> String {
        let _ = sock.set_read_timeout(Some(Duration::from_secs(3)));
        let mut buf = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            match sock.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() >= 16384 {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        String::from_utf8_lossy(&buf).into_owned()
    }

    fn header_value(req: &str, name: &str) -> Option<String> {
        let needle = name.to_ascii_lowercase();
        for line in req.lines().skip(1) {
            if let Some((k, v)) = line.split_once(':') {
                if k.trim().to_ascii_lowercase() == needle {
                    return Some(v.trim().to_owned());
                }
            }
        }
        None
    }

    fn temp_download_path(tag: &str) -> std::path::PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("hy-http-test-{tag}-{}-{nonce}.bin", std::process::id()))
    }

    fn sha256_bytes(data: &[u8]) -> String {
        let mut h = crate::dict_packs::Sha256::new();
        h.update(data);
        h.finalize_hex()
    }

    #[test]
    fn parse_content_range_handles_valid_and_invalid_headers() {
        assert_eq!(
            parse_content_range("bytes 100-199/200"),
            Some(ParsedContentRange::Range {
                start: 100,
                end: 199,
                total: Some(200),
            })
        );
        assert_eq!(
            parse_content_range("Bytes 0-10/*"),
            Some(ParsedContentRange::Range {
                start: 0,
                end: 10,
                total: None,
            })
        );
        assert_eq!(
            parse_content_range("bytes */4096"),
            Some(ParsedContentRange::Unsatisfied { total: 4096 })
        );
        assert_eq!(parse_content_range("bytes 200-100/300"), None);
        assert_eq!(parse_content_range("bytes 100-300/300"), None);
        assert_eq!(parse_content_range("items 0-10/20"), None);
    }

    #[test]
    fn download_succeeds_across_idle_timeout_boundary_when_chunks_keep_arriving() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let chunks: Vec<Vec<u8>> = (0..5u8).map(|i| vec![b'A' + i; 256]).collect();
        let expected: Vec<u8> = chunks.iter().flatten().copied().collect();
        let expected_sha = sha256_bytes(&expected);

        let server = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let _ = read_http_request(&mut sock);
            let total: usize = chunks.iter().map(|c| c.len()).sum();
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
            );
            sock.write_all(head.as_bytes()).unwrap();
            sock.flush().unwrap();
            for chunk in chunks {
                // Each gap (110ms) is well below the 260ms idle timeout, while total time (~550ms)
                // is more than double the idle timeout (proving there is no cumulative TotalTimeout).
                std::thread::sleep(Duration::from_millis(110));
                sock.write_all(&chunk).unwrap();
                sock.flush().unwrap();
            }
        });

        let dest = temp_download_path("idle-boundary");
        let policy = DownloadPolicy {
            idle_timeout: Duration::from_millis(260),
            request_timeout: Duration::from_millis(260),
            max_zero_progress_retries: 1,
            max_attempts: 2,
            progress_reset_bytes: 1024,
            backoff_base_ms: 20,
            backoff_cap_ms: 40,
        };
        let t0 = std::time::Instant::now();
        let (len, sha) = download_to_file_with_policy(
            &format!("http://{addr}/slow-steady.bin"),
            &dest,
            policy,
            1024 * 1024,
            true,
            None,
            None,
            |_, _| {},
        )
        .expect("steady chunked stream must survive past idle_timeout wall-clock duration");
        assert!(
            t0.elapsed() >= Duration::from_millis(400),
            "expected stream to span past idle timeout, elapsed={:?}",
            t0.elapsed()
        );
        assert_eq!(len, expected.len() as u64);
        assert_eq!(sha, expected_sha);
        assert_eq!(std::fs::read(&dest).unwrap(), expected);

        let _ = std::fs::remove_file(&dest);
        server.join().unwrap();
    }

    #[test]
    fn download_times_out_when_stream_genuinely_stalls() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                let Ok((mut sock, _)) = listener.accept() else {
                    break;
                };
                let _ = read_http_request(&mut sock);
                let head = "HTTP/1.1 200 OK\r\nContent-Length: 4096\r\nConnection: close\r\n\r\n";
                let _ = sock.write_all(head.as_bytes());
                let _ = sock.write_all(&[b'X'; 64]);
                let _ = sock.flush();
                // Stall much longer than the 180ms idle timeout.
                std::thread::sleep(Duration::from_millis(800));
            }
        });

        let dest = temp_download_path("stalled");
        let policy = DownloadPolicy {
            idle_timeout: Duration::from_millis(180),
            request_timeout: Duration::from_millis(180),
            max_zero_progress_retries: 1,
            max_attempts: 2,
            progress_reset_bytes: 1024 * 1024,
            backoff_base_ms: 20,
            backoff_cap_ms: 40,
        };
        let t0 = std::time::Instant::now();
        let err = download_to_file_with_policy(
            &format!("http://{addr}/stalled.bin"),
            &dest,
            policy,
            1024 * 1024,
            true,
            None,
            None,
            |_, _| {},
        )
        .unwrap_err();
        assert!(
            err.to_ascii_lowercase().contains("idle read timeout"),
            "expected idle read timeout error, got: {err}"
        );
        assert!(
            t0.elapsed() < Duration::from_millis(1500),
            "timeout took too long: {:?}",
            t0.elapsed()
        );
        // Partial bytes remain on disk for a later resume rather than being discarded.
        assert_eq!(std::fs::metadata(&dest).unwrap().len(), 64);

        let _ = std::fs::remove_file(&dest);
        server.join().unwrap();
    }

    #[test]
    fn model_download_bounds_wait_for_first_byte() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().unwrap();
                let _ = read_http_request(&mut sock);
                sock.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 1024\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
                sock.flush().unwrap();
                std::thread::sleep(Duration::from_millis(250));
            }
        });
        let dest = temp_download_path("model-first-byte");
        let mut policy = DownloadPolicy::argos_model();
        policy.request_timeout = Duration::from_millis(80);
        policy.idle_timeout = Duration::from_secs(1);
        policy.backoff_base_ms = 10;
        let start = std::time::Instant::now();
        let err = download_to_file_with_policy(
            &format!("http://{addr}/model.argosmodel"),
            &dest,
            policy,
            1024 * 1024,
            true,
            None,
            None,
            |_, _| {},
        )
        .unwrap_err();
        assert!(err.contains("idle read timeout"), "{err}");
        assert!(start.elapsed() < Duration::from_millis(500));
        assert_eq!(std::fs::metadata(&dest).unwrap().len(), 0);
        let _ = std::fs::remove_file(dest);
        server.join().unwrap();
    }

    #[test]
    fn download_resumes_mid_stream_via_range_and_206_with_exact_sha256() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let payload: Vec<u8> = (0..12_288usize).map(|i| ((i * 31 + 7) & 0xff) as u8).collect();
        let expected_sha = sha256_bytes(&payload);
        let server_payload = payload.clone();

        // Simulate 4 cuts of 3072 bytes each with max_zero_progress_retries = 1 and
        // progress_reset_bytes = 2048 so we prove BOTH Range+If-Range+206 resume AND
        // consecutive-failure reset when forward progress is made!
        let server = std::thread::spawn(move || {
            let mut seen_ranges: Vec<(Option<String>, Option<String>)> = Vec::new();
            let total = server_payload.len();
            let cuts = [3072usize, 6144, 9216, total];
            for cut_end in cuts {
                let (mut sock, _) = listener.accept().unwrap();
                let req = read_http_request(&mut sock);
                let range_hdr = header_value(&req, "range");
                let if_range_hdr = header_value(&req, "if-range");
                seen_ranges.push((range_hdr.clone(), if_range_hdr));

                let start = range_hdr
                    .as_deref()
                    .and_then(|r| r.strip_prefix("bytes="))
                    .and_then(|r| r.strip_suffix('-'))
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(0);

                if start == 0 {
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nETag: \"etag-r1\"\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n"
                    );
                    sock.write_all(head.as_bytes()).unwrap();
                } else {
                    let rem = total - start;
                    let head = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{}/{total}\r\nContent-Length: {rem}\r\nETag: \"etag-r1\"\r\nConnection: close\r\n\r\n",
                        total - 1
                    );
                    sock.write_all(head.as_bytes()).unwrap();
                }
                // Stream up to `cut_end`, then abruptly drop socket (except final segment).
                sock.write_all(&server_payload[start..cut_end]).unwrap();
                sock.flush().unwrap();
                drop(sock);
            }
            seen_ranges
        });

        let dest = temp_download_path("range-206");
        let policy = DownloadPolicy {
            idle_timeout: Duration::from_secs(2),
            request_timeout: Duration::from_secs(2),
            max_zero_progress_retries: 1,
            max_attempts: 8,
            progress_reset_bytes: 2048,
            backoff_base_ms: 15,
            backoff_cap_ms: 60,
        };
        let mut progress_log: Vec<(u64, Option<u64>)> = Vec::new();
        let (len, sha) = download_to_file_with_policy(
            &format!("http://{addr}/model.argosmodel"),
            &dest,
            policy,
            1024 * 1024,
            true,
            None,
            None,
            |dl, total| progress_log.push((dl, total)),
        )
        .expect("resumable download must complete across 4 segments");

        let seen = server.join().unwrap();
        assert_eq!(seen.len(), 4);
        assert_eq!(seen[0], (None, None));
        assert_eq!(
            seen[1],
            (Some("bytes=3072-".to_owned()), Some("\"etag-r1\"".to_owned()))
        );
        assert_eq!(
            seen[2],
            (Some("bytes=6144-".to_owned()), Some("\"etag-r1\"".to_owned()))
        );
        assert_eq!(
            seen[3],
            (Some("bytes=9216-".to_owned()), Some("\"etag-r1\"".to_owned()))
        );

        assert_eq!(len, payload.len() as u64);
        assert_eq!(sha, expected_sha);
        assert_eq!(std::fs::read(&dest).unwrap(), payload);
        assert_eq!(
            progress_log.last().copied(),
            Some((payload.len() as u64, Some(payload.len() as u64)))
        );
        assert!(progress_log.iter().any(|&(dl, t)| dl == 3072 && t == Some(12_288)));

        let _ = std::fs::remove_file(&dest);
    }

    #[test]
    fn download_handles_200_ok_fallback_by_truncating_without_duplicate_bytes() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let payload: Vec<u8> = (0..2000usize).map(|i| ((i * 17 + 3) & 0xff) as u8).collect();
        let expected_sha = sha256_bytes(&payload);
        let server_payload = payload.clone();

        let server = std::thread::spawn(move || {
            // Attempt 1: send 700 bytes then disconnect.
            let (mut s1, _) = listener.accept().unwrap();
            let req1 = read_http_request(&mut s1);
            assert!(header_value(&req1, "range").is_none());
            let head1 = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                server_payload.len()
            );
            s1.write_all(head1.as_bytes()).unwrap();
            s1.write_all(&server_payload[..700]).unwrap();
            s1.flush().unwrap();
            drop(s1);

            // Attempt 2: client requests Range: bytes=700-, server ignores Range and returns 200 OK.
            let (mut s2, _) = listener.accept().unwrap();
            let req2 = read_http_request(&mut s2);
            assert_eq!(header_value(&req2, "range").as_deref(), Some("bytes=700-"));
            let head2 = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                server_payload.len()
            );
            s2.write_all(head2.as_bytes()).unwrap();
            s2.write_all(&server_payload).unwrap();
            s2.flush().unwrap();
        });

        let dest = temp_download_path("fallback-200");
        let policy = DownloadPolicy {
            idle_timeout: Duration::from_secs(2),
            request_timeout: Duration::from_secs(2),
            max_zero_progress_retries: 2,
            max_attempts: 4,
            progress_reset_bytes: 1024 * 1024,
            backoff_base_ms: 15,
            backoff_cap_ms: 40,
        };
        let (len, sha) = download_to_file_with_policy(
            &format!("http://{addr}/no-range.bin"),
            &dest,
            policy,
            1024 * 1024,
            true,
            None,
            None,
            |_, _| {},
        )
        .expect("200 OK fallback should cleanly truncate and succeed");

        assert_eq!(len, payload.len() as u64);
        assert_eq!(sha, expected_sha);
        assert_eq!(std::fs::read(&dest).unwrap(), payload);

        let _ = std::fs::remove_file(&dest);
        server.join().unwrap();
    }

    #[test]
    fn download_handles_416_complete_and_416_stale_restart() {
        let payload = b"0123456789abcdef".repeat(64); // 1024 bytes
        let expected_sha = sha256_bytes(&payload);

        // Case 1: file already complete on disk -> server returns 416 bytes */1024 -> treated complete.
        let listener1 = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr1 = listener1.local_addr().unwrap();
        let total = payload.len();
        let s1 = std::thread::spawn(move || {
            let (mut sock, _) = listener1.accept().unwrap();
            let req = read_http_request(&mut sock);
            assert_eq!(
                header_value(&req, "range").as_deref(),
                Some(format!("bytes={total}-").as_str())
            );
            let resp = format!(
                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            sock.write_all(resp.as_bytes()).unwrap();
            sock.flush().unwrap();
        });
        let dest1 = temp_download_path("416-complete");
        std::fs::write(&dest1, &payload).unwrap();
        let (len1, sha1) = download_to_file_with_policy(
            &format!("http://{addr1}/done.bin"),
            &dest1,
            DownloadPolicy::production(5),
            1024 * 1024,
            true,
            None,
            None,
            |_, _| {},
        )
        .expect("matching 416 total must be treated as complete");
        assert_eq!(len1, payload.len() as u64);
        assert_eq!(sha1, expected_sha);
        let _ = std::fs::remove_file(&dest1);
        s1.join().unwrap();

        // Case 2: stale oversized partial file (1500 B vs 1024 B) -> 416 triggers truncate & restart.
        let listener2 = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr2 = listener2.local_addr().unwrap();
        let server_payload = payload.clone();
        let s2 = std::thread::spawn(move || {
            let (mut a, _) = listener2.accept().unwrap();
            let req_a = read_http_request(&mut a);
            assert_eq!(header_value(&req_a, "range").as_deref(), Some("bytes=1500-"));
            let resp_a = format!(
                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                server_payload.len()
            );
            a.write_all(resp_a.as_bytes()).unwrap();
            a.flush().unwrap();
            drop(a);

            let (mut b, _) = listener2.accept().unwrap();
            let req_b = read_http_request(&mut b);
            assert!(header_value(&req_b, "range").is_none());
            let head_b = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                server_payload.len()
            );
            b.write_all(head_b.as_bytes()).unwrap();
            b.write_all(&server_payload).unwrap();
            b.flush().unwrap();
        });
        let dest2 = temp_download_path("416-restart");
        std::fs::write(&dest2, vec![b'Z'; 1500]).unwrap();
        let policy = DownloadPolicy {
            idle_timeout: Duration::from_secs(2),
            request_timeout: Duration::from_secs(2),
            max_zero_progress_retries: 2,
            max_attempts: 4,
            progress_reset_bytes: 1024 * 1024,
            backoff_base_ms: 15,
            backoff_cap_ms: 40,
        };
        let (len2, sha2) = download_to_file_with_policy(
            &format!("http://{addr2}/restart.bin"),
            &dest2,
            policy,
            1024 * 1024,
            true,
            None,
            None,
            |_, _| {},
        )
        .expect("mismatched 416 must truncate and restart cleanly from 0");
        assert_eq!(len2, payload.len() as u64);
        assert_eq!(sha2, expected_sha);
        assert_eq!(std::fs::read(&dest2).unwrap(), payload);
        let _ = std::fs::remove_file(&dest2);
        s2.join().unwrap();
    }

    #[test]
    fn download_cancels_promptly_during_stream_and_backoff() {
        use std::sync::atomic::{AtomicBool, Ordering};

        // 1. Cancel while blocked mid-stream waiting for next chunk.
        let listener1 = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr1 = listener1.local_addr().unwrap();
        let s1 = std::thread::spawn(move || {
            let (mut sock, _) = listener1.accept().unwrap();
            let _ = read_http_request(&mut sock);
            let _ = sock.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 8192\r\nConnection: close\r\n\r\nhello",
            );
            let _ = sock.flush();
            std::thread::sleep(Duration::from_secs(2));
        });
        let cancel1 = Arc::new(AtomicBool::new(false));
        let trigger1 = Arc::clone(&cancel1);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            trigger1.store(true, Ordering::Relaxed);
        });
        let dest1 = temp_download_path("cancel-stream");
        let t1 = std::time::Instant::now();
        let err1 = download_to_file_with_policy(
            &format!("http://{addr1}/cancel-stream.bin"),
            &dest1,
            DownloadPolicy::production(5),
            1024 * 1024,
            true,
            None,
            Some(cancel1),
            |_, _| {},
        )
        .unwrap_err();
        assert_eq!(err1, DOWNLOAD_CANCELLED_ERR);
        assert!(t1.elapsed() < Duration::from_millis(600), "stream cancel took {:?}", t1.elapsed());
        assert!(!dest1.exists(), "cancelled stream should delete partial file");
        let _ = s1.join();

        // 2. Cancel during retry backoff (backoff is 5s; cancel must interrupt in < 600ms).
        let listener2 = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr2 = listener2.local_addr().unwrap();
        let s2 = std::thread::spawn(move || {
            let (mut sock, _) = listener2.accept().unwrap();
            let _ = read_http_request(&mut sock);
            let _ = sock.write_all(
                b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
            let _ = sock.flush();
        });
        let cancel2 = Arc::new(AtomicBool::new(false));
        let trigger2 = Arc::clone(&cancel2);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(90));
            trigger2.store(true, Ordering::Relaxed);
        });
        let dest2 = temp_download_path("cancel-backoff");
        let policy2 = DownloadPolicy {
            idle_timeout: Duration::from_secs(5),
            request_timeout: Duration::from_secs(5),
            max_zero_progress_retries: 5,
            max_attempts: 10,
            progress_reset_bytes: 1024 * 1024,
            backoff_base_ms: 5000,
            backoff_cap_ms: 8000,
        };
        let t2 = std::time::Instant::now();
        let err2 = download_to_file_with_policy(
            &format!("http://{addr2}/cancel-backoff.bin"),
            &dest2,
            policy2,
            1024 * 1024,
            true,
            None,
            Some(cancel2),
            |_, _| {},
        )
        .unwrap_err();
        assert_eq!(err2, DOWNLOAD_CANCELLED_ERR);
        assert!(t2.elapsed() < Duration::from_millis(700), "backoff cancel took {:?}", t2.elapsed());
        assert!(!dest2.exists());
        let _ = s2.join();
    }

    /// Live check against the real hosts the mobile apps use, through the shipped client
    /// configuration. Opt-in: `HY_LIVE_NET=1 cargo test --lib http::tests::live -- --nocapture`.
    #[test]
    fn live_mobile_hosts_answer_plain_https_get() {
        if std::env::var_os("HY_LIVE_NET").is_none() {
            return;
        }
        let hosts = [
            ("https://raw.githubusercontent.com/skywind3000/ECDICT/master/README.md", 200),
            ("https://www.mdbg.net/chinese/export/cedict/cedict_1_0_ts_utf-8_mdbg.txt.gz", 200),
            ("https://api.deepseek.com/v1/models", 401),
        ];
        for (url, want) in hosts {
            let r = get_bytes(url, &[], 60, false).unwrap_or_else(|e| panic!("{url}: {e}"));
            println!("{url} -> {}", r.status);
            assert_eq!(r.status, want, "{url}");
        }
    }
}
