use hy_core::catalog::{self, Catalog, ImportError, ModuleVisibility, SourceControls};
use hy_core::resources::ResourceStore;
use hy_core::sanitize::sanitize_entry_html;
use hy_core::sentence::{self, SentenceToken};
use hy_core::structured::{self, StructuredEntry};
use hy_core::{Dictionary, Hit, LookupError, MatchKind, RedirectStatus};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::http::{Response, StatusCode};
use tauri::{Emitter, Manager};

mod ai;
#[cfg(desktop)]
mod bridge;
mod clipboard;
mod clipboard_watch;
mod history;
mod platform;
mod secrets;
mod translate;
use ai::{AiConfig, AiConfigView, AiProfile, AiSupplementResponse};
use clipboard_watch::ClipboardSettings;
use history::HistoryStore;
use translate::{OfflineModelStatus, TranslationResult, TranslationSettings};

struct Inner {
    catalog: Catalog,
    catalog_path: PathBuf,
    settings_path: PathBuf,
    ai_settings_path: PathBuf,
    history_path: PathBuf,
    clipboard_path: PathBuf,
    app_data_dir: PathBuf,
    index_dir: PathBuf,
    open: HashMap<u32, Result<Dictionary, String>>,
    resources: HashMap<u32, ResourceStore>,
    translation: TranslationSettings,
    tr_cache: HashMap<String, TranslationResult>,
    ai: AiConfig,
    ai_cache: HashMap<String, AiSupplementResponse>,
    history: HistoryStore,
    clipboard: ClipboardSettings,
    popup_pinned: bool,
    self_copy_guard: Option<(std::time::Instant, String)>,
}

struct AppState(Arc<Mutex<Inner>>);

#[cfg(desktop)]
struct BridgeState(Mutex<bridge::BridgeManager>);

#[cfg(desktop)]
struct TrayMenuState {
    toggle_copy: tauri::menu::CheckMenuItem<tauri::Wry>,
    mode_single: tauri::menu::CheckMenuItem<tauri::Wry>,
    mode_double: tauri::menu::CheckMenuItem<tauri::Wry>,
}

#[derive(Serialize)]
struct HitDto {
    source_id: u32,
    source_name: String,
    headword: String,
    raw: String,
    rendered_html: String,
    structured: StructuredEntry,
    redirect: &'static str,
    redirected_from: Option<String>,
    match_kind: &'static str,
    matched_via: Option<String>,
}

#[derive(Serialize)]
struct SearchResponse {
    hits: Vec<HitDto>,
    /// Hits retrieved from sources whose display is disabled.
    hidden_hits: usize,
    /// Sources that failed; one broken source never hides another's results.
    source_errors: Vec<String>,
}

#[derive(Serialize)]
struct SourceDto {
    id: u32,
    name: String,
    alias: Option<String>,
    display_name: String,
    entry_count: u64,
    has_mdd: bool,
    resource_count: Option<u64>,
    error: Option<String>,
    retrieve_enabled: bool,
    display_enabled: bool,
    priority: i32,
    top_n: Option<usize>,
}

fn to_dto(source_id: u32, source_name: &str, hit: Hit) -> (u8, HitDto) {
    let rank = hit.match_kind.rank();
    let (redirect, redirected_from) = match hit.redirect {
        RedirectStatus::None => ("none", None),
        RedirectStatus::Followed { from } => ("followed", Some(from)),
        RedirectStatus::Missing => ("missing", None),
        RedirectStatus::Cycle => ("cycle", None),
        RedirectStatus::DepthExceeded => ("depth_exceeded", None),
        RedirectStatus::Malformed => ("malformed", None),
    };
    let (match_kind, matched_via) = match hit.match_kind {
        MatchKind::Exact => ("exact", None),
        MatchKind::Inflection { lemma } => ("inflection", Some(lemma)),
        MatchKind::PhraseFallback { matched } => ("phrase_fallback", Some(matched)),
    };
    let rendered_html = sanitize_entry_html(&hit.raw, source_id);
    let structured = structured::extract(&hit.raw);
    (
        rank,
        HitDto {
            source_id,
            source_name: source_name.to_owned(),
            headword: hit.headword,
            raw: hit.raw,
            rendered_html,
            structured,
            redirect,
            redirected_from,
            match_kind,
            matched_via,
        },
    )
}

fn lock<'a>(state: &'a tauri::State<AppState>) -> Result<std::sync::MutexGuard<'a, Inner>, String> {
    state.0.lock().map_err(|_| "state poisoned".to_owned())
}

fn sources_dto(inner: &Inner) -> Vec<SourceDto> {
    inner
        .catalog
        .ordered_sources()
        .into_iter()
        .map(|s| SourceDto {
            id: s.id,
            name: s.name.clone(),
            alias: s.alias.clone(),
            display_name: s.display_name().to_owned(),
            entry_count: s.entry_count,
            has_mdd: s.mdd.is_some(),
            resource_count: s.resource_count,
            error: inner.open.get(&s.id).and_then(|r| r.as_ref().err().cloned()),
            retrieve_enabled: s.controls.retrieve_enabled,
            display_enabled: s.controls.display_enabled,
            priority: s.controls.priority,
            top_n: s.controls.top_n,
        })
        .collect()
}

/// Opens a source with its persistent index; logs only state and timing.
fn open_source(index_dir: &std::path::Path, mdx: &std::path::Path) -> Result<Dictionary, String> {
    let started = std::time::Instant::now();
    match Dictionary::open_indexed(mdx, index_dir) {
        Ok((d, state)) => {
            eprintln!("index {:?} open_seconds={:.3}", state, started.elapsed().as_secs_f64());
            Ok(d)
        }
        Err(e) => Err(e.to_string()),
    }
}

fn describe(e: &ImportError) -> String {
    e.to_string()
}

fn import_path(inner: &mut Inner, path: PathBuf) -> Result<(), String> {
    let source = catalog::inspect(&path).map_err(|e| describe(&e))?;
    let mdx = source.mdx.clone();
    let mdd = source.mdd.clone();
    let id = inner.catalog.add(source).map_err(|e| describe(&e))?;
    let opened = open_source(&inner.index_dir, &mdx);
    inner.open.insert(id, opened);
    inner
        .resources
        .insert(id, ResourceStore::open_for_source(&mdx, mdd.as_deref()));
    inner.catalog.save(&inner.catalog_path)
}

#[tauri::command]
fn list_sources(state: tauri::State<AppState>) -> Result<Vec<SourceDto>, String> {
    let inner = lock(&state)?;
    Ok(sources_dto(&inner))
}

#[tauri::command]
async fn import_dictionary(
    path: String,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<SourceDto>, String> {
    let index_dir = {
        let inner = lock(&state)?;
        inner.index_dir.clone()
    };
    let mdx_input = PathBuf::from(path);
    let (source, opened, store) = tauri::async_runtime::spawn_blocking(move || {
        let source = catalog::inspect(&mdx_input).map_err(|e| describe(&e))?;
        let opened = open_source(&index_dir, &source.mdx);
        let store = ResourceStore::open_for_source(&source.mdx, source.mdd.as_deref());
        Ok::<_, String>((source, opened, store))
    })
    .await
    .map_err(|e| format!("import task failed: {e}"))??;

    let mut inner = lock(&state)?;
    let id = inner.catalog.add(source).map_err(|e| describe(&e))?;
    inner.open.insert(id, opened);
    inner.resources.insert(id, store);
    inner.catalog.save(&inner.catalog_path)?;
    Ok(sources_dto(&inner))
}

#[tauri::command]
fn rename_source(
    id: u32,
    alias: Option<String>,
    state: tauri::State<AppState>,
) -> Result<Vec<SourceDto>, String> {
    let mut inner = lock(&state)?;
    if !inner.catalog.set_alias(id, alias) {
        return Err(format!("unknown source id {id}"));
    }
    inner.catalog.save(&inner.catalog_path)?;
    Ok(sources_dto(&inner))
}

#[tauri::command]
fn remove_source(id: u32, state: tauri::State<AppState>) -> Result<Vec<SourceDto>, String> {
    let mut inner = lock(&state)?;
    inner.catalog.remove(id);
    inner.open.remove(&id);
    inner.resources.remove(&id);
    inner.catalog.save(&inner.catalog_path)?;
    Ok(sources_dto(&inner))
}

#[tauri::command]
fn update_source_controls(
    id: u32,
    retrieve_enabled: bool,
    display_enabled: bool,
    priority: i32,
    top_n: Option<usize>,
    state: tauri::State<AppState>,
) -> Result<Vec<SourceDto>, String> {
    let mut inner = lock(&state)?;
    let controls = SourceControls {
        retrieve_enabled,
        display_enabled,
        priority,
        top_n,
    };
    if !inner.catalog.update_controls(id, controls) {
        return Err(format!("unknown source id {id}"));
    }
    inner.catalog.save(&inner.catalog_path)?;
    Ok(sources_dto(&inner))
}

#[tauri::command]
fn reorder_sources(ids: Vec<u32>, state: tauri::State<AppState>) -> Result<Vec<SourceDto>, String> {
    let mut inner = lock(&state)?;
    inner.catalog.reorder_sources(&ids);
    inner.catalog.save(&inner.catalog_path)?;
    Ok(sources_dto(&inner))
}

fn execute_search(inner: &Inner, query: &str) -> SearchResponse {
    let mut ranked: Vec<((u8, i32, u32), HitDto)> = Vec::new();
    let mut hidden_hits = 0usize;
    let mut source_errors = Vec::new();
    for s in inner.catalog.ordered_sources() {
        if !s.controls.retrieve_enabled {
            continue;
        }
        match inner.open.get(&s.id) {
            Some(Ok(d)) => match d.lookup(query) {
                Ok(mut found) => {
                    if let Some(limit) = s.controls.top_n {
                        found.truncate(limit);
                    }
                    if !s.controls.display_enabled {
                        hidden_hits += found.len();
                        continue;
                    }
                    for h in found {
                        let (rank, dto) = to_dto(s.id, s.display_name(), h);
                        ranked.push(((rank, s.controls.priority, s.id), dto));
                    }
                }
                Err(LookupError::EmptyQuery) => {
                    return SearchResponse {
                        hits: Vec::new(),
                        hidden_hits: 0,
                        source_errors,
                    };
                }
                Err(e) => source_errors.push(format!("{}: {e}", s.name)),
            },
            Some(Err(e)) => source_errors.push(format!("{}: {e}", s.name)),
            None => source_errors.push(format!("{}: not opened", s.name)),
        }
    }
    ranked.sort_by_key(|(key, _)| *key);
    let hits = ranked.into_iter().map(|(_, dto)| dto).collect();
    SearchResponse {
        hits,
        hidden_hits,
        source_errors,
    }
}

#[derive(Serialize)]
struct SentenceAnalysis {
    is_sentence: bool,
    tokens: Vec<SentenceToken>,
    translation: Option<TranslationResult>,
}

#[tauri::command]
fn get_module_visibility(state: tauri::State<AppState>) -> Result<ModuleVisibility, String> {
    let inner = lock(&state)?;
    Ok(inner.catalog.modules.clone())
}

#[tauri::command]
fn set_module_visibility(
    modules: ModuleVisibility,
    state: tauri::State<AppState>,
) -> Result<ModuleVisibility, String> {
    let mut inner = lock(&state)?;
    inner.catalog.modules = modules;
    inner.catalog.save(&inner.catalog_path)?;
    Ok(inner.catalog.modules.clone())
}

#[tauri::command]
fn get_translation_settings(state: tauri::State<AppState>) -> Result<TranslationSettings, String> {
    let inner = lock(&state)?;
    Ok(inner.translation.clone())
}

#[tauri::command]
fn set_translation_settings(
    settings: TranslationSettings,
    state: tauri::State<AppState>,
) -> Result<TranslationSettings, String> {
    let mut inner = lock(&state)?;
    let text = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    platform::atomic_write(&inner.settings_path, text.as_bytes())?;
    inner.translation = settings;
    inner.tr_cache.clear();
    Ok(inner.translation.clone())
}

#[tauri::command]
async fn analyze_sentence(
    query: String,
    force_sentence: Option<bool>,
    state: tauri::State<'_, AppState>,
) -> Result<SentenceAnalysis, String> {
    let is_sent = force_sentence.unwrap_or_else(|| sentence::is_sentence_query(&query));
    if !is_sent {
        return Ok(SentenceAnalysis {
            is_sentence: false,
            tokens: Vec::new(),
            translation: None,
        });
    }
    let (tokens, translation_settings, app_data_dir, ai_profile, cached) = {
        let inner = lock(&state)?;
        let tokens = sentence::tokenize_sentence(&query, |_| false);
        let cached = inner.tr_cache.get(query.trim()).cloned();
        let pid = if inner.translation.online_ai_profile_id.trim().is_empty() {
            inner.ai.active_profile_id.as_str()
        } else {
            inner.translation.online_ai_profile_id.trim()
        };
        let ai_profile = inner
            .ai
            .profiles
            .iter()
            .find(|p| p.id == pid)
            .or_else(|| inner.ai.profiles.first())
            .cloned();
        (
            tokens,
            inner.translation.clone(),
            inner.app_data_dir.clone(),
            ai_profile,
            cached,
        )
    };
    let translation = if let Some(hit) = cached {
        hit
    } else {
        let q_clone = query.clone();
        let res = tauri::async_runtime::spawn_blocking(move || {
            translate::translate_sentence_with_ai(
                &q_clone,
                &translation_settings,
                &app_data_dir,
                ai_profile.as_ref(),
            )
        })
        .await
        .map_err(|e| format!("translation task failed: {e}"))?;
        if res.status == "translated" {
            if let Ok(mut inner) = lock(&state) {
                inner.tr_cache.insert(query.trim().to_owned(), res.clone());
            }
        }
        res
    };

    Ok(SentenceAnalysis {
        is_sentence: true,
        tokens,
        translation: Some(translation),
    })
}

#[tauri::command]
fn get_ai_config(state: tauri::State<AppState>) -> Result<AiConfigView, String> {
    let inner = lock(&state)?;
    Ok(ai::config_view(&inner.ai))
}

#[tauri::command]
fn save_ai_profile(
    profile: AiProfile,
    state: tauri::State<AppState>,
) -> Result<AiConfigView, String> {
    let mut inner = lock(&state)?;
    if let Some(existing) = inner.ai.profiles.iter_mut().find(|p| p.id == profile.id) {
        *existing = profile;
    } else {
        inner.ai.profiles.insert(0, profile);
    }
    ai::save_config(&inner.ai_settings_path, &inner.ai)?;
    inner.ai_cache.clear();
    Ok(ai::config_view(&inner.ai))
}

#[tauri::command]
fn reorder_ai_profiles(
    ids: Vec<String>,
    state: tauri::State<AppState>,
) -> Result<AiConfigView, String> {
    let mut inner = lock(&state)?;
    let mut ordered = Vec::with_capacity(inner.ai.profiles.len());
    for id in &ids {
        if let Some(pos) = inner.ai.profiles.iter().position(|p| &p.id == id) {
            ordered.push(inner.ai.profiles.remove(pos));
        }
    }
    ordered.extend(inner.ai.profiles.drain(..));
    inner.ai.profiles = ordered;
    ai::save_config(&inner.ai_settings_path, &inner.ai)?;
    Ok(ai::config_view(&inner.ai))
}

#[tauri::command]
fn delete_ai_profile(id: String, state: tauri::State<AppState>) -> Result<AiConfigView, String> {
    let mut inner = lock(&state)?;
    if inner.ai.profiles.len() <= 1 {
        return Err("At least one AI profile must remain.".to_owned());
    }
    inner.ai.profiles.retain(|p| p.id != id);
    let _ = ai::clear_api_key(&id);
    if inner.ai.active_profile_id == id {
        inner.ai.active_profile_id = inner.ai.profiles[0].id.clone();
    }
    ai::save_config(&inner.ai_settings_path, &inner.ai)?;
    inner.ai_cache.clear();
    Ok(ai::config_view(&inner.ai))
}

#[tauri::command]
fn set_active_ai_profile(id: String, state: tauri::State<AppState>) -> Result<AiConfigView, String> {
    let mut inner = lock(&state)?;
    if !inner.ai.profiles.iter().any(|p| p.id == id) {
        return Err(format!("Unknown AI profile: {id}"));
    }
    inner.ai.active_profile_id = id;
    ai::save_config(&inner.ai_settings_path, &inner.ai)?;
    Ok(ai::config_view(&inner.ai))
}

#[tauri::command]
fn save_ai_profile_key(
    profile_id: String,
    api_key: String,
    state: tauri::State<AppState>,
) -> Result<AiConfigView, String> {
    ai::save_api_key(&profile_id, &api_key)?;
    let mut inner = lock(&state)?;
    inner.ai_cache.clear();
    Ok(ai::config_view(&inner.ai))
}

#[tauri::command]
fn clear_ai_profile_key(
    profile_id: String,
    state: tauri::State<AppState>,
) -> Result<AiConfigView, String> {
    ai::clear_api_key(&profile_id)?;
    let mut inner = lock(&state)?;
    inner.ai_cache.clear();
    Ok(ai::config_view(&inner.ai))
}

#[tauri::command]
async fn fetch_ai_models(
    profile_id: String,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<String>, String> {
    let profile = {
        let inner = lock(&state)?;
        inner
            .ai
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
            .ok_or_else(|| format!("Unknown AI profile: {profile_id}"))?
    };
    tauri::async_runtime::spawn_blocking(move || ai::fetch_models(&profile))
        .await
        .map_err(|e| format!("fetch models failed: {e}"))?
}

#[derive(Clone, Serialize)]
struct AiStreamChunk {
    stream_id: String,
    delta: String,
}

#[tauri::command]
async fn run_ai_supplement(
    tasks: Vec<String>,
    query: String,
    context: Option<String>,
    profile_id: Option<String>,
    stream_id: Option<String>,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<AiSupplementResponse, String> {
    let (profile, cache_key, cached) = {
        let inner = lock(&state)?;
        let pid = profile_id
            .as_deref()
            .unwrap_or(&inner.ai.active_profile_id);
        let profile = inner
            .ai
            .profiles
            .iter()
            .find(|p| p.id == pid)
            .or_else(|| inner.ai.profiles.first())
            .cloned()
            .ok_or_else(|| "No AI profile configured".to_owned())?;
        let mut sorted_tasks = tasks.clone();
        sorted_tasks.sort();
        let key = format!(
            "{}|{}|{}|{}|{}",
            profile.id,
            profile.model,
            sorted_tasks.join(","),
            query.trim(),
            context.as_deref().unwrap_or("").trim()
        );
        let cached = inner.ai_cache.get(&key).cloned();
        (profile, key, cached)
    };
    if let Some(mut hit) = cached {
        hit.cached = true;
        return Ok(hit);
    }
    let sid = stream_id.unwrap_or_default();
    let app_clone = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        ai::run_supplement_stream(&tasks, &query, context.as_deref(), &profile, |delta| {
            if !sid.is_empty() {
                let _ = app_clone.emit(
                    "ai-stream-chunk",
                    AiStreamChunk {
                        stream_id: sid.clone(),
                        delta: delta.to_owned(),
                    },
                );
            }
        })
    })
    .await
    .map_err(|e| format!("AI task failed: {e}"))?;
    if res.status == "ok" {
        if let Ok(mut inner) = lock(&state) {
            inner.ai_cache.insert(cache_key, res.clone());
        }
    }
    Ok(res)
}

#[tauri::command]
fn get_offline_model_status(state: tauri::State<AppState>) -> Result<OfflineModelStatus, String> {
    let inner = lock(&state)?;
    Ok(translate::offline_model_status(&inner.app_data_dir))
}

#[tauri::command]
async fn install_offline_model(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<OfflineModelStatus, String> {
    let app_data_dir = {
        let inner = lock(&state)?;
        inner.app_data_dir.clone()
    };
    let app_clone = app.clone();
    let status = tauri::async_runtime::spawn_blocking(move || {
        translate::install_offline_model(&app_data_dir, |msg| {
            let _ = app_clone.emit("offline-model-progress", msg.to_owned());
        })
    })
    .await
    .map_err(|e| format!("Install task failed: {e}"))??;
    if let Ok(mut inner) = lock(&state) {
        inner.tr_cache.clear();
    }
    Ok(status)
}

#[tauri::command]
fn has_deepl_key() -> bool {
    translate::read_deepl_key().is_some()
}

#[tauri::command]
fn save_deepl_key(api_key: String, state: tauri::State<AppState>) -> Result<bool, String> {
    translate::save_deepl_key(&api_key)?;
    if let Ok(mut inner) = lock(&state) {
        inner.tr_cache.clear();
    }
    Ok(true)
}

#[tauri::command]
fn clear_deepl_key(state: tauri::State<AppState>) -> Result<bool, String> {
    translate::clear_deepl_key()?;
    if let Ok(mut inner) = lock(&state) {
        inner.tr_cache.clear();
    }
    Ok(false)
}

#[tauri::command]
fn remove_offline_model(state: tauri::State<AppState>) -> Result<OfflineModelStatus, String> {
    let mut inner = lock(&state)?;
    let status = translate::remove_offline_model(&inner.app_data_dir)?;
    inner.tr_cache.clear();
    Ok(status)
}

#[derive(Serialize)]
struct PlatformInfo {
    os: &'static str,
    secret_storage: &'static str,
}

#[tauri::command]
fn get_platform_info() -> PlatformInfo {
    PlatformInfo {
        os: platform::os_name(),
        secret_storage: secrets::storage_label(),
    }
}

/// Reads plain text from the system clipboard. Only called when user explicitly enables
/// Clipboard Watch (PRD §9.2).
#[tauri::command]
fn read_clipboard() -> Result<String, String> {
    clipboard::read_text()
}

/// Writes plain text to the system clipboard (reliable fallback for Copy buttons
/// across WKWebView, WebView2, and WebKitGTK), and marks it as self-copied so
/// Clipboard Watch never self-triggers.
#[tauri::command]
fn write_clipboard(text: String, state: tauri::State<AppState>) -> Result<(), String> {
    if let Ok(mut inner) = lock(&state) {
        inner.self_copy_guard = Some((std::time::Instant::now(), text.trim().to_owned()));
    }
    clipboard::write_text(&text)
}

#[tauri::command]
fn mark_self_copy(text: String, state: tauri::State<AppState>) -> Result<(), String> {
    let mut inner = lock(&state)?;
    inner.self_copy_guard = Some((std::time::Instant::now(), text.trim().to_owned()));
    Ok(())
}

#[cfg(desktop)]
#[derive(Debug, Clone, Default, Serialize)]
struct ShortcutStatus {
    toggle_ok: bool,
    toggle_error: Option<String>,
    open_ok: bool,
    open_error: Option<String>,
}

#[cfg(desktop)]
struct ShortcutStatusState(Mutex<ShortcutStatus>);

#[cfg(desktop)]
fn toggle_main_window(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let visible = w.is_visible().unwrap_or(false);
        let focused = w.is_focused().unwrap_or(false);
        if visible && focused {
            let _ = w.hide();
        } else {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
            let _ = w.emit("focus-search-input", ());
        }
    }
}

#[cfg(desktop)]
fn apply_global_shortcuts(app: &tauri::AppHandle, settings: &ClipboardSettings) -> ShortcutStatus {
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    let mut st = ShortcutStatus::default();

    let toggle_sc = settings.toggle_shortcut.trim();
    if !toggle_sc.is_empty() {
        match gs.on_shortcut(toggle_sc, |app, _sc, event| {
            if event.state == ShortcutState::Pressed {
                let state = app.state::<AppState>();
                let updated = {
                    let Ok(mut inner) = state.0.lock() else { return };
                    inner.clipboard.enabled = !inner.clipboard.enabled;
                    let _ = inner.clipboard.save(&inner.clipboard_path);
                    inner.clipboard.clone()
                };
                sync_tray_and_emit(app, &updated);
            }
        }) {
            Ok(_) => st.toggle_ok = true,
            Err(e) => {
                eprintln!("toggle shortcut registration failed ({toggle_sc}): {e}");
                st.toggle_error = Some(e.to_string());
            }
        }
    }

    let open_sc = settings.open_app_shortcut.trim();
    if !open_sc.is_empty() {
        match gs.on_shortcut(open_sc, |app, _sc, event| {
            if event.state == ShortcutState::Pressed {
                toggle_main_window(app);
            }
        }) {
            Ok(_) => st.open_ok = true,
            Err(e) => {
                eprintln!("open-app shortcut registration failed ({open_sc}): {e}");
                st.open_error = Some(e.to_string());
            }
        }
    }

    if let Some(holder) = app.try_state::<ShortcutStatusState>() {
        if let Ok(mut guard) = holder.0.lock() {
            *guard = st.clone();
        }
    }
    st
}

#[cfg(desktop)]
fn sync_tray_and_emit(app: &tauri::AppHandle, settings: &ClipboardSettings) {
    if let Some(tray) = app.try_state::<TrayMenuState>() {
        let _ = tray.toggle_copy.set_checked(settings.enabled);
        let _ = tray
            .mode_single
            .set_checked(settings.trigger_mode == "single");
        let _ = tray
            .mode_double
            .set_checked(settings.trigger_mode == "double");
    }
    if let Some(tray_icon) = app.tray_by_id("hy-tray") {
        let title = if settings.enabled { "●" } else { "" };
        let _ = tray_icon.set_title(Some(title));
        let tip = if settings.enabled {
            format!("Hy-dictionary · Copy Popup ON ({})", settings.trigger_mode)
        } else {
            "Hy-dictionary · Copy Popup OFF".to_owned()
        };
        let _ = tray_icon.set_tooltip(Some(&tip));
    }
    let _ = app.emit("clipboard-settings-changed", settings.clone());
}

#[cfg(not(desktop))]
fn sync_tray_and_emit(app: &tauri::AppHandle, settings: &ClipboardSettings) {
    let _ = app.emit("clipboard-settings-changed", settings.clone());
}

#[tauri::command]
fn get_clipboard_settings(state: tauri::State<AppState>) -> Result<ClipboardSettings, String> {
    let inner = lock(&state)?;
    Ok(inner.clipboard.clone())
}

#[tauri::command]
fn get_shortcut_status(app: tauri::AppHandle) -> serde_json::Value {
    #[cfg(desktop)]
    {
        if let Some(holder) = app.try_state::<ShortcutStatusState>() {
            if let Ok(guard) = holder.0.lock() {
                return serde_json::to_value(&*guard).unwrap_or_default();
            }
        }
    }
    #[cfg(not(desktop))]
    let _ = app;
    serde_json::json!({
        "toggle_ok": false,
        "toggle_error": null,
        "open_ok": false,
        "open_error": null
    })
}

#[tauri::command]
fn set_clipboard_settings(
    mut settings: ClipboardSettings,
    app: tauri::AppHandle,
    state: tauri::State<AppState>,
) -> Result<ClipboardSettings, String> {
    settings.double_window_ms = settings.double_window_ms.clamp(250, 1500);
    if settings.trigger_mode != "single" && settings.trigger_mode != "double" {
        settings.trigger_mode = "double".to_owned();
    }
    if settings.action != "popup" && settings.action != "main" {
        settings.action = "popup".to_owned();
    }
    let (saved, shortcuts_changed) = {
        let mut inner = lock(&state)?;
        let sc_changed = inner.clipboard.toggle_shortcut != settings.toggle_shortcut
            || inner.clipboard.open_app_shortcut != settings.open_app_shortcut;
        settings.save(&inner.clipboard_path)?;
        inner.clipboard = settings;
        (inner.clipboard.clone(), sc_changed)
    };
    #[cfg(desktop)]
    if shortcuts_changed {
        let st = apply_global_shortcuts(&app, &saved);
        let _ = app.emit("shortcut-status-changed", st);
    }
    #[cfg(not(desktop))]
    let _ = shortcuts_changed;
    sync_tray_and_emit(&app, &saved);
    Ok(saved)
}

#[tauri::command]
fn set_popup_pinned(pinned: bool, state: tauri::State<AppState>) -> Result<bool, String> {
    let mut inner = lock(&state)?;
    inner.popup_pinned = pinned;
    Ok(pinned)
}

#[tauri::command]
fn hide_popup(app: tauri::AppHandle) -> Result<(), String> {
    #[cfg(desktop)]
    if let Some(win) = app.get_webview_window("popup") {
        let _ = win.hide();
    }
    #[cfg(not(desktop))]
    let _ = app;
    Ok(())
}

#[tauri::command]
fn open_in_main_tab(query: String, app: tauri::AppHandle) -> Result<(), String> {
    #[cfg(desktop)]
    {
        if let Some(pop) = app.get_webview_window("popup") {
            let _ = pop.hide();
        }
        if let Some(main_win) = app.get_webview_window("main") {
            let _ = main_win.unminimize();
            let _ = main_win.show();
            let _ = main_win.set_focus();
        }
        app.emit("open-query-in-tab", query)
            .map_err(|e| format!("failed to open in main tab: {e}"))?;
    }
    #[cfg(not(desktop))]
    let _ = (query, app);
    Ok(())
}

#[cfg(desktop)]
fn show_popup_near_cursor(app: &tauri::AppHandle, query: String) {
    let Some(pop) = app.get_webview_window("popup") else {
        return;
    };
    let _ = pop.emit("popup-query", query);

    // Position popup near cursor with multi-monitor clamping so it never clips off-screen.
    if let Ok(cursor) = app.cursor_position() {
        let pop_size = pop
            .outer_size()
            .unwrap_or(tauri::PhysicalSize { width: 800, height: 580 });
        let scale = pop.scale_factor().unwrap_or(1.0);
        let offset = (14.0 * scale) as i32;
        let margin = (12.0 * scale) as i32;
        let mut x = cursor.x as i32 + offset;
        let mut y = cursor.y as i32 + offset;

        if let Ok(monitors) = pop.available_monitors() {
            if let Some(mon) = monitors.into_iter().find(|m| {
                let p = m.position();
                let s = m.size();
                cursor.x >= p.x as f64
                    && cursor.x < (p.x + s.width as i32) as f64
                    && cursor.y >= p.y as f64
                    && cursor.y < (p.y + s.height as i32) as f64
            }) {
                let mp = mon.position();
                let ms = mon.size();
                let max_x = mp.x + ms.width as i32 - pop_size.width as i32 - margin;
                let max_y = mp.y + ms.height as i32 - pop_size.height as i32 - margin;
                if x > max_x {
                    x = (cursor.x as i32 - pop_size.width as i32 - offset).max(mp.x + margin);
                }
                if y > max_y {
                    y = (cursor.y as i32 - pop_size.height as i32 - offset).max(mp.y + margin);
                }
                x = x.clamp(mp.x + margin, max_x.max(mp.x + margin));
                y = y.clamp(mp.y + margin, max_y.max(mp.y + margin));
            }
        }
        let _ = pop.set_position(tauri::Position::Physical(tauri::PhysicalPosition { x, y }));
    }
    let _ = pop.show();
    let _ = pop.set_focus();
}

#[cfg(desktop)]
fn spawn_clipboard_watcher(app: tauri::AppHandle, inner: Arc<Mutex<Inner>>) {
    std::thread::spawn(move || {
        let mut last_seq = clipboard_watch::clipboard_change_count();
        let mut detector = clipboard_watch::CopyTriggerDetector::default();
        let mut was_enabled = false;

        loop {
            std::thread::sleep(std::time::Duration::from_millis(120));
            let (settings, self_guard) = {
                let Ok(guard) = inner.lock() else { continue };
                (guard.clipboard.clone(), guard.self_copy_guard.clone())
            };

            let seq = clipboard_watch::clipboard_change_count();
            if !settings.enabled {
                last_seq = seq;
                if was_enabled {
                    detector.reset();
                    was_enabled = false;
                }
                continue;
            }
            if !was_enabled {
                // Seed current sequence when freshly enabled so stale clipboard doesn't pop unexpectedly.
                last_seq = seq;
                detector.reset();
                was_enabled = true;
                continue;
            }
            if seq == last_seq {
                continue;
            }
            last_seq = seq;

            // Privacy guard: ignore copies from Hy-dictionary itself or password managers.
            let frontmost = clipboard_watch::frontmost_app_id();
            if clipboard_watch::is_blocked_frontmost_app(frontmost.as_deref()) {
                detector.reset();
                continue;
            }

            let Some(raw) = clipboard_watch::read_clipboard_native() else {
                continue;
            };
            let trimmed = raw.trim();
            if let Some((at, guard_text)) = &self_guard {
                if at.elapsed() < std::time::Duration::from_secs(3) && guard_text == trimmed {
                    continue;
                }
            }

            if let Some(triggered_query) =
                detector.on_copy_event(trimmed, &settings, std::time::Instant::now())
            {
                if settings.action == "main" {
                    let _ = open_in_main_tab(triggered_query, app.clone());
                } else {
                    show_popup_near_cursor(&app, triggered_query);
                }
            }
        }
    });
}

#[tauri::command]
fn get_history(state: tauri::State<AppState>) -> Result<HistoryStore, String> {
    let inner = lock(&state)?;
    Ok(inner.history.clone())
}

#[tauri::command]
fn record_history(
    query: String,
    mode: String,
    state: tauri::State<AppState>,
) -> Result<HistoryStore, String> {
    let mut inner = lock(&state)?;
    inner.history.record(&query, &mode);
    inner.history.save(&inner.history_path)?;
    Ok(inner.history.clone())
}

#[tauri::command]
fn set_history_limit(
    max_items: usize,
    state: tauri::State<AppState>,
) -> Result<HistoryStore, String> {
    let mut inner = lock(&state)?;
    inner.history.set_max_items(max_items);
    inner.history.save(&inner.history_path)?;
    Ok(inner.history.clone())
}

#[tauri::command]
fn remove_history_item(
    query: String,
    state: tauri::State<AppState>,
) -> Result<HistoryStore, String> {
    let mut inner = lock(&state)?;
    inner.history.remove(&query);
    inner.history.save(&inner.history_path)?;
    Ok(inner.history.clone())
}

#[tauri::command]
fn clear_history(state: tauri::State<AppState>) -> Result<HistoryStore, String> {
    let mut inner = lock(&state)?;
    inner.history.clear();
    inner.history.save(&inner.history_path)?;
    Ok(inner.history.clone())
}

#[cfg(desktop)]
struct DesktopBridgeBackend {
    inner: Arc<Mutex<Inner>>,
    app: Option<tauri::AppHandle>,
}

#[cfg(desktop)]
impl bridge::BridgeBackend for DesktopBridgeBackend {
    fn source_count(&self) -> usize {
        self.inner
            .lock()
            .map(|g| g.catalog.sources().len())
            .unwrap_or(0)
    }

    fn search(&self, query: &str) -> serde_json::Value {
        match self.inner.lock() {
            Ok(inner) => {
                let res = execute_search(&inner, query);
                serde_json::to_value(res).unwrap_or_else(|_| serde_json::json!({ "hits": [], "hidden_hits": 0, "source_errors": ["serialization failed"] }))
            }
            Err(_) => serde_json::json!({ "hits": [], "hidden_hits": 0, "source_errors": ["state poisoned"] }),
        }
    }

    fn translate(&self, query: &str, force_sentence: bool) -> serde_json::Value {
        let is_sent = if force_sentence {
            true
        } else {
            sentence::is_sentence_query(query)
        };
        if !is_sent {
            return serde_json::to_value(SentenceAnalysis {
                is_sentence: false,
                tokens: Vec::new(),
                translation: None,
            })
            .unwrap_or_default();
        }
        let snapshot = {
            let Ok(inner) = self.inner.lock() else {
                return serde_json::json!({ "error": "state poisoned" });
            };
            let tokens = sentence::tokenize_sentence(query, |_| false);
            let cached = inner.tr_cache.get(query.trim()).cloned();
            let pid = if inner.translation.online_ai_profile_id.trim().is_empty() {
                inner.ai.active_profile_id.as_str()
            } else {
                inner.translation.online_ai_profile_id.trim()
            };
            let ai_profile = inner
                .ai
                .profiles
                .iter()
                .find(|p| p.id == pid)
                .or_else(|| inner.ai.profiles.first())
                .cloned();
            (
                tokens,
                inner.translation.clone(),
                inner.app_data_dir.clone(),
                ai_profile,
                cached,
            )
        };
        let (tokens, translation_settings, app_data_dir, ai_profile, cached) = snapshot;
        let translation = if let Some(hit) = cached {
            hit
        } else {
            let res = translate::translate_sentence_with_ai(
                query,
                &translation_settings,
                &app_data_dir,
                ai_profile.as_ref(),
            );
            if res.status == "translated" {
                if let Ok(mut inner) = self.inner.lock() {
                    inner.tr_cache.insert(query.trim().to_owned(), res.clone());
                }
            }
            res
        };
        serde_json::to_value(SentenceAnalysis {
            is_sentence: true,
            tokens,
            translation: Some(translation),
        })
        .unwrap_or_default()
    }

    fn ai_supplement(
        &self,
        tasks: Vec<String>,
        query: String,
        context: Option<String>,
        profile_id: Option<String>,
    ) -> Result<serde_json::Value, String> {
        let (profile, cache_key, cached) = {
            let inner = self
                .inner
                .lock()
                .map_err(|_| "state poisoned".to_owned())?;
            let pid = profile_id
                .as_deref()
                .unwrap_or(&inner.ai.active_profile_id);
            let profile = inner
                .ai
                .profiles
                .iter()
                .find(|p| p.id == pid)
                .or_else(|| inner.ai.profiles.first())
                .cloned()
                .ok_or_else(|| "No AI profile configured".to_owned())?;
            let mut sorted_tasks = tasks.clone();
            sorted_tasks.sort();
            let key = format!(
                "{}|{}|{}|{}|{}",
                profile.id,
                profile.model,
                sorted_tasks.join(","),
                query.trim(),
                context.as_deref().unwrap_or("").trim()
            );
            let cached = inner.ai_cache.get(&key).cloned();
            (profile, key, cached)
        };
        if let Some(mut hit) = cached {
            hit.cached = true;
            return serde_json::to_value(hit).map_err(|e| e.to_string());
        }
        let res = ai::run_supplement(&tasks, &query, context.as_deref(), &profile);
        if res.status == "ok" {
            if let Ok(mut inner) = self.inner.lock() {
                inner.ai_cache.insert(cache_key, res.clone());
            }
        }
        serde_json::to_value(res).map_err(|e| e.to_string())
    }

    fn open_in_desktop(&self, query: &str) -> Result<(), String> {
        if let Some(app) = &self.app {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = win.set_focus();
            }
            app.emit("bridge-open-query", query.to_owned())
                .map_err(|e| format!("failed to emit open event: {e}"))?;
        }
        Ok(())
    }
}

#[tauri::command]
fn get_bridge_settings(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    #[cfg(desktop)]
    {
        let state = app.state::<BridgeState>();
        let mgr = state
            .0
            .lock()
            .map_err(|_| "bridge state poisoned".to_owned())?;
        serde_json::to_value(mgr.status()).map_err(|e| e.to_string())
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        Ok(serde_json::json!({
            "enabled": false,
            "port": 18423,
            "token": "",
            "running": false,
            "bind_url": "",
            "error": "Desktop only"
        }))
    }
}

#[tauri::command]
fn set_bridge_settings(
    enabled: bool,
    port: u16,
    app: tauri::AppHandle,
) -> Result<serde_json::Value, String> {
    #[cfg(desktop)]
    {
        let state = app.state::<BridgeState>();
        let mut mgr = state
            .0
            .lock()
            .map_err(|_| "bridge state poisoned".to_owned())?;
        let status = mgr.update(enabled, port)?;
        serde_json::to_value(status).map_err(|e| e.to_string())
    }
    #[cfg(not(desktop))]
    {
        let _ = (enabled, port, app);
        Err("Browser extension bridge is desktop-only.".to_owned())
    }
}

#[tauri::command]
fn regenerate_bridge_token(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    #[cfg(desktop)]
    {
        let state = app.state::<BridgeState>();
        let mut mgr = state
            .0
            .lock()
            .map_err(|_| "bridge state poisoned".to_owned())?;
        let status = mgr.regenerate_token()?;
        serde_json::to_value(status).map_err(|e| e.to_string())
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        Err("Browser extension bridge is desktop-only.".to_owned())
    }
}

#[tauri::command]
fn search(query: String, state: tauri::State<AppState>) -> Result<SearchResponse, String> {
    let inner = lock(&state)?;
    Ok(execute_search(&inner, &query))
}

fn load_translation_settings(path: &std::path::Path) -> TranslationSettings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn build_state(app_data_dir: PathBuf) -> AppState {
    let catalog_path = app_data_dir.join("catalog.json");
    let settings_path = app_data_dir.join("translation.json");
    let ai_settings_path = app_data_dir.join("ai.json");
    let history_path = app_data_dir.join("history.json");
    let clipboard_path = app_data_dir.join("clipboard.json");
    let index_dir = app_data_dir.join("indexes");
    let (catalog, load_error) = match Catalog::load(&catalog_path) {
        Ok(c) => (c, None),
        Err(e) => (Catalog::default(), Some(e)),
    };
    let mut open = HashMap::new();
    let mut resources = HashMap::new();
    for s in catalog.sources() {
        open.insert(s.id, open_source(&index_dir, &s.mdx));
        resources.insert(
            s.id,
            ResourceStore::open_for_source(&s.mdx, s.mdd.as_deref()),
        );
    }
    let translation = load_translation_settings(&settings_path);
    let ai = ai::load_config(&ai_settings_path);
    let history = HistoryStore::load(&history_path);
    let clipboard = ClipboardSettings::load(&clipboard_path);
    let mut inner = Inner {
        catalog,
        catalog_path,
        settings_path,
        ai_settings_path,
        history_path,
        clipboard_path,
        app_data_dir,
        index_dir,
        open,
        resources,
        translation,
        tr_cache: HashMap::new(),
        ai,
        ai_cache: HashMap::new(),
        history,
        clipboard,
        popup_pinned: false,
        self_copy_guard: None,
    };
    if let Some(e) = load_error {
        // Do not overwrite an unreadable catalog; keep it untouched on disk.
        eprintln!("{e}");
    }
    // Development aid: import one MDX at startup if the path is given.
    if let Some(p) = std::env::var_os("HY_DEV_IMPORT_MDX") {
        if let Err(e) = import_path(&mut inner, PathBuf::from(p)) {
            if e != "dictionary already imported" {
                eprintln!("dev import failed: {e}");
            }
        }
    }
    AppState(Arc::new(Mutex::new(inner)))
}

fn serve_resource(state: &AppState, path: &str) -> Response<Vec<u8>> {
    let reply = |status: StatusCode, mime: &str, body: Vec<u8>| {
        Response::builder()
            .status(status)
            .header("Content-Type", mime)
            .header("Access-Control-Allow-Origin", "*")
            .body(body)
            .unwrap_or_else(|_| Response::new(Vec::new()))
    };
    let trimmed = path.trim_start_matches('/');
    let Some((id_str, key)) = trimmed.split_once('/') else {
        return reply(StatusCode::BAD_REQUEST, "text/plain", b"bad resource path".to_vec());
    };
    let Ok(source_id) = id_str.parse::<u32>() else {
        return reply(StatusCode::BAD_REQUEST, "text/plain", b"bad source id".to_vec());
    };
    let Ok(guard) = state.0.lock() else {
        return reply(StatusCode::INTERNAL_SERVER_ERROR, "text/plain", b"state poisoned".to_vec());
    };
    let Some(store) = guard.resources.get(&source_id) else {
        return reply(StatusCode::NOT_FOUND, "text/plain", b"no resource store".to_vec());
    };
    match store.get(key) {
        Some(payload) => reply(StatusCode::OK, payload.mime, payload.bytes),
        None => reply(StatusCode::NOT_FOUND, "text/plain", b"resource blocked or missing".to_vec()),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init());

    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_global_shortcut::Builder::new().build());

    let app = builder
        .register_uri_scheme_protocol("hyres", |ctx, req| {
            let state = ctx.app_handle().state::<AppState>();
            serve_resource(&state, req.uri().path())
        })
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let app_state = build_state(dir.clone());
            let inner_arc = Arc::clone(&app_state.0);
            let initial_clip = inner_arc
                .lock()
                .map(|g| g.clipboard.clone())
                .unwrap_or_default();

            #[cfg(desktop)]
            {
                // 1. Local browser extension bridge
                let backend = Arc::new(DesktopBridgeBackend {
                    inner: Arc::clone(&inner_arc),
                    app: Some(app.handle().clone()),
                });
                let bridge_mgr = bridge::BridgeManager::init(dir.join("bridge.json"), backend);
                app.manage(BridgeState(Mutex::new(bridge_mgr)));

                // 2. Pre-create hidden floating popup window (stays on all workspaces / fullscreen apps)
                if let Ok(pop) = tauri::WebviewWindowBuilder::new(
                    app,
                    "popup",
                    tauri::WebviewUrl::App("popup.html".into()),
                )
                .title("Hy-dictionary Quick Lookup")
                .inner_size(400.0, 290.0)
                .min_inner_size(300.0, 180.0)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .visible(false)
                .visible_on_all_workspaces(true)
                .shadow(true)
                .resizable(true)
                .build()
                {
                    let pop_handle = pop.clone();
                    let state_for_pop = Arc::clone(&inner_arc);
                    pop.on_window_event(move |event| match event {
                        tauri::WindowEvent::CloseRequested { api, .. } => {
                            api.prevent_close();
                            let _ = pop_handle.hide();
                        }
                        tauri::WindowEvent::Focused(false) => {
                            let pinned = state_for_pop
                                .lock()
                                .map(|g| g.popup_pinned)
                                .unwrap_or(false);
                            if !pinned {
                                let _ = pop_handle.hide();
                            }
                        }
                        _ => {}
                    });
                }

                // 3. Keep main window resident in tray when red close button is clicked
                if let Some(main_win) = app.get_webview_window("main") {
                    let main_handle = main_win.clone();
                    main_win.on_window_event(move |event| {
                        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                            api.prevent_close();
                            let _ = main_handle.hide();
                        }
                    });
                }

                // 4. Menu bar / System tray icon with instant toggles
                use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
                use tauri::tray::TrayIconBuilder;
                let toggle_copy = CheckMenuItem::with_id(
                    app,
                    "toggle_copy",
                    "Copy Popup (⌥⇧C)",
                    true,
                    initial_clip.enabled,
                    None::<&str>,
                )?;
                let mode_single = CheckMenuItem::with_id(
                    app,
                    "mode_single",
                    "Trigger: Single Copy",
                    true,
                    initial_clip.trigger_mode == "single",
                    None::<&str>,
                )?;
                let mode_double = CheckMenuItem::with_id(
                    app,
                    "mode_double",
                    "Trigger: Double Copy (2× ⌘C)",
                    true,
                    initial_clip.trigger_mode == "double",
                    None::<&str>,
                )?;
                let sep = PredefinedMenuItem::separator(app)?;
                let show_main = MenuItem::with_id(
                    app,
                    "show_main",
                    "Show Hy-dictionary (⌥⇧D)",
                    true,
                    None::<&str>,
                )?;
                let quit_item =
                    MenuItem::with_id(app, "quit", "Quit Hy-dictionary", true, None::<&str>)?;

                let tray_menu = Menu::with_items(
                    app,
                    &[
                        &toggle_copy,
                        &mode_single,
                        &mode_double,
                        &sep,
                        &show_main,
                        &quit_item,
                    ],
                )?;

                app.manage(TrayMenuState {
                    toggle_copy,
                    mode_single,
                    mode_double,
                });

                let mut tray_builder = TrayIconBuilder::with_id("hy-tray")
                    .menu(&tray_menu)
                    .tooltip("Hy-dictionary")
                    .on_menu_event(|app, event| match event.id.as_ref() {
                        "toggle_copy" => {
                            let state = app.state::<AppState>();
                            let updated = {
                                let Ok(mut inner) = state.0.lock() else { return };
                                inner.clipboard.enabled = !inner.clipboard.enabled;
                                let _ = inner.clipboard.save(&inner.clipboard_path);
                                inner.clipboard.clone()
                            };
                            sync_tray_and_emit(app, &updated);
                        }
                        "mode_single" => {
                            let state = app.state::<AppState>();
                            let updated = {
                                let Ok(mut inner) = state.0.lock() else { return };
                                inner.clipboard.trigger_mode = "single".to_owned();
                                let _ = inner.clipboard.save(&inner.clipboard_path);
                                inner.clipboard.clone()
                            };
                            sync_tray_and_emit(app, &updated);
                        }
                        "mode_double" => {
                            let state = app.state::<AppState>();
                            let updated = {
                                let Ok(mut inner) = state.0.lock() else { return };
                                inner.clipboard.trigger_mode = "double".to_owned();
                                let _ = inner.clipboard.save(&inner.clipboard_path);
                                inner.clipboard.clone()
                            };
                            sync_tray_and_emit(app, &updated);
                        }
                        "show_main" => {
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.unminimize();
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                        "quit" => {
                            app.exit(0);
                        }
                        _ => {}
                    });

                if let Ok(icon) = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png")) {
                    tray_builder = tray_builder.icon(icon);
                }
                if initial_clip.enabled {
                    tray_builder = tray_builder.title("●");
                }
                let _ = tray_builder.build(app);

                // 5. Register both global shortcuts (Toggle Copy Popup + Show/Hide App)
                app.manage(ShortcutStatusState(Mutex::new(ShortcutStatus::default())));
                let _ = apply_global_shortcuts(app.handle(), &initial_clip);

                // 6. Start background native clipboard watcher thread
                spawn_clipboard_watcher(app.handle().clone(), Arc::clone(&inner_arc));
            }

            app.manage(app_state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_sources,
            import_dictionary,
            rename_source,
            remove_source,
            update_source_controls,
            reorder_sources,
            get_module_visibility,
            set_module_visibility,
            get_translation_settings,
            set_translation_settings,
            get_offline_model_status,
            install_offline_model,
            remove_offline_model,
            has_deepl_key,
            save_deepl_key,
            clear_deepl_key,
            get_ai_config,
            save_ai_profile,
            reorder_ai_profiles,
            delete_ai_profile,
            set_active_ai_profile,
            save_ai_profile_key,
            clear_ai_profile_key,
            fetch_ai_models,
            run_ai_supplement,
            get_platform_info,
            read_clipboard,
            write_clipboard,
            mark_self_copy,
            get_clipboard_settings,
            set_clipboard_settings,
            get_shortcut_status,
            set_popup_pinned,
            hide_popup,
            open_in_main_tab,
            get_history,
            record_history,
            set_history_limit,
            remove_history_item,
            clear_history,
            analyze_sentence,
            get_bridge_settings,
            set_bridge_settings,
            regenerate_bridge_token,
            search
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app_handle, event| {
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen {
            has_visible_windows: false,
            ..
        } = event
        {
            if let Some(w) = app_handle.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (app_handle, event);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_controls_and_broken_source_isolation() {
        // Use two synthetic sources via catalog::Source + Dictionary::open?
        // Actually we can't construct MdxBuilder without mdictlib in app-tauri,
        // so test with a dummy broken source and missing source in Inner!
        let mut catalog = Catalog::default();
        let make_src = |name: &str| catalog::Source {
            id: 0,
            name: name.to_owned(),
            alias: None,
            mdx: PathBuf::from(format!("{name}.mdx")),
            mdd: None,
            entry_count: 1,
            resource_count: None,
            controls: SourceControls::default(),
        };
        let id1 = catalog.add(make_src("broken")).unwrap();
        let id2 = catalog.add(make_src("skipped")).unwrap();
        catalog.update_controls(
            id2,
            SourceControls {
                retrieve_enabled: false,
                display_enabled: true,
                priority: 1,
                top_n: None,
            },
        );
        let mut open = HashMap::new();
        open.insert(id1, Err("corrupt".to_owned()));
        open.insert(id2, Err("should not be queried".to_owned()));
        let inner = Inner {
            catalog,
            catalog_path: PathBuf::from("unused.json"),
            settings_path: PathBuf::from("unused_settings.json"),
            ai_settings_path: PathBuf::from("unused_ai.json"),
            history_path: PathBuf::from("unused_history.json"),
            clipboard_path: PathBuf::from("unused_clipboard.json"),
            app_data_dir: PathBuf::from("unused_dir"),
            index_dir: PathBuf::from("unused"),
            open,
            resources: HashMap::new(),
            translation: TranslationSettings::default(),
            tr_cache: HashMap::new(),
            ai: AiConfig::default(),
            ai_cache: HashMap::new(),
            history: HistoryStore::default(),
            clipboard: ClipboardSettings::default(),
            popup_pinned: false,
            self_copy_guard: None,
        };
        let res = execute_search(&inner, "run");
        assert!(res.hits.is_empty());
        assert_eq!(res.source_errors, vec!["broken: corrupt".to_owned()]);
    }

    #[cfg(desktop)]
    #[test]
    fn desktop_bridge_backend_executes_real_search_and_translate() {
        use std::io::{Read, Write};
        use std::net::TcpStream;

        let dir = std::env::temp_dir().join(format!("hy-desktop-bridge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let state = build_state(dir.clone());
        let backend = Arc::new(DesktopBridgeBackend {
            inner: Arc::clone(&state.0),
            app: None,
        });
        let token = bridge::generate_token().expect("token");
        let mut srv =
            bridge::BridgeServer::start(0, token.clone(), backend).expect("start bridge");
        let port = srv.port();

        let post = |path: &str, body: &str| -> (u16, serde_json::Value) {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let req = format!(
                "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: chrome-extension://integrationtest\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            s.write_all(req.as_bytes()).unwrap();
            let mut raw = Vec::new();
            s.read_to_end(&mut raw).unwrap();
            let text = String::from_utf8(raw).unwrap();
            let (head, b) = text.split_once("\r\n\r\n").unwrap();
            let code: u16 = head
                .lines()
                .next()
                .unwrap()
                .split_whitespace()
                .nth(1)
                .unwrap()
                .parse()
                .unwrap();
            (code, serde_json::from_str(b).unwrap())
        };

        let (code, search_res) = post("/v1/search", r#"{"query":"run"}"#);
        assert_eq!(code, 200);
        assert!(search_res["hits"].is_array());
        assert_eq!(search_res["hidden_hits"], 0);

        // Online translation is disabled by default (D-003); offline-first must not fail with 500.
        let (code, tr_res) = post(
            "/v1/translate",
            r#"{"query":"She decided to back out of the deal.","force_sentence":true}"#,
        );
        assert_eq!(code, 200);
        assert_eq!(tr_res["is_sentence"], true);
        assert!(tr_res["translation"]["provenance"] == "translation");

        // Manual AI with default unconfigured profile must safely return not_configured without hitting network.
        let (code, ai_res) = post(
            "/v1/ai",
            r#"{"tasks":["term"],"query":"run","context":null,"profile_id":null}"#,
        );
        assert_eq!(code, 200);
        assert_eq!(ai_res["status"], "not_configured");
        assert_eq!(ai_res["provenance"], "ai-supplement");

        srv.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
