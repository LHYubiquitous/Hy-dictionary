use hy_core::catalog::{self, Catalog, ImportError, ModuleVisibility, SourceControls};
use hy_core::resources::ResourceStore;
use hy_core::sanitize::sanitize_entry_html;
use hy_core::sentence::{self, SentenceToken};
use hy_core::structured::{self, StructuredEntry};
use hy_core::{Dictionary, Hit, LookupError, MatchKind, RedirectStatus};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::http::{Response, StatusCode};
use tauri::{Emitter, Manager};

mod ai;
mod clipboard;
mod history;
mod http;
mod mobile_bridge;
mod mobile_import;
mod platform;
mod secrets;
mod translate;
use ai::{AiConfig, AiConfigView, AiProfile, AiSupplementResponse};
use history::HistoryStore;
use translate::{
    OfflineModelStatus, OnlineTranslationProfile, TranslationResult, TranslationSettings,
    TranslationSettingsView,
};

struct Inner {
    catalog: Catalog,
    catalog_path: PathBuf,
    settings_path: PathBuf,
    ai_settings_path: PathBuf,
    history_path: PathBuf,
    app_data_dir: PathBuf,
    index_dir: PathBuf,
    open: HashMap<u32, Result<Dictionary, String>>,
    resources: HashMap<u32, ResourceStore>,
    translation: TranslationSettings,
    tr_cache: HashMap<String, TranslationResult>,
    ai: AiConfig,
    ai_cache: HashMap<String, AiSupplementResponse>,
    history: HistoryStore,
}

struct AppState(Mutex<Inner>);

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
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<SourceDto>, String> {
    import_dictionary_files(path, None, app, state).await
}

#[tauri::command]
async fn import_dictionary_files(
    mdx_path: String,
    extra_paths: Option<Vec<String>>,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<SourceDto>, String> {
    let use_managed_copy = platform::is_mobile()
        || mdx_path.starts_with("content://")
        || mdx_path.starts_with("file://");

    let (index_dir, app_data_dir, existing_snapshot) = {
        let inner = lock(&state)?;
        let snapshot = Catalog::load(&inner.catalog_path).unwrap_or_default();
        (inner.index_dir.clone(), inner.app_data_dir.clone(), snapshot)
    };
    let extras = extra_paths.unwrap_or_default();
    let app_clone = app.clone();

    let (source, opened, store) = tauri::async_runtime::spawn_blocking(move || {
        let source = if use_managed_copy {
            mobile_import::stage_and_install_managed(
                &app_data_dir,
                &existing_snapshot,
                &mdx_path,
                &extras,
                |p| mobile_import::open_picked_file(&app_clone, p),
            )?
        } else {
            let mdx_input = PathBuf::from(&mdx_path);
            catalog::inspect(&mdx_input).map_err(|e| describe(&e))?
        };
        let opened = open_source(&index_dir, &source.mdx);
        let store = ResourceStore::open_for_source(&source.mdx, source.mdd.as_deref());
        Ok::<_, String>((source, opened, store))
    })
    .await
    .map_err(|e| format!("import task failed: {e}"))??;

    let mut inner = lock(&state)?;
    let id = match inner.catalog.add(source.clone()) {
        Ok(id) => id,
        Err(e) => {
            if use_managed_copy {
                mobile_import::cleanup_managed_source_files(&inner.app_data_dir, &source.mdx);
            }
            return Err(describe(&e));
        }
    };
    inner.open.insert(id, opened);
    inner.resources.insert(id, store);
    inner.catalog.save(&inner.catalog_path)?;
    Ok(sources_dto(&inner))
}

#[tauri::command]
async fn attach_source_companion(
    id: u32,
    paths: Vec<String>,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<SourceDto>, String> {
    let mdx_path = {
        let inner = lock(&state)?;
        inner
            .catalog
            .get(id)
            .map(|s| s.mdx.clone())
            .ok_or_else(|| format!("unknown source id {id}"))?
    };
    let app_clone = app.clone();
    let (updated, store) = tauri::async_runtime::spawn_blocking(move || {
        let updated = mobile_import::attach_companions_to_dir(&mdx_path, &paths, |p| {
            mobile_import::open_picked_file(&app_clone, p)
        })?;
        let store = ResourceStore::open_for_source(&updated.mdx, updated.mdd.as_deref());
        Ok::<_, String>((updated, store))
    })
    .await
    .map_err(|e| format!("companion attach failed: {e}"))??;

    let mut inner = lock(&state)?;
    inner
        .catalog
        .update_media_metadata(id, updated.mdd, updated.resource_count);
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
    let removed = inner.catalog.remove(id);
    inner.open.remove(&id);
    inner.resources.remove(&id);
    inner.catalog.save(&inner.catalog_path)?;
    if let Some(src) = removed {
        mobile_import::cleanup_managed_source_files(&inner.app_data_dir, &src.mdx);
    }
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

fn persist_translation_settings(inner: &mut Inner) -> Result<(), String> {
    inner.translation.normalize();
    let text = serde_json::to_string_pretty(&inner.translation).map_err(|e| e.to_string())?;
    platform::atomic_write(&inner.settings_path, text.as_bytes())
}

#[tauri::command]
fn get_translation_settings(
    state: tauri::State<AppState>,
) -> Result<TranslationSettingsView, String> {
    let inner = lock(&state)?;
    Ok(inner.translation.to_view())
}

#[tauri::command]
fn set_translation_settings(
    mut settings: TranslationSettings,
    state: tauri::State<AppState>,
) -> Result<TranslationSettingsView, String> {
    let mut inner = lock(&state)?;
    if settings.online_profiles.is_empty() && !inner.translation.online_profiles.is_empty() {
        settings.online_profiles = inner.translation.online_profiles.clone();
        if settings.active_online_profile_id.trim().is_empty() {
            settings.active_online_profile_id = inner.translation.active_online_profile_id.clone();
        }
    }
    inner.translation = settings;
    persist_translation_settings(&mut inner)?;
    inner.tr_cache.clear();
    Ok(inner.translation.to_view())
}

#[tauri::command]
fn save_tr_profile(
    profile: OnlineTranslationProfile,
    state: tauri::State<AppState>,
) -> Result<TranslationSettingsView, String> {
    let mut inner = lock(&state)?;
    if let Some(existing) = inner
        .translation
        .online_profiles
        .iter_mut()
        .find(|p| p.id == profile.id)
    {
        *existing = profile;
    } else {
        inner.translation.online_profiles.insert(0, profile);
    }
    persist_translation_settings(&mut inner)?;
    inner.tr_cache.clear();
    Ok(inner.translation.to_view())
}

#[tauri::command]
fn reorder_tr_profiles(
    ids: Vec<String>,
    state: tauri::State<AppState>,
) -> Result<TranslationSettingsView, String> {
    let mut inner = lock(&state)?;
    let mut ordered = Vec::with_capacity(inner.translation.online_profiles.len());
    for id in &ids {
        if let Some(pos) = inner
            .translation
            .online_profiles
            .iter()
            .position(|p| &p.id == id)
        {
            ordered.push(inner.translation.online_profiles.remove(pos));
        }
    }
    ordered.extend(inner.translation.online_profiles.drain(..));
    inner.translation.online_profiles = ordered;
    persist_translation_settings(&mut inner)?;
    Ok(inner.translation.to_view())
}

#[tauri::command]
fn delete_tr_profile(
    id: String,
    state: tauri::State<AppState>,
) -> Result<TranslationSettingsView, String> {
    let mut inner = lock(&state)?;
    if inner.translation.online_profiles.len() <= 1 {
        return Err("At least one online translation provider must remain.".to_owned());
    }
    inner.translation.online_profiles.retain(|p| p.id != id);
    let _ = translate::clear_profile_key(&id);
    if inner.translation.active_online_profile_id == id {
        inner.translation.active_online_profile_id =
            inner.translation.online_profiles[0].id.clone();
    }
    persist_translation_settings(&mut inner)?;
    inner.tr_cache.clear();
    Ok(inner.translation.to_view())
}

#[tauri::command]
fn set_active_tr_profile(
    id: String,
    state: tauri::State<AppState>,
) -> Result<TranslationSettingsView, String> {
    let mut inner = lock(&state)?;
    if !inner
        .translation
        .online_profiles
        .iter()
        .any(|p| p.id == id)
    {
        return Err(format!("Unknown translation provider: {id}"));
    }
    inner.translation.active_online_profile_id = id;
    persist_translation_settings(&mut inner)?;
    Ok(inner.translation.to_view())
}

#[tauri::command]
fn save_tr_profile_key(
    profile_id: String,
    api_key: String,
    state: tauri::State<AppState>,
) -> Result<TranslationSettingsView, String> {
    translate::save_profile_key(&profile_id, &api_key)?;
    let mut inner = lock(&state)?;
    inner.tr_cache.clear();
    Ok(inner.translation.to_view())
}

#[tauri::command]
fn clear_tr_profile_key(
    profile_id: String,
    state: tauri::State<AppState>,
) -> Result<TranslationSettingsView, String> {
    translate::clear_profile_key(&profile_id)?;
    let mut inner = lock(&state)?;
    inner.tr_cache.clear();
    Ok(inner.translation.to_view())
}

#[tauri::command]
async fn analyze_sentence(
    query: String,
    force_sentence: Option<bool>,
    provider_id: Option<String>,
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
    let clean_pid = provider_id
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let (tokens, translation_settings, app_data_dir, ai_profiles, active_ai_id, cache_key, cached) = {
        let inner = lock(&state)?;
        let tokens = sentence::tokenize_sentence(&query, |_| false);
        let eff_pid = clean_pid
            .as_deref()
            .unwrap_or(&inner.translation.active_online_profile_id);
        let cache_key = format!(
            "{}|{}|{}",
            inner.translation.offline_engine,
            eff_pid,
            query.trim()
        );
        let cached = inner.tr_cache.get(&cache_key).cloned();
        (
            tokens,
            inner.translation.clone(),
            inner.app_data_dir.clone(),
            inner.ai.profiles.clone(),
            inner.ai.active_profile_id.clone(),
            cache_key,
            cached,
        )
    };
    let translation = if let Some(hit) = cached {
        hit
    } else {
        let q_clone = query.clone();
        let pid_clone = clean_pid.clone();
        let res = tauri::async_runtime::spawn_blocking(move || {
            translate::translate_sentence_with_profiles(
                &q_clone,
                &translation_settings,
                &app_data_dir,
                &ai_profiles,
                &active_ai_id,
                pid_clone.as_deref(),
            )
        })
        .await
        .map_err(|e| format!("translation task failed: {e}"))?;
        if res.status == "translated" {
            if let Ok(mut inner) = lock(&state) {
                inner.tr_cache.insert(cache_key, res.clone());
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
    is_mobile: bool,
    supports_argos_local: bool,
    supports_clipboard_watch: bool,
    secret_storage: &'static str,
}

#[tauri::command]
fn get_platform_info() -> PlatformInfo {
    let is_mobile = platform::is_mobile();
    PlatformInfo {
        os: platform::os_name(),
        is_mobile,
        supports_argos_local: !is_mobile,
        supports_clipboard_watch: !is_mobile,
        secret_storage: secrets::storage_label(),
    }
}

/// Reads plain text from the system clipboard. Only called when user explicitly enables
/// Clipboard Watch on desktop (PRD §9.2) or taps the Paste button on mobile.
#[tauri::command]
fn read_clipboard(app: tauri::AppHandle) -> Result<String, String> {
    clipboard::read_text_for_app(&app)
}

/// Writes plain text to the system clipboard (reliable fallback for Copy buttons
/// across WKWebView, WebView2, WebKitGTK, iOS, and Android).
#[tauri::command]
fn write_clipboard(text: String, app: tauri::AppHandle) -> Result<(), String> {
    clipboard::write_text_for_app(&app, &text)
}

/// Returns and clears any pending quick-lookup text delivered via Android `ACTION_PROCESS_TEXT`
/// or `hydict://lookup?q=...` URL scheme.
#[tauri::command]
fn take_pending_lookup() -> Option<String> {
    mobile_bridge::take_pending_lookup()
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

#[tauri::command]
fn search(query: String, state: tauri::State<AppState>) -> Result<SearchResponse, String> {
    let inner = lock(&state)?;
    Ok(execute_search(&inner, &query))
}

fn load_translation_settings(path: &std::path::Path) -> TranslationSettings {
    let mut settings: TranslationSettings = std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    settings.normalize();
    settings
}

fn build_state(app_data_dir: PathBuf) -> AppState {
    let catalog_path = app_data_dir.join("catalog.json");
    let settings_path = app_data_dir.join("translation.json");
    let ai_settings_path = app_data_dir.join("ai.json");
    let history_path = app_data_dir.join("history.json");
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
    let mut inner = Inner {
        catalog,
        catalog_path,
        settings_path,
        ai_settings_path,
        history_path,
        app_data_dir,
        index_dir,
        open,
        resources,
        translation,
        tr_cache: HashMap::new(),
        ai,
        ai_cache: HashMap::new(),
        history,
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
    AppState(Mutex::new(inner))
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
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(mobile_bridge::init())
        .register_uri_scheme_protocol("hyres", |ctx, req| {
            let state = ctx.app_handle().state::<AppState>();
            serve_resource(&state, req.uri().path())
        })
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            app.manage(build_state(dir));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_sources,
            import_dictionary,
            import_dictionary_files,
            attach_source_companion,
            rename_source,
            remove_source,
            update_source_controls,
            reorder_sources,
            get_module_visibility,
            set_module_visibility,
            get_translation_settings,
            set_translation_settings,
            save_tr_profile,
            reorder_tr_profiles,
            delete_tr_profile,
            set_active_tr_profile,
            save_tr_profile_key,
            clear_tr_profile_key,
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
            take_pending_lookup,
            get_history,
            record_history,
            set_history_limit,
            remove_history_item,
            clear_history,
            analyze_sentence,
            search
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|_app_handle, _event| {
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
        if let tauri::RunEvent::Opened { urls } = _event {
            for url in urls {
                if let Some(q) = mobile_bridge::parse_lookup_deep_link(url.as_str()) {
                    mobile_bridge::set_pending_lookup(q.clone());
                    let _ = _app_handle.emit("hy-quick-lookup", q);
                    break;
                }
            }
        }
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
            app_data_dir: PathBuf::from("unused_dir"),
            index_dir: PathBuf::from("unused"),
            open,
            resources: HashMap::new(),
            translation: TranslationSettings::default(),
            tr_cache: HashMap::new(),
            ai: AiConfig::default(),
            ai_cache: HashMap::new(),
            history: HistoryStore::default(),
        };
        let res = execute_search(&inner, "run");
        assert!(res.hits.is_empty());
        assert_eq!(res.source_errors, vec!["broken: corrupt".to_owned()]);
    }
}
