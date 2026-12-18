//! Cross-platform Photo / Screenshot translation module (Desktop + iOS + Android).
//! Triggered only by explicit user action inside Photo Translate (photo upload/capture or engine switch).
//! Uses pure-Rust `crate::http::post_json` (zero `curl` subprocesses) for VLM requests,
//! native Apple Vision offline OCR on macOS & iOS, and native WinRT offline OCR on Windows.

use crate::ai::{read_api_key, AiProfile};
use crate::doc_translate;
use crate::http::{is_local_or_lan_endpoint, post_json};
use crate::translate::{self, TranslationSettings};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// 6 MiB encoded base64 data URL ceiling (~4.5 MiB decoded image).
pub const MAX_IMAGE_DATA_URL_BYTES: usize = 6 * 1024 * 1024;
/// 30 MiB ceiling for raw local image files dropped into Photo Translate before client-side resizing.
pub const MAX_LOCAL_PHOTO_BYTES: usize = 30 * 1024 * 1024;

pub fn load_local_photo_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("Cannot read image file: {e}"))?;
    if !meta.is_file() {
        return Err("Selected path is not a regular file.".to_owned());
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if ext == "svg" {
        return Err("SVG images are not supported for photo translation.".to_owned());
    }
    if !matches!(
        ext.as_str(),
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "tif" | "tiff" | "heic" | "heif"
    ) {
        return Err("Please select a JPEG, PNG, or WebP image.".to_owned());
    }
    if meta.len() as usize > MAX_LOCAL_PHOTO_BYTES {
        return Err(format!(
            "Image exceeds size limit ({} MiB max).",
            MAX_LOCAL_PHOTO_BYTES / (1024 * 1024)
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("Failed to read image file: {e}"))?;
    if bytes.is_empty() {
        return Err("Image file is empty.".to_owned());
    }
    Ok(bytes)
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
unsafe extern "C" {
    fn hy_macos_vision_ocr_json(
        img_bytes: *const u8,
        img_len: usize,
    ) -> *mut std::ffi::c_char;
    fn hy_macos_vision_free(ptr: *mut std::ffi::c_char);
}

pub fn has_native_ocr() -> bool {
    cfg!(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "windows"
    ))
}

pub fn native_ocr_label() -> &'static str {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        "Apple Vision (Offline · Free)"
    }
    #[cfg(target_os = "windows")]
    {
        "Windows OCR (Offline · Free)"
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
    {
        ""
    }
}

fn native_ocr_provenance() -> &'static str {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        "ocr-apple-vision"
    }
    #[cfg(target_os = "windows")]
    {
        "ocr-windows-winrt"
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
    {
        "ocr-native"
    }
}

fn native_ocr_display_name() -> &'static str {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        "Apple Vision (Offline)"
    }
    #[cfg(target_os = "windows")]
    {
        "Windows OCR (Offline)"
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
    {
        "Native OCR"
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhotoSegment {
    #[serde(default)]
    pub prefix: String,
    pub source: String,
    pub translation: String,
    #[serde(default = "default_true")]
    pub line_break: bool,
    /// `"heading"` | `"list"` | `"paragraph"` | `"caption"` | `"code"`
    #[serde(default = "default_kind")]
    pub kind: String,
    /// Optional normalized top-left bounding box `[x, y, w, h]` in `0.0..=1.0`.
    #[serde(default)]
    pub bbox: Option<[f32; 4]>,
}

fn default_true() -> bool {
    true
}

fn default_kind() -> String {
    "paragraph".to_owned()
}

#[derive(Debug, Clone, Serialize)]
pub struct PhotoTranslateResponse {
    pub status: &'static str,
    pub provenance: &'static str,
    pub profile_name: String,
    pub model: String,
    pub detected_lang: String,
    pub segments: Vec<PhotoSegment>,
    pub source_text: String,
    pub translation_text: String,
    pub message: Option<String>,
    pub cached: bool,
}

#[derive(Debug, Deserialize)]
struct VlmPayload {
    #[serde(default)]
    detected_lang: String,
    #[serde(default)]
    segments: Vec<PhotoSegment>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OcrLine {
    pub text: String,
    #[serde(default)]
    pub confidence: f32,
    pub bbox: [f32; 4],
}

#[derive(Debug, Deserialize)]
struct NativeOcrJson {
    #[serde(default)]
    lines: Vec<OcrLine>,
    #[serde(default)]
    error: Option<String>,
}

pub fn parse_native_ocr_json(json_str: &str) -> Result<Vec<OcrLine>, String> {
    let trimmed = json_str.trim().trim_start_matches('\u{FEFF}');
    let parsed: NativeOcrJson = serde_json::from_str(trimmed)
        .map_err(|e| format!("Failed to parse native OCR output: {e}"))?;
    if let Some(err) = parsed.error {
        return Err(err);
    }
    Ok(parsed.lines)
}

pub fn fnv1a_64_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

pub fn cache_key(
    engine: &str,
    profile_sig: &str,
    target_lang: &str,
    image_data_url: &str,
) -> String {
    format!(
        "{}|{}|{}|{}|{}",
        engine,
        profile_sig,
        target_lang.trim().to_ascii_lowercase(),
        image_data_url.len(),
        fnv1a_64_hex(image_data_url.as_bytes())
    )
}

pub fn validate_image_data_url(data_url: &str) -> Result<&str, String> {
    let trimmed = data_url.trim();
    if trimmed.is_empty() {
        return Err("No image provided.".to_owned());
    }
    if trimmed.len() > MAX_IMAGE_DATA_URL_BYTES {
        return Err(format!(
            "Image payload exceeds limit ({:.1} MiB max).",
            MAX_IMAGE_DATA_URL_BYTES as f64 / (1024.0 * 1024.0)
        ));
    }
    let allowed = [
        "data:image/jpeg;base64,",
        "data:image/png;base64,",
        "data:image/webp;base64,",
    ];
    let Some(rest) = allowed.iter().find_map(|p| trimmed.strip_prefix(p)) else {
        return Err(
            "Unsupported image format. Only JPEG, PNG, and WebP data URLs are allowed.".to_owned(),
        );
    };
    let b64_len = rest.bytes().filter(|b| !b.is_ascii_whitespace()).count();
    if b64_len < 16 {
        return Err("Image data is empty or truncated.".to_owned());
    }
    if !rest
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b'\n' | b'\r'))
    {
        return Err("Image data contains invalid base64 characters.".to_owned());
    }
    Ok(rest)
}

pub fn decode_image_data_url(data_url: &str) -> Result<Vec<u8>, String> {
    let b64 = validate_image_data_url(data_url)?;
    let mut out = Vec::with_capacity(b64.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;

    for b in b64.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            break;
        }
        let val: u32 = match b {
            b'A'..=b'Z' => u32::from(b - b'A'),
            b'a'..=b'z' => u32::from(b - b'a' + 26),
            b'0'..=b'9' => u32::from(b - b'0' + 52),
            b'+' => 62,
            b'/' => 63,
            _ => return Err("Invalid base64 byte.".to_owned()),
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    if out.is_empty() {
        return Err("Decoded image payload is empty.".to_owned());
    }
    Ok(out)
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub fn run_native_ocr_bytes(img_bytes: &[u8]) -> Result<Vec<OcrLine>, String> {
    if img_bytes.is_empty() {
        return Err("Image buffer is empty.".to_owned());
    }
    let json_str = unsafe {
        let ptr = hy_macos_vision_ocr_json(img_bytes.as_ptr(), img_bytes.len());
        if ptr.is_null() {
            return Err("Apple Vision OCR returned null.".to_owned());
        }
        let s = std::ffi::CStr::from_ptr(ptr)
            .to_string_lossy()
            .into_owned();
        hy_macos_vision_free(ptr);
        s
    };
    parse_native_ocr_json(&json_str)
}

#[cfg(target_os = "windows")]
pub fn run_native_ocr_bytes(img_bytes: &[u8]) -> Result<Vec<OcrLine>, String> {
    if img_bytes.is_empty() {
        return Err("Image buffer is empty.".to_owned());
    }
    struct TempFileGuard(std::path::PathBuf);
    impl Drop for TempFileGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    let tmp_path = std::env::temp_dir().join(format!(
        "hy-ocr-{}-{}.img",
        std::process::id(),
        fnv1a_64_hex(img_bytes)
    ));
    std::fs::write(&tmp_path, img_bytes)
        .map_err(|e| format!("Failed to stage temp image for Windows OCR: {e}"))?;
    let _guard = TempFileGuard(tmp_path.clone());

    const WINRT_OCR_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
try {
    Add-Type -AssemblyName System.Runtime.WindowsRuntime
    $asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
        $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
    })[0]
    function Await-WinRt($op, $resultType) {
        $task = $asTaskGeneric.MakeGenericMethod($resultType).Invoke($null, @($op))
        $task.Wait() | Out-Null
        return $task.Result
    }
    $null = [Windows.Storage.StorageFile, Windows.Storage, ContentType=WindowsRuntime]
    $null = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Graphics.Imaging, ContentType=WindowsRuntime]
    $null = [Windows.Graphics.Imaging.SoftwareBitmap, Windows.Graphics.Imaging, ContentType=WindowsRuntime]
    $null = [Windows.Media.Ocr.OcrEngine, Windows.Media.Ocr, ContentType=WindowsRuntime]
    $null = [Windows.Media.Ocr.OcrResult, Windows.Media.Ocr, ContentType=WindowsRuntime]
    $null = [Windows.Storage.Streams.IRandomAccessStream, Windows.Storage.Streams, ContentType=WindowsRuntime]

    $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
    if ($null -eq $engine) {
        $langs = [Windows.Media.Ocr.OcrEngine]::AvailableRecognizerLanguages
        if ($langs.Count -gt 0) {
            $preferred = $langs | Where-Object { $_.LanguageTag -match '^(ru|de|en|zh)' } | Select-Object -First 1
            if ($null -ne $preferred) {
                $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($preferred)
            } else {
                $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($langs[0])
            }
        }
    }
    if ($null -eq $engine) {
        Write-Output '{"error":"No Windows OCR language pack installed. Install English/Chinese/Russian/German language pack in Windows Settings, or switch to Vision AI Profile."}'
        exit 0
    }

    $path = $env:HY_OCR_IMG_PATH
    $file = Await-WinRt ([Windows.Storage.StorageFile]::GetFileFromPathAsync($path)) ([Windows.Storage.StorageFile])
    $stream = Await-WinRt ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
    $decoder = Await-WinRt ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
    $bitmap = Await-WinRt ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
    $pw = [double][Math]::Max(1, $bitmap.PixelWidth)
    $ph = [double][Math]::Max(1, $bitmap.PixelHeight)
    $res = Await-WinRt ($engine.RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult])

    $outLines = @()
    foreach ($line in $res.Lines) {
        $txt = $line.Text.Trim()
        if ([string]::IsNullOrEmpty($txt)) { continue }
        $minX = 1e9; $minY = 1e9; $maxX = 0.0; $maxY = 0.0
        foreach ($w in $line.Words) {
            $r = $w.BoundingRect
            if ($r.X -lt $minX) { $minX = $r.X }
            if ($r.Y -lt $minY) { $minY = $r.Y }
            if (($r.X + $r.Width) -gt $maxX) { $maxX = $r.X + $r.Width }
            if (($r.Y + $r.Height) -gt $maxY) { $maxY = $r.Y + $r.Height }
        }
        if ($minX -gt $maxX) { $minX = 0; $minY = 0; $maxX = $pw; $maxY = $ph }
        $bx = [Math]::Max(0.0, [Math]::Min(1.0, $minX / $pw))
        $by = [Math]::Max(0.0, [Math]::Min(1.0, $minY / $ph))
        $bw = [Math]::Max(0.0, [Math]::Min(1.0 - $bx, ($maxX - $minX) / $pw))
        $bh = [Math]::Max(0.0, [Math]::Min(1.0 - $by, ($maxY - $minY) / $ph))
        $outLines += @{ text = $txt; confidence = 1.0; bbox = @($bx, $by, $bw, $bh) }
    }
    $stream.Dispose()
    @{ lines = $outLines } | ConvertTo-Json -Depth 4 -Compress
} catch {
    @{ error = $_.Exception.Message } | ConvertTo-Json -Compress
}
"#;

    let out = crate::platform::command("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            WINRT_OCR_SCRIPT,
        ])
        .env("HY_OCR_IMG_PATH", &tmp_path)
        .output()
        .map_err(|e| format!("Failed to invoke Windows WinRT OCR: {e}"))?;

    let stdout = String::from_utf8_lossy(&out.stdout);
    if stdout.trim().is_empty() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            "Windows WinRT OCR returned no output.".to_owned()
        } else {
            format!("Windows WinRT OCR failed: {stderr}")
        });
    }
    parse_native_ocr_json(&stdout)
}

#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
pub fn run_native_ocr_bytes(_img_bytes: &[u8]) -> Result<Vec<OcrLine>, String> {
    Err("Native offline OCR is available on macOS, iOS (Apple Vision), and Windows (WinRT). Select a Vision AI profile instead.".to_owned())
}

#[derive(Debug, Clone)]
pub struct OcrGroup {
    pub text: String,
    pub bbox: [f32; 4],
}

fn union_bbox(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let x1 = a[0].min(b[0]);
    let y1 = a[1].min(b[1]);
    let x2 = (a[0] + a[2]).max(b[0] + b[2]);
    let y2 = (a[1] + a[3]).max(b[1] + b[3]);
    [x1, y1, (x2 - x1).max(0.0), (y2 - y1).max(0.0)]
}

fn join_ocr_lines_text(prev: &str, next: &str) -> String {
    let p = prev.trim_end();
    let n = next.trim_start();
    if p.is_empty() {
        return n.to_owned();
    }
    if n.is_empty() {
        return p.to_owned();
    }
    if let Some(stripped) = p.strip_suffix('-') {
        let prev_alpha = stripped
            .chars()
            .last()
            .map(|c| c.is_alphabetic() && !('\u{4E00}'..='\u{9FFF}').contains(&c))
            .unwrap_or(false);
        let next_lower = n
            .chars()
            .next()
            .map(|c| c.is_lowercase())
            .unwrap_or(false);
        if prev_alpha && next_lower {
            return format!("{stripped}{n}");
        }
    }
    let last_cjk = p
        .chars()
        .last()
        .map(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
        .unwrap_or(false);
    let next_cjk = n
        .chars()
        .next()
        .map(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
        .unwrap_or(false);
    if last_cjk && next_cjk {
        format!("{p}{n}")
    } else {
        format!("{p} {n}")
    }
}

pub fn group_ocr_lines(mut lines: Vec<OcrLine>) -> Vec<OcrGroup> {
    lines.retain(|l| !l.text.trim().is_empty() && (l.confidence == 0.0 || l.confidence >= 0.05));
    if lines.is_empty() {
        return Vec::new();
    }

    lines.sort_by(|a, b| {
        let same_row_tol = a.bbox[3].min(b.bbox[3]) * 0.5;
        if (a.bbox[1] - b.bbox[1]).abs() <= same_row_tol {
            a.bbox[0]
                .partial_cmp(&b.bbox[0])
                .unwrap_or(std::cmp::Ordering::Equal)
        } else {
            a.bbox[1]
                .partial_cmp(&b.bbox[1])
                .unwrap_or(std::cmp::Ordering::Equal)
        }
    });

    let mut groups: Vec<(String, [f32; 4], [f32; 4])> = Vec::new();
    for line in lines {
        let txt = line.text.trim().to_owned();
        if let Some(last) = groups.last_mut() {
            let prev_line_box = last.2;
            let avg_h = (prev_line_box[3] + line.bbox[3]) * 0.5;
            let v_gap = line.bbox[1] - (prev_line_box[1] + prev_line_box[3]);
            let same_row = (line.bbox[1] - prev_line_box[1]).abs() <= avg_h * 0.45
                && (line.bbox[0] - (prev_line_box[0] + prev_line_box[2])) < 0.08;
            let stacked_para = v_gap >= -avg_h * 0.3
                && v_gap <= avg_h * 0.85
                && (line.bbox[0] - last.1[0]).abs() <= 0.12
                && (prev_line_box[3] - line.bbox[3]).abs() <= avg_h * 0.45;

            if same_row || stacked_para {
                last.0 = join_ocr_lines_text(&last.0, &txt);
                last.1 = union_bbox(last.1, line.bbox);
                last.2 = line.bbox;
                continue;
            }
        }
        groups.push((txt, line.bbox, line.bbox));
    }

    groups
        .into_iter()
        .map(|(text, bbox, _)| OcrGroup { text, bbox })
        .collect()
}

pub fn run_native_ocr_translate(
    image_data_url: &str,
    target_lang: &str,
    settings: &TranslationSettings,
    app_data_dir: &Path,
    ai_profile: Option<&AiProfile>,
) -> PhotoTranslateResponse {
    let ocr = run_native_ocr(image_data_url);
    if ocr.status != "ok" {
        return ocr;
    }
    translate_native_ocr(ocr.segments, target_lang, settings, app_data_dir, ai_profile)
}

pub fn run_native_ocr(image_data_url: &str) -> PhotoTranslateResponse {
    let prov = native_ocr_provenance();
    let display = native_ocr_display_name();
    let fail = |status: &'static str, msg: String| PhotoTranslateResponse {
        status,
        provenance: prov,
        profile_name: display.to_owned(),
        model: "offline-ocr".to_owned(),
        detected_lang: String::new(),
        segments: Vec::new(),
        source_text: String::new(),
        translation_text: String::new(),
        message: Some(msg),
        cached: false,
    };

    let bytes = match decode_image_data_url(image_data_url) {
        Ok(b) => b,
        Err(e) => return fail("invalid_input", e),
    };

    let lines = match run_native_ocr_bytes(&bytes) {
        Ok(l) => l,
        Err(e) => return fail("provider_error", e),
    };

    let groups = group_ocr_lines(lines);
    if groups.is_empty() {
        return fail("empty", "No readable text detected in the image.".to_owned());
    }

    let segments: Vec<PhotoSegment> = groups
        .into_iter()
        .map(|group| PhotoSegment {
            prefix: String::new(),
            source: group.text,
            translation: String::new(),
            line_break: true,
            kind: "paragraph".to_owned(),
            bbox: Some(group.bbox),
        })
        .collect();
    let source_text = segments
        .iter()
        .map(|s| s.source.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    PhotoTranslateResponse {
        status: "ok",
        provenance: prov,
        profile_name: display.to_owned(),
        model: "offline-ocr".to_owned(),
        detected_lang: translate::detect_language(&source_text).as_code().to_owned(),
        segments,
        source_text: source_text.clone(),
        translation_text: source_text,
        message: None,
        cached: false,
    }
}

pub fn translate_native_ocr(
    ocr_segments: Vec<PhotoSegment>,
    target_lang: &str,
    settings: &TranslationSettings,
    app_data_dir: &Path,
    ai_profile: Option<&AiProfile>,
) -> PhotoTranslateResponse {
    let prov = native_ocr_provenance();
    let display = native_ocr_display_name();
    let mut segments = Vec::new();
    let mut tr_provider = String::new();
    let mut tr_warning: Option<String> = None;
    let target_override = {
        let t = target_lang.trim();
        if t.is_empty() { None } else { Some(t) }
    };

    for group in &ocr_segments {
        let sentences = doc_translate::split_sentences(&group.source);
        let joined = sentences.join("\n");
        let res = translate::translate_sentence_with_ai_target(
            &joined,
            settings,
            app_data_dir,
            ai_profile,
            target_override,
        );

        if res.status == "translated" {
            if tr_provider.is_empty() {
                tr_provider = format!("{} ({})", res.provider, res.network);
            }
            let tr_lines: Vec<String> = res
                .translation
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect();

            if tr_lines.len() == sentences.len() {
                for (idx, (src, tr)) in sentences.iter().zip(tr_lines.iter()).enumerate() {
                    segments.push(PhotoSegment {
                        prefix: String::new(),
                        source: src.clone(),
                        translation: tr.clone(),
                        line_break: idx == 0,
                        kind: "paragraph".to_owned(),
                        bbox: if idx == 0 { group.bbox } else { None },
                    });
                }
            } else {
                segments.push(PhotoSegment {
                    prefix: String::new(),
                    source: group.source.clone(),
                    translation: res.translation.trim().to_owned(),
                    line_break: true,
                    kind: "paragraph".to_owned(),
                    bbox: group.bbox,
                });
            }
        } else {
            if tr_warning.is_none() {
                tr_warning = Some(
                    res.message
                        .unwrap_or_else(|| format!("Translation unavailable ({}).", res.status)),
                );
            }
            for (idx, src) in sentences.iter().enumerate() {
                segments.push(PhotoSegment {
                    prefix: String::new(),
                    source: src.clone(),
                    translation: String::new(),
                    line_break: idx == 0,
                    kind: "paragraph".to_owned(),
                    bbox: if idx == 0 { group.bbox } else { None },
                });
            }
        }
    }

    let source_text = segments
        .iter()
        .map(|s| s.source.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let translation_text = segments
        .iter()
        .map(|s| {
            if s.translation.is_empty() {
                s.source.as_str()
            } else {
                s.translation.as_str()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");

    let model_label = if tr_provider.is_empty() {
        format!("{display} OCR only")
    } else {
        format!("{display} + {tr_provider}")
    };

    let detected_lang = translate::detect_language(&source_text).as_code().to_owned();

    PhotoTranslateResponse {
        status: "ok",
        provenance: prov,
        profile_name: display.to_owned(),
        model: model_label,
        detected_lang,
        segments,
        source_text,
        translation_text,
        message: tr_warning,
        cached: false,
    }
}

fn strip_think_blocks(raw: &str) -> String {
    let mut out = raw.to_owned();
    while let (Some(s), Some(e)) = (out.find("<think>"), out.find("</think>")) {
        if e > s {
            out = format!("{}{}", &out[..s], &out[e + "</think>".len()..]);
        } else {
            break;
        }
    }
    out
}

pub fn parse_photo_output(raw: &str) -> Result<(String, Vec<PhotoSegment>), String> {
    let cleaned = strip_think_blocks(raw);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return Err("Empty Vision AI response.".to_owned());
    }

    let unfenced = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```JSON"))
        .or_else(|| trimmed.strip_prefix("```"))
        .map(str::trim_start)
        .and_then(|s| s.strip_suffix("```"))
        .map(str::trim)
        .unwrap_or(trimmed);

    if let (Some(start), Some(end)) = (unfenced.find('{'), unfenced.rfind('}')) {
        if end > start {
            if let Ok(parsed) = serde_json::from_str::<VlmPayload>(&unfenced[start..=end]) {
                let segs: Vec<PhotoSegment> = parsed
                    .segments
                    .into_iter()
                    .filter(|s| !s.source.trim().is_empty() || !s.translation.trim().is_empty())
                    .collect();
                if !segs.is_empty() {
                    let lang = if parsed.detected_lang.trim().is_empty() {
                        "auto".to_owned()
                    } else {
                        parsed.detected_lang.trim().to_owned()
                    };
                    return Ok((lang, segs));
                }
            }
        }
    }

    if let (Some(start), Some(end)) = (unfenced.find('['), unfenced.rfind(']')) {
        if end > start {
            if let Ok(segs) = serde_json::from_str::<Vec<PhotoSegment>>(&unfenced[start..=end]) {
                let segs: Vec<PhotoSegment> = segs
                    .into_iter()
                    .filter(|s| !s.source.trim().is_empty() || !s.translation.trim().is_empty())
                    .collect();
                if !segs.is_empty() {
                    return Ok(("auto".to_owned(), segs));
                }
            }
        }
    }

    let lines: Vec<&str> = unfenced
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !matches!(*l, "{" | "}" | "[" | "]" | "```" | "```json"))
        .collect();
    if lines.is_empty() {
        return Err("Vision AI returned no readable text.".to_owned());
    }
    let segs = lines
        .into_iter()
        .map(|l| PhotoSegment {
            prefix: String::new(),
            source: l.to_owned(),
            translation: String::new(),
            line_break: true,
            kind: "paragraph".to_owned(),
            bbox: None,
        })
        .collect();
    Ok(("auto".to_owned(), segs))
}

fn post_json_with_retry(
    url: &str,
    api_key: Option<&str>,
    local: bool,
    timeout_secs: u64,
    payload_bytes: &[u8],
) -> Result<(u16, Vec<u8>), String> {
    let timeout = timeout_secs.clamp(30, 120);
    let auth_header = api_key.map(|k| format!("Bearer {k}"));
    let mut headers: Vec<(&str, &str)> = Vec::new();
    if let Some(auth) = auth_header.as_deref() {
        headers.push(("Authorization", auth));
    }

    let mut last_code: u16 = 0;
    let mut last_body: Vec<u8> = Vec::new();

    for attempt in 0..3u8 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(1200 * u64::from(attempt)));
        }
        let resp = post_json(url, &headers, payload_bytes, timeout, local)?;
        last_code = resp.status;
        last_body = resp.body;
        if (200..300).contains(&last_code) || !matches!(last_code, 429 | 503) {
            break;
        }
    }

    Ok((last_code, last_body))
}

fn extract_api_error(body: &[u8]) -> String {
    let body_str = String::from_utf8_lossy(body);
    let trimmed = body_str.trim();
    serde_json::from_str::<serde_json::Value>(trimmed)
        .ok()
        .and_then(|v| {
            let err_obj = v
                .get("error")
                .or_else(|| v.get(0).and_then(|item| item.get("error")))?;
            err_obj
                .get("message")
                .and_then(|m| m.as_str())
                .map(str::to_owned)
                .or_else(|| Some(err_obj.to_string()))
        })
        .unwrap_or_else(|| trimmed.chars().take(260).collect())
}

pub fn vlm_target_instruction(target_lang: &str, foreign_target_lang: &str) -> String {
    match translate::normalize_target_lang(target_lang).as_str() {
        "zh" => "Translate all extracted text into natural Simplified Chinese.".to_owned(),
        "en" => "Translate all extracted text into natural English.".to_owned(),
        "ru" => "Translate all extracted text into natural Russian (Русский).".to_owned(),
        "ja" => "Translate all extracted text into natural Japanese.".to_owned(),
        "ko" => "Translate all extracted text into natural Korean.".to_owned(),
        "fr" => "Translate all extracted text into natural French.".to_owned(),
        "de" => "Translate all extracted text into natural German (Deutsch).".to_owned(),
        "es" => "Translate all extracted text into natural Spanish.".to_owned(),
        _ => {
            let foreign_name = translate::lang_display_name(
                &translate::normalize_foreign_target_lang(foreign_target_lang),
            );
            format!(
                "If the image text is primarily Chinese, translate into natural {foreign_name}; \
                 otherwise (including German, Russian, English, or other languages) translate into natural Simplified Chinese."
            )
        }
    }
}

pub fn run_photo_translate(
    image_data_url: &str,
    target_lang: &str,
    foreign_target_lang: &str,
    profile: &AiProfile,
) -> PhotoTranslateResponse {
    let model = profile.model.trim().to_owned();
    let fail = |status: &'static str, msg: String| PhotoTranslateResponse {
        status,
        provenance: "ai-vision",
        profile_name: profile.name.clone(),
        model: model.clone(),
        detected_lang: String::new(),
        segments: Vec::new(),
        source_text: String::new(),
        translation_text: String::new(),
        message: Some(msg),
        cached: false,
    };

    if let Err(e) = validate_image_data_url(image_data_url) {
        return fail("invalid_input", e);
    }

    let base = profile.base_url.trim().trim_end_matches('/');
    if !base.starts_with("https://") && !base.starts_with("http://") {
        return fail("not_configured", "Invalid AI Base URL.".to_owned());
    }
    if model.is_empty() {
        return fail(
            "not_configured",
            "No AI model selected. Open ⚙ Settings → AI Providers to select a Vision-capable model (e.g. Gemini 2.5 Flash / GLM-4.6V-Flash / Qwen2.5-VL)."
                .to_owned(),
        );
    }
    let local = is_local_or_lan_endpoint(base);
    let key = read_api_key(&profile.id);
    if key.is_none() && !local {
        return fail(
            "not_configured",
            format!(
                "No API key saved in {} for this AI profile.",
                crate::secrets::storage_label()
            ),
        );
    }

    let target_instruction = vlm_target_instruction(target_lang, foreign_target_lang);

    let system_prompt = format!(
        "You are an accurate OCR and bilingual translator. Read all text from the image in natural reading order \
         (respecting columns, headings, lists, captions, and paragraph breaks). {target_instruction}\n\
         Split paragraphs into sentence-level bilingual pairs. Keep code blocks or raw equations intact in `source` (set `kind` to `code`).\n\
         Return ONLY valid JSON with this exact schema (no markdown fences, no commentary):\n\
         {{\"detected_lang\":\"en|zh|ru|de|other\",\"segments\":[{{\"prefix\":\"\",\"source\":\"original sentence\",\"translation\":\"translated sentence\",\"line_break\":true,\"kind\":\"heading|list|paragraph|caption|code\"}}]}}\n\
         If no readable text exists in the image, return {{\"detected_lang\":\"none\",\"segments\":[]}}."
    );

    let payload = serde_json::json!({
        "model": model,
        "temperature": 0.1,
        "max_tokens": profile.max_tokens.clamp(2048, 8192),
        "messages": [
            { "role": "system", "content": system_prompt },
            {
                "role": "user",
                "content": [
                    { "type": "text", "text": "Extract and translate all readable text from this image sentence by sentence." },
                    { "type": "image_url", "image_url": { "url": image_data_url.trim() } }
                ]
            }
        ]
    });

    let url = if local && !base.ends_with("/v1") {
        format!("{base}/v1/chat/completions")
    } else {
        format!("{base}/chat/completions")
    };

    let payload_bytes = payload.to_string().into_bytes();
    let (code, body) = match post_json_with_retry(
        &url,
        key.as_deref(),
        local,
        profile.timeout_seconds.max(60),
        &payload_bytes,
    ) {
        Ok(res) => res,
        Err(e) => return fail("network_error", e),
    };

    if !(200..300).contains(&code) {
        let api_msg = extract_api_error(&body);
        let hint = if code == 400 {
            " (Ensure the selected model supports image/vision input.)"
        } else if code == 503 {
            " (Provider busy — retry shortly.)"
        } else {
            ""
        };
        return fail("provider_error", format!("HTTP {code}: {api_msg}{hint}"));
    }

    let Some(content) = serde_json::from_slice::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| {
            v.get("choices")?
                .get(0)?
                .get("message")?
                .get("content")?
                .as_str()
                .map(str::to_owned)
        })
    else {
        return fail(
            "provider_error",
            "Vision AI response did not contain message content.".to_owned(),
        );
    };

    match parse_photo_output(&content) {
        Ok((detected_lang, segments)) => {
            if segments.is_empty() {
                return fail("empty", "No readable text detected in the image.".to_owned());
            }
            let source_text = segments
                .iter()
                .map(|s| format!("{}{}", s.prefix, s.source))
                .collect::<Vec<_>>()
                .join("\n");
            let translation_text = segments
                .iter()
                .map(|s| {
                    let tr = if s.translation.trim().is_empty() {
                        s.source.as_str()
                    } else {
                        s.translation.as_str()
                    };
                    format!("{}{}", s.prefix, tr)
                })
                .collect::<Vec<_>>()
                .join("\n");
            PhotoTranslateResponse {
                status: "ok",
                provenance: "ai-vision",
                profile_name: profile.name.clone(),
                model,
                detected_lang,
                segments,
                source_text,
                translation_text,
                message: None,
                cached: false,
            }
        }
        Err(e) => fail("invalid_format", e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::AiConfig;

    #[test]
    fn validates_and_decodes_data_url_mime_and_size_bounds() {
        assert!(validate_image_data_url("data:image/jpeg;base64,AAAA1234BBBB5678==").is_ok());
        let decoded =
            decode_image_data_url("data:image/png;base64,SGVsbG8gSHktZGljdGlvbmFyeSE=").unwrap();
        assert_eq!(decoded, b"Hello Hy-dictionary!");
        assert!(validate_image_data_url("data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=").is_err());
        assert!(validate_image_data_url("https://example.com/a.jpg").is_err());
    }

    #[test]
    fn groups_ocr_lines_and_rejoins_hyphens() {
        let lines = vec![
            OcrLine {
                text: "Second paragraph.".to_owned(),
                confidence: 0.99,
                bbox: [0.10, 0.40, 0.50, 0.04],
            },
            OcrLine {
                text: "This is an algo-".to_owned(),
                confidence: 0.98,
                bbox: [0.10, 0.10, 0.50, 0.04],
            },
            OcrLine {
                text: "rithm test.".to_owned(),
                confidence: 0.97,
                bbox: [0.10, 0.15, 0.30, 0.04],
            },
        ];
        let groups = group_ocr_lines(lines);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].text, "This is an algorithm test.");
    }

    #[test]
    fn offline_translation_failure_keeps_recognized_text() {
        let mut settings = TranslationSettings::default();
        settings.online_enabled = false;
        settings.offline_engine = "none".to_owned();
        let source = "你好，今天下雪了。";
        let result = translate_native_ocr(
            vec![PhotoSegment {
                prefix: String::new(),
                source: source.to_owned(),
                translation: String::new(),
                line_break: true,
                kind: "paragraph".to_owned(),
                bbox: Some([0.1, 0.2, 0.8, 0.1]),
            }],
            "ru",
            &settings,
            std::path::Path::new("/tmp"),
            None,
        );
        assert_eq!(result.status, "ok");
        assert_eq!(result.source_text, source);
        assert!(result.message.is_some());
        assert!(result.segments.iter().all(|s| s.translation.is_empty()));
    }

    #[test]
    fn parses_native_ocr_json_with_bom_and_errors() {
        let ok = parse_native_ocr_json(
            "\u{FEFF}{\"lines\":[{\"text\":\"Hello\",\"confidence\":1.0,\"bbox\":[0.1,0.2,0.3,0.05]}]}",
        )
        .unwrap();
        assert_eq!(ok.len(), 1);
        assert!(parse_native_ocr_json("{\"error\":\"no language pack\"}").is_err());
    }

    #[test]
    fn unconfigured_profile_never_hits_network() {
        let cfg = AiConfig::default();
        let res = run_photo_translate(
            "data:image/jpeg;base64,AAAA1234BBBB5678==",
            "auto",
            "en",
            &cfg.profiles[0],
        );
        assert_eq!(res.status, "not_configured");
    }

    #[test]
    fn builds_vlm_instructions_for_russian_and_auto_foreign_target() {
        assert!(vlm_target_instruction("ru", "en").contains("Russian (Русский)"));
        assert!(vlm_target_instruction("de", "en").contains("German (Deutsch)"));
        assert!(vlm_target_instruction("zh", "en").contains("Simplified Chinese"));
        assert!(vlm_target_instruction("auto", "ru").contains("Russian (Русский)"));
        assert!(vlm_target_instruction("auto", "de").contains("German (Deutsch)"));
        assert!(vlm_target_instruction("auto", "en").contains("English"));
        assert!(vlm_target_instruction("auto", "en").contains("German"));
    }

    #[cfg(target_os = "macos")]
    fn encode_rgb_png(width: u32, height: u32, gray_pixels: &[u8]) -> Vec<u8> {
        fn crc32(data: &[u8]) -> u32 {
            let mut crc: u32 = 0xFFFF_FFFF;
            for &b in data {
                crc ^= u32::from(b);
                for _ in 0..8 {
                    let mask = (crc & 1).wrapping_neg();
                    crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
                }
            }
            !crc
        }
        fn push_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let start = out.len();
            out.extend_from_slice(tag);
            out.extend_from_slice(data);
            let c = crc32(&out[start..]);
            out.extend_from_slice(&c.to_be_bytes());
        }
        // Raw RGB scanlines (filter=0 per row) wrapped in stored (uncompressed) zlib blocks
        let mut raw = Vec::with_capacity((width as usize * 3 + 1) * height as usize);
        for y in 0..height as usize {
            raw.push(0);
            for &g in &gray_pixels[y * width as usize..(y + 1) * width as usize] {
                raw.push(g);
                raw.push(g);
                raw.push(g);
            }
        }
        let mut zlib = vec![0x78, 0x01];
        let mut s1: u32 = 1;
        let mut s2: u32 = 0;
        for &b in &raw {
            s1 = (s1 + u32::from(b)) % 65521;
            s2 = (s2 + s1) % 65521;
        }
        let mut pos = 0usize;
        while pos < raw.len() {
            let end = (pos + 65535).min(raw.len());
            let len = (end - pos) as u16;
            let is_final = u8::from(end == raw.len());
            zlib.push(is_final);
            zlib.extend_from_slice(&len.to_le_bytes());
            zlib.extend_from_slice(&(!len).to_le_bytes());
            zlib.extend_from_slice(&raw[pos..end]);
            pos = end;
        }
        let adler = (s2 << 16) | s1;
        zlib.extend_from_slice(&adler.to_be_bytes());

        let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10];
        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
        push_chunk(&mut png, b"IHDR", &ihdr);
        push_chunk(&mut png, b"IDAT", &zlib);
        push_chunk(&mut png, b"IEND", &[]);
        png
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn apple_vision_recognizes_rendered_cyrillic_png() {
        // Render crisp high-contrast Cyrillic text ("ПРИВЕТ МИР") onto a white PNG canvas.
        let glyph = |ch: char| -> [&'static str; 9] {
            match ch {
                'П' => [
                    "#######",
                    "#.....#",
                    "#.....#",
                    "#.....#",
                    "#.....#",
                    "#.....#",
                    "#.....#",
                    "#.....#",
                    "#.....#",
                ],
                'Р' => [
                    "######.",
                    "#.....#",
                    "#.....#",
                    "#.....#",
                    "######.",
                    "#......",
                    "#......",
                    "#......",
                    "#......",
                ],
                'И' => [
                    "#.....#",
                    "#....##",
                    "#...#.#",
                    "#..#..#",
                    "#.#...#",
                    "##....#",
                    "#.....#",
                    "#.....#",
                    "#.....#",
                ],
                'В' => [
                    "#####..",
                    "#....#.",
                    "#....#.",
                    "#....#.",
                    "#####..",
                    "#.....#",
                    "#.....#",
                    "#.....#",
                    "######.",
                ],
                'Е' => [
                    "#######",
                    "#......",
                    "#......",
                    "#......",
                    "######.",
                    "#......",
                    "#......",
                    "#......",
                    "#######",
                ],
                'Т' => [
                    "#######",
                    "...#...",
                    "...#...",
                    "...#...",
                    "...#...",
                    "...#...",
                    "...#...",
                    "...#...",
                    "...#...",
                ],
                'М' => [
                    "#.....#",
                    "##...##",
                    "#.#.#.#",
                    "#..#..#",
                    "#.....#",
                    "#.....#",
                    "#.....#",
                    "#.....#",
                    "#.....#",
                ],
                _ => [
                    ".......",
                    ".......",
                    ".......",
                    ".......",
                    ".......",
                    ".......",
                    ".......",
                    ".......",
                    ".......",
                ],
            }
        };

        let text = "ПРИВЕТ МИР";
        let scale = 6usize;
        let pad_x = 60usize;
        let pad_y = 60usize;
        let char_adv = 10usize * scale;
        let w = pad_x * 2 + text.chars().count() * char_adv;
        let h = pad_y * 2 + 9 * scale;
        let mut pixels = vec![255u8; w * h];

        for (idx, ch) in text.chars().enumerate() {
            let rows = glyph(ch);
            let ox = pad_x + idx * char_adv;
            for (ry, row) in rows.iter().enumerate() {
                for (rx, b) in row.bytes().enumerate() {
                    if b == b'#' {
                        for dy in 0..scale {
                            for dx in 0..scale {
                                let py = pad_y + ry * scale + dy;
                                let px = ox + rx * scale + dx;
                                pixels[py * w + px] = 0;
                            }
                        }
                    }
                }
            }
        }

        let png = encode_rgb_png(w as u32, h as u32, &pixels);
        let lines = match run_native_ocr_bytes(&png) {
            Ok(l) => l,
            Err(e) if std::env::var_os("CI").is_some() && e.contains("CVPixelBuffer") => {
                eprintln!("Skipping live Vision OCR assertion on headless CI VM without GPU: {e}");
                return;
            }
            Err(e) => panic!("Apple Vision OCR failed on Cyrillic PNG: {e:?}"),
        };
        let joined: String = lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        eprintln!("Apple Vision Cyrillic OCR output: {joined:?}");
        let has_cyrillic = joined.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
        assert!(
            has_cyrillic,
            "Expected Apple Vision ru-RU OCR to recognize Cyrillic characters, got: {joined:?}"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn apple_vision_recognizes_rendered_german_png() {
        // Render crisp high-contrast German text ("Größe, Übung und Straße in München.")
        // using macOS AppKit / CoreGraphics via a short inline script or fallback bitmap.
        let tmp_png = std::env::temp_dir().join(format!(
            "hy-vision-de-{}.png",
            std::process::id()
        ));
        let rendered_via_cg = std::process::Command::new("/usr/bin/swift")
            .args([
                "-e",
                r#"
import AppKit
let args = CommandLine.arguments
let outPath = args[1]
let text = "Größe, Übung und Straße in München."
let width = 1200, height = 160
let rep = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height,
    bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
    colorSpaceName: .calibratedRGB, bytesPerRow: 0, bitsPerPixel: 0
)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
NSColor.white.setFill()
NSRect(x: 0, y: 0, width: width, height: height).fill()
let font = NSFont(name: "Helvetica", size: 54) ?? NSFont.systemFont(ofSize: 54)
let attrs: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: NSColor.black]
NSAttributedString(string: text, attributes: attrs).draw(at: NSPoint(x: 40, y: 48))
NSGraphicsContext.restoreGraphicsState()
let data = rep.representation(using: .png, properties: [:])!
try! data.write(to: URL(fileURLWithPath: outPath))
"#,
                &tmp_png.to_string_lossy(),
            ])
            .output()
            .is_ok_and(|o| o.status.success() && tmp_png.is_file());

        let png = if rendered_via_cg {
            let bytes = std::fs::read(&tmp_png).unwrap();
            let _ = std::fs::remove_file(&tmp_png);
            bytes
        } else {
            // Pure-Rust fallback bitmap if swift is unavailable
            let glyph = |ch: char| -> [&'static str; 12] {
                match ch {
                    'G' => [
                        "........",
                        "........",
                        ".######.",
                        "##....##",
                        "##......",
                        "##..####",
                        "##....##",
                        "##....##",
                        ".######.",
                        "........",
                        "........",
                        "........",
                    ],
                    'R' => [
                        "........",
                        "........",
                        "#######.",
                        "##....##",
                        "##....##",
                        "#######.",
                        "##...##.",
                        "##....##",
                        "##....##",
                        "........",
                        "........",
                        "........",
                    ],
                    'Ö' => [
                        ".##..##.",
                        "........",
                        ".######.",
                        "##....##",
                        "##....##",
                        "##....##",
                        "##....##",
                        "##....##",
                        ".######.",
                        "........",
                        "........",
                        "........",
                    ],
                    'Ü' => [
                        ".##..##.",
                        "........",
                        "##....##",
                        "##....##",
                        "##....##",
                        "##....##",
                        "##....##",
                        "##....##",
                        ".######.",
                        "........",
                        "........",
                        "........",
                    ],
                    'Ä' => [
                        ".##..##.",
                        "........",
                        "..####..",
                        ".##..##.",
                        "##....##",
                        "########",
                        "##....##",
                        "##....##",
                        "##....##",
                        "........",
                        "........",
                        "........",
                    ],
                    'ß' => [
                        "........",
                        "..####..",
                        ".##..##.",
                        ".##..##.",
                        ".#####..",
                        ".##..##.",
                        ".##...##",
                        ".##...##",
                        ".#####..",
                        ".##.....",
                        "........",
                        "........",
                    ],
                    'E' => [
                        "........",
                        "........",
                        "########",
                        "##......",
                        "##......",
                        "######..",
                        "##......",
                        "##......",
                        "########",
                        "........",
                        "........",
                        "........",
                    ],
                    'B' => [
                        "........",
                        "........",
                        "#######.",
                        "##....##",
                        "##....##",
                        "#######.",
                        "##....##",
                        "##....##",
                        "#######.",
                        "........",
                        "........",
                        "........",
                    ],
                    'U' => [
                        "........",
                        "........",
                        "##....##",
                        "##....##",
                        "##....##",
                        "##....##",
                        "##....##",
                        "##....##",
                        ".######.",
                        "........",
                        "........",
                        "........",
                    ],
                    'N' => [
                        "........",
                        "........",
                        "##....##",
                        "###...##",
                        "####..##",
                        "##.##.##",
                        "##..####",
                        "##...###",
                        "##....##",
                        "........",
                        "........",
                        "........",
                    ],
                    'S' => [
                        "........",
                        "........",
                        ".######.",
                        "##....##",
                        "##......",
                        ".######.",
                        "......##",
                        "##....##",
                        ".######.",
                        "........",
                        "........",
                        "........",
                    ],
                    'T' => [
                        "........",
                        "........",
                        "########",
                        "...##...",
                        "...##...",
                        "...##...",
                        "...##...",
                        "...##...",
                        "...##...",
                        "........",
                        "........",
                        "........",
                    ],
                    'A' => [
                        "........",
                        "........",
                        "..####..",
                        ".##..##.",
                        "##....##",
                        "########",
                        "##....##",
                        "##....##",
                        "##....##",
                        "........",
                        "........",
                        "........",
                    ],
                    _ => ["........"; 12],
                }
            };
            let text = "GRÖßE ÜBUNG STRÄßE";
            let scale = 6usize;
            let pad_x = 60usize;
            let pad_y = 60usize;
            let char_adv = 10usize * scale;
            let w = pad_x * 2 + text.chars().count() * char_adv;
            let h = pad_y * 2 + 12 * scale;
            let mut pixels = vec![255u8; w * h];
            for (idx, ch) in text.chars().enumerate() {
                let rows = glyph(ch);
                let ox = pad_x + idx * char_adv;
                for (ry, row) in rows.iter().enumerate() {
                    for (rx, b) in row.bytes().enumerate() {
                        if b == b'#' {
                            for dy in 0..scale {
                                for dx in 0..scale {
                                    pixels[(pad_y + ry * scale + dy) * w + (ox + rx * scale + dx)] = 0;
                                }
                            }
                        }
                    }
                }
            }
            encode_rgb_png(w as u32, h as u32, &pixels)
        };

        let lines = match run_native_ocr_bytes(&png) {
            Ok(l) => l,
            Err(e) if std::env::var_os("CI").is_some() && e.contains("CVPixelBuffer") => {
                eprintln!("Skipping live Vision OCR assertion on headless CI VM without GPU: {e}");
                return;
            }
            Err(e) => panic!("Apple Vision OCR failed on German PNG: {e:?}"),
        };
        let joined: String = lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        eprintln!("Apple Vision German OCR output (cg={rendered_via_cg}): {joined:?}");
        if rendered_via_cg {
            assert!(
                joined.contains("Größe") && joined.contains("Übung") && joined.contains("Straße") && joined.contains("München"),
                "Expected Apple Vision de-DE OCR to recognize German umlauts & ß, got: {joined:?}"
            );
        } else {
            assert!(
                joined.chars().any(|c| matches!(c, 'ä' | 'ö' | 'ü' | 'Ä' | 'Ö' | 'Ü' | 'ß')),
                "Expected Apple Vision de-DE OCR to recognize German diacritics, got: {joined:?}"
            );
        }
    }

    #[test]
    fn load_local_photo_bytes_validates_type_and_file() {
        let dir = std::env::temp_dir().join(format!("hy-photo-drop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // Directory rejected
        assert!(load_local_photo_bytes(&dir)
            .unwrap_err()
            .contains("not a regular file"));

        // SVG rejected explicitly
        let svg_path = dir.join("diagram.svg");
        std::fs::write(&svg_path, b"<svg></svg>").unwrap();
        assert!(load_local_photo_bytes(&svg_path)
            .unwrap_err()
            .contains("SVG images are not supported"));

        // Non-image rejected
        let txt_path = dir.join("notes.txt");
        std::fs::write(&txt_path, b"hello").unwrap();
        assert!(load_local_photo_bytes(&txt_path)
            .unwrap_err()
            .contains("JPEG, PNG, or WebP"));

        // Empty PNG rejected
        let empty_png = dir.join("empty.png");
        std::fs::write(&empty_png, b"").unwrap();
        assert!(load_local_photo_bytes(&empty_png)
            .unwrap_err()
            .contains("empty"));

        // Valid PNG bytes returned
        let valid_png = dir.join("sample.PNG");
        std::fs::write(&valid_png, b"\x89PNG\r\n\x1a\nfake").unwrap();
        assert_eq!(load_local_photo_bytes(&valid_png).unwrap(), b"\x89PNG\r\n\x1a\nfake");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
