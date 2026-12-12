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

fn build_client(no_proxy: bool) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .use_preconfigured_tls(build_tls_config())
        .connect_timeout(Duration::from_secs(15));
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
        let scheme = if !kind.is_null() && unsafe { CFEqual(kind, kCFProxyTypeHTTP) } != 0 {
            "http"
        } else if !kind.is_null() && unsafe { CFEqual(kind, kCFProxyTypeHTTPS) } != 0 {
            "https"
        } else {
            // Direct and PAC configurations require no manual HTTP proxy here.
            return None;
        };
        let host = cf_string(unsafe { CFDictionaryGetValue(first, kCFProxyHostNameKey) })?;
        let port_ref = unsafe { CFDictionaryGetValue(first, kCFProxyPortNumberKey) };
        let mut port = 0i32;
        if port_ref.is_null()
            || unsafe { CFNumberGetValue(port_ref, SINT32, (&mut port as *mut i32).cast()) } == 0
            || !(1..=65535).contains(&port)
        {
            return None;
        }
        let mut proxy = reqwest::Url::parse(&format!("{scheme}://localhost:{port}")).ok()?;
        proxy.set_host(Some(&host)).ok()?;
        Some(proxy)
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
            .map_err(|e| format!("HTTP stream request error: {e}"))?;
        let status = resp.status().as_u16();
        let mut lines = LineBuffer::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| format!("HTTP stream read error: {e}"))?
        {
            lines.push_chunk(&chunk, &mut on_line);
        }
        lines.finish(&mut on_line);
        Ok(status)
    })
}

pub const DOWNLOAD_CANCELLED_ERR: &str = "Download cancelled";

async fn await_or_cancel<T, F>(
    fut: F,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Result<T, String>
where
    F: std::future::Future<Output = T>,
{
    let Some(flag) = cancel else {
        return Ok(fut.await);
    };
    let mut fut = Box::pin(fut);
    loop {
        if flag.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(DOWNLOAD_CANCELLED_ERR.to_owned());
        }
        match tokio::time::timeout(Duration::from_millis(100), fut.as_mut()).await {
            Ok(val) => return Ok(val),
            Err(_) => continue,
        }
    }
}

/// Streams an HTTP(S) GET response directly to `dest` on disk while invoking `on_progress`
/// with `(downloaded_bytes, total_bytes)` and computing a streaming SHA-256 hex digest.
/// When `cancel` is set to `true`, aborts promptly (<= 100 ms) and returns `DOWNLOAD_CANCELLED_ERR`.
pub fn download_to_file_with_progress<F>(
    url: &str,
    dest: &std::path::Path,
    timeout_secs: u64,
    max_bytes: u64,
    no_proxy: bool,
    required_final_url: Option<&str>,
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    mut on_progress: F,
) -> Result<(u64, String), String>
where
    F: FnMut(u64, Option<u64>),
{
    use std::io::{BufWriter, Write};
    use std::sync::atomic::Ordering;

    if cancel.as_deref().is_some_and(|f| f.load(Ordering::Relaxed)) {
        return Err(DOWNLOAD_CANCELLED_ERR.to_owned());
    }

    let c = client(no_proxy)?;
    let url = url.to_owned();
    let required_final_url = required_final_url.map(str::to_owned);
    let dest = dest.to_path_buf();
    let timeout = Duration::from_secs(timeout_secs.max(5));

    runtime()?.block_on(async move {
        let mut resp = await_or_cancel(
            c.get(&url).timeout(timeout).send(),
            cancel.as_deref(),
        )
        .await?
        .map_err(|e| format!("Download request failed: {e}"))?;
        let status = resp.status();
        if !status.is_success() {
            return Err(format!("Download failed with HTTP {}", status.as_u16()));
        }
        if required_final_url
            .as_deref()
            .is_some_and(|expected| resp.url().as_str() != expected)
        {
            return Err("Dictionary download redirected away from its official source".to_owned());
        }
        let total = resp.content_length();
        if let Some(len) = total {
            if len > max_bytes {
                return Err(format!("Pack exceeds maximum allowed size ({max_bytes} bytes)"));
            }
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Failed to create dir: {e}"))?;
        }
        let file = std::fs::File::create(&dest)
            .map_err(|e| format!("Failed to create staging file: {e}"))?;
        let mut writer = BufWriter::with_capacity(128 * 1024, file);
        let mut hasher = crate::dict_packs::Sha256::new();
        let mut downloaded = 0u64;

        on_progress(0, total);
        while let Some(chunk) = await_or_cancel(resp.chunk(), cancel.as_deref())
            .await?
            .map_err(|e| format!("Download stream interrupted: {e}"))?
        {
            if cancel.as_deref().is_some_and(|f| f.load(Ordering::Relaxed)) {
                return Err(DOWNLOAD_CANCELLED_ERR.to_owned());
            }
            downloaded = downloaded
                .checked_add(chunk.len() as u64)
                .ok_or_else(|| "Download size overflow".to_owned())?;
            if downloaded > max_bytes {
                return Err(format!("Pack exceeds maximum allowed size ({max_bytes} bytes)"));
            }
            writer
                .write_all(&chunk)
                .map_err(|e| format!("Failed writing staging file: {e}"))?;
            hasher.update(&chunk);
            on_progress(downloaded, total);
        }
        writer
            .flush()
            .map_err(|e| format!("Failed flushing staging file: {e}"))?;
        Ok((downloaded, hasher.finalize_hex()))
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
}
