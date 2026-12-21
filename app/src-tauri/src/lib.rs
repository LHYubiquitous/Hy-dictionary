use hy_core::catalog::{self, Catalog, ImportError, ModuleVisibility, SourceControls};
use hy_core::resources::ResourceStore;
use hy_core::sanitize::sanitize_entry_html;
use hy_core::sentence::{self, SentenceToken};
use hy_core::structured::{self, StructuredEntry};
use hy_core::{Dictionary, Hit, LookupError, MatchKind, RedirectStatus};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::http::{Response, StatusCode};
use tauri::{Emitter, Manager};

mod ai;
mod argos_zip;
#[cfg(desktop)]
mod bridge;
mod clipboard;
mod clipboard_watch;
mod dict_packs;
mod doc_translate;
mod history;
mod http;
mod mobile_bridge;
mod mobile_import;
mod platform;
mod secrets;
mod translate;
mod vision;
mod voice_models;
use ai::{AiConfig, AiConfigView, AiProfile, AiSupplementResponse};
use clipboard_watch::ClipboardSettings;
use dict_packs::PackStatusDto;
use doc_translate::{
    BlockTranslateResponse, DocBlock, DocBlockTranslation, LoadedDocument, LoadedPdfMeta,
    PdfTextItem,
};
use history::HistoryStore;
use translate::{
    ImportedOfflineModel, OfflineModelStatus, OnlineTranslationProfile, TranslationResult,
    TranslationSettings, TranslationSettingsView,
};
use vision::PhotoTranslateResponse;
use voice_models::{ImportedVoiceModelResult, VoiceSystemStatus};

struct Inner {
    catalog: Catalog,
    catalog_path: PathBuf,
    settings_path: PathBuf,
    ai_settings_path: PathBuf,
    history_path: PathBuf,
    clipboard_path: PathBuf,
    app_data_dir: PathBuf,
    resource_dir: Option<PathBuf>,
    index_dir: PathBuf,
    open: HashMap<u32, Result<Dictionary, String>>,
    resources: HashMap<u32, ResourceStore>,
    translation: TranslationSettings,
    tr_cache: HashMap<String, TranslationResult>,
    ai: AiConfig,
    ai_cache: HashMap<String, AiSupplementResponse>,
    photo_cache: HashMap<String, PhotoTranslateResponse>,
    active_pdf: Option<(String, Vec<u8>)>,
    history: HistoryStore,
    clipboard: ClipboardSettings,
    popup_pinned: bool,
    popup_shown_at: Option<std::time::Instant>,
    pending_popup_query: Option<String>,
    self_copy_guard: Option<(std::time::Instant, String)>,
}

struct AppState(Arc<Mutex<Inner>>);

struct PackCancelState(Mutex<HashMap<String, Arc<std::sync::atomic::AtomicBool>>>);

struct PackCancelGuard<'a> {
    map: &'a Mutex<HashMap<String, Arc<std::sync::atomic::AtomicBool>>>,
    pack_id: String,
    token: Arc<std::sync::atomic::AtomicBool>,
}

impl Drop for PackCancelGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.map.lock() {
            if guard
                .get(&self.pack_id)
                .is_some_and(|existing| Arc::ptr_eq(existing, &self.token))
            {
                guard.remove(&self.pack_id);
            }
        }
    }
}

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
    format: &'static str,
    pack_id: Option<String>,
    license: Option<String>,
    attribution_url: Option<String>,
    is_builtin: bool,
}

#[derive(Serialize)]
struct PackActionResult {
    sources: Vec<SourceDto>,
    packs: Vec<PackStatusDto>,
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
            format: s.format.label(),
            pack_id: s.pack_id.clone(),
            license: s.license.clone(),
            attribution_url: s.attribution_url.clone(),
            is_builtin: s.is_builtin,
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
    cancels: tauri::State<'_, PackCancelState>,
) -> Result<Vec<SourceDto>, String> {
    import_dictionary_files(Some(path), None, None, app, state, cancels).await
}

#[tauri::command]
async fn import_dictionary_files(
    mdx_path: Option<String>,
    extra_paths: Option<Vec<String>>,
    paths: Option<Vec<String>>,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    cancels: tauri::State<'_, PackCancelState>,
) -> Result<Vec<SourceDto>, String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    let cancel_key = "dictionary-import".to_owned();
    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        let mut map = cancels.0.lock().map_err(|_| "dictionary cancel state poisoned".to_owned())?;
        if map.contains_key(&cancel_key) {
            return Err("Dictionary import already in progress.".to_owned());
        }
        map.insert(cancel_key.clone(), Arc::clone(&cancel_flag));
    }
    let _cancel_guard = PackCancelGuard {
        map: &cancels.0,
        pack_id: cancel_key,
        token: Arc::clone(&cancel_flag),
    };
    let (index_dir, app_data_dir, existing_snapshot) = {
        let inner = lock(&state)?;
        let snapshot = Catalog::load(&inner.catalog_path).unwrap_or_default();
        (inner.index_dir.clone(), inner.app_data_dir.clone(), snapshot)
    };
    let app_clone = app.clone();
    let cancel_for_task = Arc::clone(&cancel_flag);
    let app_data_after = app_data_dir.clone();

    let (source, opened, store, use_managed_copy) = tauri::async_runtime::spawn_blocking(move || {
        if cancel_for_task.load(Ordering::Relaxed) {
            return Err(http::DOWNLOAD_CANCELLED_ERR.to_owned());
        }
        let (resolved_mdx, resolved_extras) = if let Some(all_paths) = paths.filter(|v| !v.is_empty()) {
            mobile_import::partition_picked_files_with(&all_paths, &mut |u| {
                mobile_bridge::resolve_display_name(u)
            })?
        } else {
            let mdx = mdx_path
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "No dictionary file selected.".to_owned())?;
            (mdx, extra_paths.unwrap_or_default())
        };

        let use_managed_copy = platform::is_mobile()
            || resolved_mdx.starts_with("content://")
            || resolved_mdx.starts_with("file://");

        let source = if use_managed_copy {
            mobile_import::stage_and_install_managed_cancellable(
                &app_data_dir,
                &existing_snapshot,
                &resolved_mdx,
                &resolved_extras,
                Some(&cancel_for_task),
                |p| mobile_import::open_picked_file(&app_clone, p),
            )?
        } else {
            let mdx_input = PathBuf::from(&resolved_mdx);
            catalog::inspect(&mdx_input).map_err(|e| describe(&e))?
        };
        if cancel_for_task.load(Ordering::Relaxed) {
            if use_managed_copy { mobile_import::cleanup_managed_source_files(&app_data_dir, &source.mdx); }
            return Err(http::DOWNLOAD_CANCELLED_ERR.to_owned());
        }
        let opened = open_source(&index_dir, &source.mdx);
        if cancel_for_task.load(Ordering::Relaxed) {
            if use_managed_copy { mobile_import::cleanup_managed_source_files(&app_data_dir, &source.mdx); }
            return Err(http::DOWNLOAD_CANCELLED_ERR.to_owned());
        }
        let store = ResourceStore::open_for_source(&source.mdx, source.mdd.as_deref());
        Ok::<_, String>((source, opened, store, use_managed_copy))
    })
    .await
    .map_err(|e| format!("import task failed: {e}"))??;

    if cancel_flag.load(Ordering::Relaxed) {
        if use_managed_copy { mobile_import::cleanup_managed_source_files(&app_data_after, &source.mdx); }
        return Err(http::DOWNLOAD_CANCELLED_ERR.to_owned());
    }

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
    if cancel_flag.load(Ordering::Relaxed) {
        inner.catalog.remove(id);
        if use_managed_copy { mobile_import::cleanup_managed_source_files(&inner.app_data_dir, &source.mdx); }
        return Err(http::DOWNLOAD_CANCELLED_ERR.to_owned());
    }
    inner.open.insert(id, opened);
    inner.resources.insert(id, store);
    inner.catalog.save(&inner.catalog_path)?;
    Ok(sources_dto(&inner))
}

#[tauri::command]
fn cancel_dictionary_import(cancels: tauri::State<'_, PackCancelState>) -> Result<bool, String> {
    use std::sync::atomic::Ordering;
    let map = cancels.0.lock().map_err(|_| "dictionary cancel state poisoned".to_owned())?;
    if let Some(flag) = map.get("dictionary-import") {
        flag.store(true, Ordering::Relaxed);
        Ok(true)
    } else {
        Ok(false)
    }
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
        if let Some(ref pid) = src.pack_id {
            dict_packs::uninstall_pack_files(&inner.app_data_dir, pid);
        } else {
            mobile_import::cleanup_managed_source_files(&inner.app_data_dir, &src.mdx);
        }
    }
    Ok(sources_dto(&inner))
}

#[tauri::command]
fn list_dict_packs(state: tauri::State<AppState>) -> Result<Vec<PackStatusDto>, String> {
    let inner = lock(&state)?;
    Ok(dict_packs::list_pack_statuses(
        &inner.app_data_dir,
        inner.resource_dir.as_deref(),
        &inner.catalog,
    ))
}

#[tauri::command]
async fn refresh_dict_packs_manifest(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<PackStatusDto>, String> {
    let app_data_dir = {
        let inner = lock(&state)?;
        inner.app_data_dir.clone()
    };
    tauri::async_runtime::spawn_blocking(move || dict_packs::refresh_manifest(&app_data_dir, None))
        .await
        .map_err(|e| format!("Manifest refresh task failed: {e}"))??;
    let inner = lock(&state)?;
    Ok(dict_packs::list_pack_statuses(
        &inner.app_data_dir,
        inner.resource_dir.as_deref(),
        &inner.catalog,
    ))
}

#[tauri::command]
async fn install_dict_pack(
    pack_id: String,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    cancels: tauri::State<'_, PackCancelState>,
) -> Result<PackActionResult, String> {
    use std::sync::atomic::{AtomicBool, Ordering};

    let (app_data_dir, resource_dir, index_dir, pack_spec) = {
        let inner = lock(&state)?;
        if inner.catalog.find_by_pack_id(&pack_id).is_some() {
            return Err("Dictionary pack is already installed.".to_owned());
        }
        let manifest = dict_packs::load_manifest(&inner.app_data_dir);
        let spec = manifest
            .packs
            .into_iter()
            .find(|p| p.id == pack_id)
            .ok_or_else(|| format!("Unknown dictionary pack `{pack_id}`"))?;
        (
            inner.app_data_dir.clone(),
            inner.resource_dir.clone(),
            inner.index_dir.clone(),
            spec,
        )
    };

    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        let mut map = cancels
            .0
            .lock()
            .map_err(|_| "pack cancel state poisoned".to_owned())?;
        if map.contains_key(&pack_id) {
            return Err("Download already in progress for this pack.".to_owned());
        }
        map.insert(pack_id.clone(), Arc::clone(&cancel_flag));
    }
    let _cancel_guard = PackCancelGuard {
        map: &cancels.0,
        pack_id: pack_id.clone(),
        token: Arc::clone(&cancel_flag),
    };
    let _keep_screen_on = mobile_bridge::KeepScreenOnGuard::acquire();

    let app_for_ev = app.clone();
    let app_data_for_task = app_data_dir.clone();
    let cancel_for_task = Arc::clone(&cancel_flag);
    let (source, opened, store) = tauri::async_runtime::spawn_blocking(move || {
        let source = dict_packs::install_pack_to_storage_cancellable(
            &app_data_for_task,
            resource_dir.as_deref(),
            &pack_spec,
            Some(Arc::clone(&cancel_for_task)),
            |ev| {
                let _ = app_for_ev.emit("dict-pack-progress", ev);
            },
        )?;
        if cancel_for_task.load(Ordering::Relaxed) {
            if let Some(ref pid) = source.pack_id {
                dict_packs::uninstall_pack_files(&app_data_for_task, pid);
            }
            return Err(http::DOWNLOAD_CANCELLED_ERR.to_owned());
        }
        let opened = open_source(&index_dir, &source.mdx);
        let store = ResourceStore::open_for_source(&source.mdx, source.mdd.as_deref());
        Ok::<_, String>((source, opened, store))
    })
    .await
    .map_err(|e| format!("Pack install task failed: {e}"))??;

    if cancel_flag.load(Ordering::Relaxed) {
        if let Some(ref pid) = source.pack_id {
            dict_packs::uninstall_pack_files(&app_data_dir, pid);
        }
        return Err(http::DOWNLOAD_CANCELLED_ERR.to_owned());
    }

    let mut inner = lock(&state)?;
    let id = match inner.catalog.add(source.clone()) {
        Ok(id) => id,
        Err(hy_core::catalog::ImportError::AlreadyImported) => {
            let existing_id = inner.catalog.find_id_by_path(&source.mdx).or_else(|| {
                source
                    .pack_id
                    .as_deref()
                    .and_then(|pid| inner.catalog.find_by_pack_id(pid).map(|s| s.id))
            });
            if let Some(eid) = existing_id {
                if let Some(pid) = source.pack_id.clone() {
                    inner.catalog.repair_pack_metadata(
                        eid,
                        pid,
                        source.license.clone(),
                        source.attribution_url.clone(),
                        source.is_builtin,
                    );
                }
                inner.catalog.update_entry_count(eid, source.entry_count);
                eid
            } else {
                if let Some(ref pid) = source.pack_id {
                    dict_packs::uninstall_pack_files(&inner.app_data_dir, pid);
                }
                return Err(describe(&hy_core::catalog::ImportError::AlreadyImported));
            }
        }
        Err(e) => {
            if let Some(ref pid) = source.pack_id {
                dict_packs::uninstall_pack_files(&inner.app_data_dir, pid);
            }
            return Err(describe(&e));
        }
    };
    inner.open.insert(id, opened);
    inner.resources.insert(id, store);
    inner.catalog.save(&inner.catalog_path)?;
    Ok(PackActionResult {
        sources: sources_dto(&inner),
        packs: dict_packs::list_pack_statuses(
            &inner.app_data_dir,
            inner.resource_dir.as_deref(),
            &inner.catalog,
        ),
    })
}

#[tauri::command]
fn cancel_dict_pack_install(
    pack_id: String,
    cancels: tauri::State<'_, PackCancelState>,
) -> Result<bool, String> {
    use std::sync::atomic::Ordering;
    let map = cancels
        .0
        .lock()
        .map_err(|_| "pack cancel state poisoned".to_owned())?;
    if let Some(flag) = map.get(&pack_id) {
        flag.store(true, Ordering::Relaxed);
        Ok(true)
    } else {
        Ok(false)
    }
}

#[tauri::command]
fn uninstall_dict_pack(
    pack_id: String,
    state: tauri::State<AppState>,
) -> Result<PackActionResult, String> {
    let mut inner = lock(&state)?;
    if let Some(id) = inner.catalog.find_by_pack_id(&pack_id).map(|s| s.id) {
        inner.catalog.remove(id);
        inner.open.remove(&id);
        inner.resources.remove(&id);
    }
    dict_packs::uninstall_pack_files(&inner.app_data_dir, &pack_id);
    inner.catalog.save(&inner.catalog_path)?;
    Ok(PackActionResult {
        sources: sources_dto(&inner),
        packs: dict_packs::list_pack_statuses(
            &inner.app_data_dir,
            inner.resource_dir.as_deref(),
            &inner.catalog,
        ),
    })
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
    inner.photo_cache.clear();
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
    target_lang: Option<String>,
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
    let clean_target = target_lang
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let (tokens, translation_settings, app_data_dir, ai_profiles, active_ai_id, cache_key, cached) = {
        let inner = lock(&state)?;
        let tokens = sentence::tokenize_sentence(&query, |_| false);
        // An explicit provider selection must not reuse an offline-first result
        // cached while the same provider happened to be the default fallback.
        let eff_pid = clean_pid
            .as_deref()
            .map(|id| format!("explicit:{id}"))
            .unwrap_or_else(|| format!("auto:{}", inner.translation.active_online_profile_id));
        let cache_key = translate::translation_cache_key(
            &inner.translation,
            &eff_pid,
            &query,
            clean_target.as_deref(),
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
        let target_clone = clean_target.clone();
        let res = tauri::async_runtime::spawn_blocking(move || {
            translate::translate_sentence_with_profiles(
                &q_clone,
                &translation_settings,
                &app_data_dir,
                &ai_profiles,
                &active_ai_id,
                pid_clone.as_deref(),
                target_clone.as_deref(),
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
    inner.photo_cache.clear();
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
    inner.photo_cache.clear();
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
    pack: Option<String>,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    cancels: tauri::State<'_, PackCancelState>,
) -> Result<OfflineModelStatus, String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    let (app_data_dir, custom_mirror) = {
        let inner = lock(&state)?;
        (
            inner.app_data_dir.clone(),
            inner.translation.model_mirror_url.clone(),
        )
    };
    let pack_name = pack.unwrap_or_else(|| "en-zh".to_owned());
    let cancel_key = format!("model:{}", pack_name.trim().to_ascii_lowercase());
    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        let mut map = cancels.0.lock().map_err(|_| "model cancel state poisoned".to_owned())?;
        if map.contains_key(&cancel_key) {
            return Err("Model installation already in progress for this pack.".to_owned());
        }
        map.insert(cancel_key.clone(), Arc::clone(&cancel_flag));
    }
    let _cancel_guard = PackCancelGuard {
        map: &cancels.0,
        pack_id: cancel_key,
        token: Arc::clone(&cancel_flag),
    };
    let _keep_screen_on = mobile_bridge::KeepScreenOnGuard::acquire();
    let app_clone = app.clone();
    let cancel_for_task = Arc::clone(&cancel_flag);
    let status = tauri::async_runtime::spawn_blocking(move || {
        translate::install_offline_model_pack_with_mirror_cancellable(
            &app_data_dir,
            &pack_name,
            &custom_mirror,
            Some(cancel_for_task),
            |progress| {
                let _ = app_clone.emit("offline-model-progress", &progress);
            },
        )
    })
    .await
    .map_err(|e| format!("Install task failed: {e}"))??;
    if cancel_flag.load(Ordering::Relaxed) {
        return Err(http::DOWNLOAD_CANCELLED_ERR.to_owned());
    }
    if let Ok(mut inner) = lock(&state) {
        if inner.translation.offline_engine == "none" || inner.translation.offline_engine.trim().is_empty() {
            inner.translation.offline_engine = "argos-local".to_owned();
            let _ = persist_translation_settings(&mut inner);
        }
        inner.tr_cache.clear();
        inner.photo_cache.clear();
    }
    Ok(status)
}

#[tauri::command]
fn cancel_offline_model_install(
    pack: Option<String>,
    cancels: tauri::State<'_, PackCancelState>,
) -> Result<bool, String> {
    use std::sync::atomic::Ordering;
    let pack_name = pack.unwrap_or_else(|| "en-zh".to_owned());
    let key = format!("model:{}", pack_name.trim().to_ascii_lowercase());
    let map = cancels.0.lock().map_err(|_| "model cancel state poisoned".to_owned())?;
    if let Some(flag) = map.get(&key) {
        flag.store(true, Ordering::Relaxed);
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Imports a local `.argosmodel` archive (local path or Android SAF `content://` URI)
/// for 100% offline model installation with zero internet access.
#[tauri::command]
async fn import_offline_model(
    path: String,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    cancels: tauri::State<'_, PackCancelState>,
) -> Result<ImportedOfflineModel, String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    let raw = path.trim().to_owned();
    if raw.is_empty() {
        return Err("No .argosmodel file selected.".to_owned());
    }
    let app_data_dir = {
        let inner = lock(&state)?;
        inner.app_data_dir.clone()
    };
    let cancel_key = "model-import".to_owned();
    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        let mut map = cancels.0.lock().map_err(|_| "model cancel state poisoned".to_owned())?;
        if map.contains_key(&cancel_key) {
            return Err("Model import already in progress.".to_owned());
        }
        map.insert(cancel_key.clone(), Arc::clone(&cancel_flag));
    }
    let _cancel_guard = PackCancelGuard {
        map: &cancels.0,
        pack_id: cancel_key,
        token: Arc::clone(&cancel_flag),
    };
    let app_clone = app.clone();
    let cancel_for_task = Arc::clone(&cancel_flag);
    let imported = tauri::async_runtime::spawn_blocking(move || {
        use std::io::{Read, Write};
        if cancel_for_task.load(Ordering::Relaxed) {
            return Err(http::DOWNLOAD_CANCELLED_ERR.to_owned());
        }
        std::fs::create_dir_all(&app_data_dir)
            .map_err(|e| format!("Failed to prepare app data dir: {e}"))?;
        let is_uri = raw.starts_with("content://") || raw.starts_with("file://");
        let (archive_path, temp_copy) = if is_uri {
            let mut src = mobile_import::open_picked_file(&app_clone, &raw)?;
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let tmp = app_data_dir.join(format!(".import-model-{nonce}.argosmodel"));
            let mut dst = std::fs::File::create(&tmp)
                .map_err(|e| format!("Failed to stage imported model file: {e}"))?;
            let copy_result: Result<(), String> = (|| {
                let mut buffer = [0u8; 64 * 1024];
                loop {
                    if cancel_for_task.load(Ordering::Relaxed) {
                        return Err(http::DOWNLOAD_CANCELLED_ERR.to_owned());
                    }
                    let count = src.read(&mut buffer).map_err(|e| format!("Failed reading selected .argosmodel file: {e}"))?;
                    if count == 0 { return Ok(()); }
                    dst.write_all(&buffer[..count]).map_err(|e| format!("Failed staging selected .argosmodel file: {e}"))?;
                }
            })();
            if let Err(e) = copy_result {
                let _ = std::fs::remove_file(&tmp);
                return Err(e);
            }
            (tmp.clone(), Some(tmp))
        } else {
            (PathBuf::from(&raw), None)
        };
        let res = translate::import_offline_model_from_file_cancellable(&app_data_dir, &archive_path, Some(&cancel_for_task));
        if let Some(tmp) = temp_copy {
            let _ = std::fs::remove_file(tmp);
        }
        res
    })
    .await
    .map_err(|e| format!("Model import task failed: {e}"))??;
    if let Ok(mut inner) = lock(&state) {
        if inner.translation.offline_engine == "none" || inner.translation.offline_engine.trim().is_empty() {
            inner.translation.offline_engine = "argos-local".to_owned();
            let _ = persist_translation_settings(&mut inner);
        }
        inner.tr_cache.clear();
        inner.photo_cache.clear();
    }
    Ok(imported)
}

#[tauri::command]
fn cancel_offline_model_import(cancels: tauri::State<'_, PackCancelState>) -> Result<bool, String> {
    use std::sync::atomic::Ordering;
    let map = cancels.0.lock().map_err(|_| "model cancel state poisoned".to_owned())?;
    if let Some(flag) = map.get("model-import") {
        flag.store(true, Ordering::Relaxed);
        Ok(true)
    } else {
        Ok(false)
    }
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
fn remove_offline_model(
    pack: Option<String>,
    state: tauri::State<AppState>,
) -> Result<OfflineModelStatus, String> {
    let mut inner = lock(&state)?;
    let status = translate::remove_offline_model_pack(&inner.app_data_dir, pack.as_deref())?;
    inner.tr_cache.clear();
    Ok(status)
}

#[derive(Serialize)]
struct PlatformInfo {
    os: &'static str,
    is_mobile: bool,
    supports_argos_local: bool,
    supports_offline_voice: bool,
    ct2_available: bool,
    supports_clipboard_watch: bool,
    secret_storage: &'static str,
    has_native_ocr: bool,
    native_ocr_label: &'static str,
}

#[tauri::command]
fn get_platform_info() -> PlatformInfo {
    let is_mobile = platform::is_mobile();
    PlatformInfo {
        os: platform::os_name(),
        is_mobile,
        supports_argos_local: cfg!(any(desktop, target_os = "android")),
        supports_offline_voice: cfg!(target_os = "android"),
        ct2_available: mobile_bridge::android_ct2_available(),
        supports_clipboard_watch: !is_mobile,
        secret_storage: secrets::storage_label(),
        has_native_ocr: vision::has_native_ocr(),
        native_ocr_label: vision::native_ocr_label(),
    }
}

#[derive(Serialize)]
struct VoiceTranslatedSegment {
    utterance_id: u64,
    direction: String,
    asr_lang: String,
    text: String,
    duration_ms: u64,
    translation: Option<TranslationResult>,
    translation_error: Option<String>,
}

#[derive(Serialize)]
struct VoiceInjectWavTestResult {
    ok: bool,
    direction: String,
    asr_lang: String,
    active_model_lang: Option<String>,
    segments: Vec<VoiceTranslatedSegment>,
}

#[tauri::command]
fn get_voice_status(state: tauri::State<AppState>) -> Result<VoiceSystemStatus, String> {
    let inner = lock(&state)?;
    Ok(voice_models::voice_system_status(&inner.app_data_dir))
}

#[tauri::command]
async fn install_voice_model(
    model_id: String,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    cancels: tauri::State<'_, PackCancelState>,
) -> Result<VoiceSystemStatus, String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    let (app_data_dir, custom_mirror) = {
        let inner = lock(&state)?;
        (
            inner.app_data_dir.clone(),
            inner.translation.model_mirror_url.clone(),
        )
    };
    let norm_id = model_id.trim().to_ascii_lowercase();
    let cancel_key = format!("voice-model:{norm_id}");
    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        let mut map = cancels
            .0
            .lock()
            .map_err(|_| "voice model cancel state poisoned".to_owned())?;
        if map.contains_key(&cancel_key) {
            return Err("Voice model installation is already in progress.".to_owned());
        }
        map.insert(cancel_key.clone(), Arc::clone(&cancel_flag));
    }
    let _cancel_guard = PackCancelGuard {
        map: &cancels.0,
        pack_id: cancel_key,
        token: Arc::clone(&cancel_flag),
    };
    let _keep_screen_on = mobile_bridge::KeepScreenOnGuard::acquire();
    let app_clone = app.clone();
    let cancel_for_task = Arc::clone(&cancel_flag);
    let status = tauri::async_runtime::spawn_blocking(move || {
        voice_models::install_voice_model_cancellable(
            &app_data_dir,
            &norm_id,
            &custom_mirror,
            Some(cancel_for_task),
            |progress| {
                let _ = app_clone.emit("voice-model-progress", &progress);
            },
        )
    })
    .await
    .map_err(|e| format!("Voice model install task failed: {e}"))??;
    if cancel_flag.load(Ordering::Relaxed) {
        return Err(http::DOWNLOAD_CANCELLED_ERR.to_owned());
    }
    Ok(status)
}

#[tauri::command]
fn cancel_voice_model_install(
    model_id: String,
    cancels: tauri::State<'_, PackCancelState>,
) -> Result<bool, String> {
    use std::sync::atomic::Ordering;
    let key = format!("voice-model:{}", model_id.trim().to_ascii_lowercase());
    let map = cancels
        .0
        .lock()
        .map_err(|_| "voice model cancel state poisoned".to_owned())?;
    if let Some(flag) = map.get(&key) {
        flag.store(true, Ordering::Relaxed);
        Ok(true)
    } else {
        Ok(false)
    }
}

#[tauri::command]
async fn import_voice_model(
    path: String,
    expected_model_id: Option<String>,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    cancels: tauri::State<'_, PackCancelState>,
) -> Result<ImportedVoiceModelResult, String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    let raw = path.trim().to_owned();
    if raw.is_empty() {
        return Err("No voice model file selected.".to_owned());
    }
    let app_data_dir = {
        let inner = lock(&state)?;
        inner.app_data_dir.clone()
    };
    let cancel_key = "voice-model-import".to_owned();
    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        let mut map = cancels
            .0
            .lock()
            .map_err(|_| "voice model cancel state poisoned".to_owned())?;
        if map.contains_key(&cancel_key) {
            return Err("Voice model import is already in progress.".to_owned());
        }
        map.insert(cancel_key.clone(), Arc::clone(&cancel_flag));
    }
    let _cancel_guard = PackCancelGuard {
        map: &cancels.0,
        pack_id: cancel_key,
        token: Arc::clone(&cancel_flag),
    };
    let _keep_screen_on = mobile_bridge::KeepScreenOnGuard::acquire();
    let app_clone = app.clone();
    let cancel_for_task = Arc::clone(&cancel_flag);
    tauri::async_runtime::spawn_blocking(move || {
        use std::io::{Read, Write};
        if cancel_for_task.load(Ordering::Relaxed) {
            return Err(http::DOWNLOAD_CANCELLED_ERR.to_owned());
        }
        std::fs::create_dir_all(&app_data_dir)
            .map_err(|e| format!("Failed to prepare app data dir: {e}"))?;
        let is_uri = raw.starts_with("content://") || raw.starts_with("file://");
        let (file_path, temp_copy) = if is_uri {
            let mut src = mobile_import::open_picked_file(&app_clone, &raw)?;
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let tmp = app_data_dir.join(format!(".import-voice-{nonce}.bin"));
            let mut dst = std::fs::File::create(&tmp)
                .map_err(|e| format!("Failed staging selected voice model: {e}"))?;
            let copy_res: Result<(), String> = (|| {
                let mut buffer = [0u8; 64 * 1024];
                loop {
                    if cancel_for_task.load(Ordering::Relaxed) {
                        return Err(http::DOWNLOAD_CANCELLED_ERR.to_owned());
                    }
                    let count = src
                        .read(&mut buffer)
                        .map_err(|e| format!("Failed reading selected voice model: {e}"))?;
                    if count == 0 {
                        return Ok(());
                    }
                    dst.write_all(&buffer[..count])
                        .map_err(|e| format!("Failed writing staged voice model: {e}"))?;
                }
            })();
            if let Err(e) = copy_res {
                let _ = std::fs::remove_file(&tmp);
                return Err(e);
            }
            (tmp.clone(), Some(tmp))
        } else {
            (PathBuf::from(&raw), None)
        };
        let res = voice_models::import_voice_model_from_file_cancellable(
            &app_data_dir,
            &file_path,
            expected_model_id.as_deref(),
            Some(&cancel_for_task),
        );
        if let Some(tmp) = temp_copy {
            let _ = std::fs::remove_file(tmp);
        }
        res
    })
    .await
    .map_err(|e| format!("Voice model import task failed: {e}"))?
}

#[tauri::command]
fn cancel_voice_model_import(cancels: tauri::State<'_, PackCancelState>) -> Result<bool, String> {
    use std::sync::atomic::Ordering;
    let map = cancels
        .0
        .lock()
        .map_err(|_| "voice model cancel state poisoned".to_owned())?;
    if let Some(flag) = map.get("voice-model-import") {
        flag.store(true, Ordering::Relaxed);
        Ok(true)
    } else {
        Ok(false)
    }
}

#[tauri::command]
fn remove_voice_model(
    model_id: String,
    state: tauri::State<AppState>,
) -> Result<VoiceSystemStatus, String> {
    let inner = lock(&state)?;
    voice_models::remove_voice_model(&inner.app_data_dir, &model_id)
}

#[tauri::command]
fn voice_permission_status() -> mobile_bridge::AndroidVoicePermissionStatus {
    mobile_bridge::android_voice_permission_status()
}

#[tauri::command]
async fn request_voice_permission() -> Result<mobile_bridge::AndroidVoicePermissionStatus, String> {
    tauri::async_runtime::spawn_blocking(mobile_bridge::android_request_voice_permission)
        .await
        .map_err(|e| format!("Permission request failed: {e}"))?
}

#[tauri::command]
fn open_android_app_settings() -> Result<(), String> {
    mobile_bridge::android_open_app_settings()
}

static VOICE_EVENT_PUMP_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn drain_and_emit_voice_events(app: &tauri::AppHandle) -> (usize, bool) {
    let (events, still_listening) = mobile_bridge::android_voice_drain_events();
    let count = events.len();
    for ev in events {
        let _ = app.emit("hy-voice-event", &ev);
    }
    (count, still_listening)
}

fn start_voice_event_pump(app: tauri::AppHandle) {
    use std::sync::atomic::Ordering;
    let generation = VOICE_EVENT_PUMP_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::Builder::new()
        .name("hy-voice-event-pump".to_owned())
        .spawn(move || {
            let mut idle_polls = 0u32;
            loop {
                if VOICE_EVENT_PUMP_GEN.load(Ordering::SeqCst) != generation {
                    break;
                }
                let (count, still_listening) = drain_and_emit_voice_events(&app);
                if still_listening || count > 0 {
                    idle_polls = 0;
                } else {
                    idle_polls += 1;
                    // Allow a short tail window for Stop-flush decode events to land cleanly.
                    if idle_polls >= 15 {
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(65));
            }
        })
        .ok();
}

#[tauri::command]
async fn voice_start_listening(
    direction: String,
    enable_preview: Option<bool>,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<VoiceSystemStatus, String> {
    let app_data_dir = {
        let inner = lock(&state)?;
        inner.app_data_dir.clone()
    };
    let dir = voice_models::normalize_voice_direction(&direction).to_owned();
    let preview = enable_preview.unwrap_or(true);
    let app_for_pump = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = voice_models::voice_system_status(&app_data_dir);
        let readiness = if dir == "zh-ru" { &st.zh_ru } else { &st.ru_zh };
        if !readiness.ready {
            return Err(format!("Cannot start offline voice translation: {}", readiness.detail));
        }
        let payload = voice_models::resolve_start_payload(&app_data_dir, &dir, preview)?;
        mobile_bridge::android_voice_start_listening(payload)?;
        start_voice_event_pump(app_for_pump);
        Ok(voice_models::voice_system_status(&app_data_dir))
    })
    .await
    .map_err(|e| format!("Voice start task failed: {e}"))?
}

#[tauri::command]
async fn voice_stop_listening(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<VoiceSystemStatus, String> {
    let app_data_dir = {
        let inner = lock(&state)?;
        inner.app_data_dir.clone()
    };
    tauri::async_runtime::spawn_blocking(move || {
        mobile_bridge::android_voice_stop_listening()?;
        // Drain every event produced during Stop-flush (final segment, diagnostic, idle state)
        // and emit directly via Rust AppHandle -> WebView `window.__TAURI__.event.listen`.
        for _ in 0..8 {
            let (count, still_listening) = drain_and_emit_voice_events(&app);
            if count == 0 && !still_listening {
                break;
            }
        }
        Ok(voice_models::voice_system_status(&app_data_dir))
    })
    .await
    .map_err(|e| format!("Voice stop task failed: {e}"))?
}

#[tauri::command]
fn voice_release_resources() -> Result<(), String> {
    VOICE_EVENT_PUMP_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    mobile_bridge::android_voice_release_resources();
    Ok(())
}

#[tauri::command]
async fn voice_translate_utterance(
    text: String,
    direction: String,
    state: tauri::State<'_, AppState>,
) -> Result<TranslationResult, String> {
    let app_data_dir = {
        let inner = lock(&state)?;
        inner.app_data_dir.clone()
    };
    tauri::async_runtime::spawn_blocking(move || {
        translate::translate_voice_offline(&app_data_dir, &text, &direction)
    })
    .await
    .map_err(|e| format!("Voice translation task failed: {e}"))?
}

#[tauri::command]
async fn voice_inject_wav_test(
    wav_path: String,
    direction: String,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<VoiceInjectWavTestResult, String> {
    let app_data_dir = {
        let inner = lock(&state)?;
        inner.app_data_dir.clone()
    };
    tauri::async_runtime::spawn_blocking(move || {
        let payload = voice_models::resolve_inject_wav_payload(&app_data_dir, &direction, &wav_path)?;
        let resp = mobile_bridge::android_voice_inject_wav(payload)?;
        // Drain & emit queued Kotlin voice events (vad level/stage/segment/diagnostic/state)
        // through the exact same Rust -> WebView event path used by live microphone capture.
        for _ in 0..8 {
            let (count, _) = drain_and_emit_voice_events(&app);
            if count == 0 {
                break;
            }
        }
        let mut translated_segments = Vec::with_capacity(resp.segments.len());
        for seg in resp.segments {
            match translate::translate_voice_offline(&app_data_dir, &seg.text, &seg.direction) {
                Ok(tr) => translated_segments.push(VoiceTranslatedSegment {
                    utterance_id: seg.utterance_id,
                    direction: seg.direction,
                    asr_lang: seg.asr_lang,
                    text: seg.text,
                    duration_ms: seg.duration_ms,
                    translation: Some(tr),
                    translation_error: None,
                }),
                Err(err) => translated_segments.push(VoiceTranslatedSegment {
                    utterance_id: seg.utterance_id,
                    direction: seg.direction,
                    asr_lang: seg.asr_lang,
                    text: seg.text,
                    duration_ms: seg.duration_ms,
                    translation: None,
                    translation_error: Some(err),
                }),
            }
        }
        Ok(VoiceInjectWavTestResult {
            ok: resp.ok,
            direction: resp.direction,
            asr_lang: resp.asr_lang,
            active_model_lang: resp.active_model_lang,
            segments: translated_segments,
        })
    })
    .await
    .map_err(|e| format!("WAV injection task failed: {e}"))?
}

#[tauri::command]
async fn voice_speak_text(
    text: String,
    lang: String,
) -> Result<mobile_bridge::AndroidVoiceTtsOutcome, String> {
    tauri::async_runtime::spawn_blocking(move || {
        mobile_bridge::android_voice_speak_text(&text, &lang)
    })
    .await
    .map_err(|e| format!("Voice TTS task failed: {e}"))?
}

#[tauri::command]
fn voice_stop_speaking() -> Result<(), String> {
    mobile_bridge::android_voice_stop_speaking();
    Ok(())
}

/// Reads plain text from the system clipboard. Only called when user explicitly enables
/// Clipboard Watch on desktop (PRD §9.2) or taps the Paste button on mobile.
#[tauri::command]
fn read_clipboard(app: tauri::AppHandle) -> Result<String, String> {
    clipboard::read_text_for_app(&app)
}

/// Writes plain text to the system clipboard (reliable fallback for Copy buttons
/// across WKWebView, WebView2, WebKitGTK, iOS, and Android), and marks it as self-copied so
/// Clipboard Watch never self-triggers.
#[tauri::command]
fn write_clipboard(
    text: String,
    app: tauri::AppHandle,
    state: tauri::State<AppState>,
) -> Result<(), String> {
    if let Ok(mut inner) = lock(&state) {
        inner.self_copy_guard = Some((std::time::Instant::now(), text.trim().to_owned()));
    }
    clipboard::write_text_for_app(&app, &text)
}

/// Returns and clears any pending quick-lookup text delivered via Android `ACTION_PROCESS_TEXT`
/// or `hydict://lookup?q=...` URL scheme.
#[tauri::command]
fn take_pending_lookup() -> Option<String> {
    mobile_bridge::take_pending_lookup()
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
    settings.double_window_ms = settings.double_window_ms.clamp(250, 2000);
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
fn take_pending_popup_query(state: tauri::State<AppState>) -> Option<String> {
    state
        .0
        .lock()
        .ok()
        .and_then(|mut g| g.pending_popup_query.take())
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
fn show_popup_near_cursor(app: &tauri::AppHandle, inner: &Arc<Mutex<Inner>>, query: String) {
    if let Ok(mut guard) = inner.lock() {
        guard.pending_popup_query = Some(query.clone());
        guard.popup_shown_at = Some(std::time::Instant::now());
    }
    let app_handle = app.clone();
    let q_main = query.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(pop) = app_handle.get_webview_window("popup") else {
            return;
        };

        // Position popup near cursor with multi-monitor clamping so it never clips off-screen.
        if let Ok(cursor) = app_handle.cursor_position() {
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
        let _ = pop.set_always_on_top(true);
        clipboard_watch::activate_app_for_popup();
        let _ = pop.show();
        let _ = pop.set_focus();
        let _ = pop.emit("popup-query", q_main);
    });

    // Follow-up emit for first-ever popup reveal when WKWebView finishes attaching JS listeners.
    let app_retry = app.clone();
    let inner_retry = Arc::clone(inner);
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(120));
        let still_pending = inner_retry
            .lock()
            .ok()
            .and_then(|g| g.pending_popup_query.clone());
        if let Some(q) = still_pending {
            if let Some(pop) = app_retry.get_webview_window("popup") {
                let _ = pop.emit("popup-query", q);
            }
        }
    });
}

#[cfg(desktop)]
fn read_clipboard_event_on_main(app: &tauri::AppHandle) -> (Option<String>, Option<String>) {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    if app
        .run_on_main_thread(move || {
            let frontmost = clipboard_watch::frontmost_app_id();
            let text = if clipboard_watch::is_blocked_frontmost_app(frontmost.as_deref()) {
                None
            } else {
                clipboard_watch::read_clipboard_native()
            };
            let _ = tx.send((frontmost, text));
        })
        .is_err()
    {
        return (None, None);
    }
    rx.recv_timeout(std::time::Duration::from_millis(400))
        .unwrap_or((None, None))
}

#[cfg(desktop)]
fn spawn_clipboard_watcher(app: tauri::AppHandle, inner: Arc<Mutex<Inner>>) {
    std::thread::spawn(move || {
        let mut last_seq = clipboard_watch::clipboard_change_count();
        let mut detector = clipboard_watch::CopyTriggerDetector::default();
        let mut was_enabled = false;

        loop {
            std::thread::sleep(std::time::Duration::from_millis(60));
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
            // If user pressed Cmd+C twice faster than one poll tick, count both events so double-copy triggers!
            let delta = seq.saturating_sub(last_seq).clamp(1, 2);
            last_seq = seq;

            // Read frontmost app & pasteboard on the main thread (critical on macOS so NSWorkspace is never stale).
            let (frontmost, raw_opt) = read_clipboard_event_on_main(&app);
            if clipboard_watch::is_blocked_frontmost_app(frontmost.as_deref()) {
                detector.reset();
                continue;
            }

            let Some(raw) = raw_opt else {
                continue;
            };
            let trimmed = raw.trim();
            if let Some((at, guard_text)) = &self_guard {
                if at.elapsed() < std::time::Duration::from_secs(3) && guard_text == trimmed {
                    continue;
                }
            }

            let now = std::time::Instant::now();
            let mut triggered_query = None;
            for _ in 0..delta {
                if let Some(q) = detector.on_copy_event(trimmed, &settings, now) {
                    triggered_query = Some(q);
                    break;
                }
            }
            if let Some(triggered_query) = triggered_query {
                if settings.action == "main" {
                    let _ = open_in_main_tab(triggered_query, app.clone());
                } else {
                    show_popup_near_cursor(&app, &inner, triggered_query);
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
        self.translate_with_target(query, force_sentence, None)
    }

    fn translate_with_target(
        &self,
        query: &str,
        force_sentence: bool,
        target_lang: Option<&str>,
    ) -> serde_json::Value {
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
        let clean_target = target_lang
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let snapshot = {
            let Ok(inner) = self.inner.lock() else {
                return serde_json::json!({ "error": "state poisoned" });
            };
            let tokens = sentence::tokenize_sentence(query, |_| false);
            let cache_key = translate::translation_cache_key(
                &inner.translation,
                &inner.translation.active_online_profile_id,
                query,
                clean_target,
            );
            let cached = inner.tr_cache.get(&cache_key).cloned();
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
                cache_key,
                cached,
            )
        };
        let (tokens, translation_settings, app_data_dir, ai_profile, cache_key, cached) = snapshot;
        let translation = if let Some(hit) = cached {
            hit
        } else {
            let res = translate::translate_sentence_with_ai_target(
                query,
                &translation_settings,
                &app_data_dir,
                ai_profile.as_ref(),
                clean_target,
            );
            if res.status == "translated" {
                if let Ok(mut inner) = self.inner.lock() {
                    inner.tr_cache.insert(cache_key, res.clone());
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

    fn has_native_ocr(&self) -> bool {
        vision::has_native_ocr()
    }

    fn translate_photo(
        &self,
        image_data_url: String,
        target_lang: String,
        engine: Option<String>,
        profile_id: Option<String>,
    ) -> Result<serde_json::Value, String> {
        let lang = if target_lang.trim().is_empty() {
            "auto".to_owned()
        } else {
            target_lang.trim().to_owned()
        };
        let chosen_engine = match engine.as_deref().map(str::trim) {
            Some("apple-vision") | Some("native-ocr") => "apple-vision".to_owned(),
            Some("vlm") => "vlm".to_owned(),
            _ => {
                if vision::has_native_ocr() {
                    "apple-vision".to_owned()
                } else {
                    "vlm".to_owned()
                }
            }
        };

        if chosen_engine == "apple-vision" {
            let (tr_settings, app_data_dir, tr_ai_profile, key, cached) = {
                let inner = self
                    .inner
                    .lock()
                    .map_err(|_| "state poisoned".to_owned())?;
                let ai_p = active_translation_ai_profile(&inner);
                let sig =
                    doc_translate::engine_signature_for_target(&inner.translation, ai_p.as_ref(), Some(&lang));
                let key = vision::cache_key("apple-vision", &sig, &lang, &image_data_url);
                let cached = inner.photo_cache.get(&key).cloned();
                (
                    inner.translation.clone(),
                    inner.app_data_dir.clone(),
                    ai_p,
                    key,
                    cached,
                )
            };
            if let Some(mut hit) = cached {
                hit.cached = true;
                return serde_json::to_value(hit).map_err(|e| e.to_string());
            }
            let res = vision::run_native_ocr_translate(
                &image_data_url,
                &lang,
                &tr_settings,
                &app_data_dir,
                tr_ai_profile.as_ref(),
            );
            if res.status == "ok" {
                if let Ok(mut inner) = self.inner.lock() {
                    if inner.photo_cache.len() >= 24 {
                        inner.photo_cache.clear();
                    }
                    inner.photo_cache.insert(key, res.clone());
                }
            }
            return serde_json::to_value(res).map_err(|e| e.to_string());
        }

        let (profile, foreign_target, key, cached) = {
            let inner = self
                .inner
                .lock()
                .map_err(|_| "state poisoned".to_owned())?;
            let pid = profile_id
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&inner.ai.active_profile_id);
            let profile = inner
                .ai
                .profiles
                .iter()
                .find(|p| p.id == pid)
                .or_else(|| inner.ai.profiles.first())
                .cloned()
                .ok_or_else(|| "No AI profile configured in Desktop App".to_owned())?;
            let foreign = inner.translation.foreign_target_lang.clone();
            let sig = format!("{}|{}|{}", profile.id, profile.model.trim(), foreign);
            let key = vision::cache_key("vlm", &sig, &lang, &image_data_url);
            let cached = inner.photo_cache.get(&key).cloned();
            (profile, foreign, key, cached)
        };
        if let Some(mut hit) = cached {
            hit.cached = true;
            return serde_json::to_value(hit).map_err(|e| e.to_string());
        }
        let res = vision::run_photo_translate(&image_data_url, &lang, &foreign_target, &profile);
        if res.status == "ok" {
            if let Ok(mut inner) = self.inner.lock() {
                if inner.photo_cache.len() >= 24 {
                    inner.photo_cache.clear();
                }
                inner.photo_cache.insert(key, res.clone());
            }
        }
        serde_json::to_value(res).map_err(|e| e.to_string())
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

fn active_translation_ai_profile(inner: &Inner) -> Option<AiProfile> {
    let pid = if inner.translation.online_ai_profile_id.trim().is_empty() {
        inner.ai.active_profile_id.as_str()
    } else {
        inner.translation.online_ai_profile_id.trim()
    };
    inner
        .ai
        .profiles
        .iter()
        .find(|p| p.id == pid)
        .or_else(|| inner.ai.profiles.first())
        .cloned()
}

/// Phase A manual-only Photo translation (`PD-01`, D-03).
/// Supports `engine = "apple-vision"` (macOS native offline OCR + translation engine)
/// and `engine = "vlm"` (OpenAI-compatible Vision AI profile).
#[tauri::command]
async fn translate_photo(
    image_data_url: String,
    target_lang: Option<String>,
    profile_id: Option<String>,
    engine: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<PhotoTranslateResponse, String> {
    let lang = target_lang.unwrap_or_else(|| "auto".to_owned());
    let chosen_engine = engine.unwrap_or_else(|| {
        if vision::has_native_ocr() {
            "apple-vision".to_owned()
        } else {
            "vlm".to_owned()
        }
    });

    if chosen_engine == "apple-vision" || chosen_engine == "native-ocr" {
        let (tr_settings, app_data_dir, tr_ai_profile, key, cached) = {
            let inner = lock(&state)?;
            let ai_p = active_translation_ai_profile(&inner);
            let sig = doc_translate::engine_signature_for_target(
                &inner.translation,
                ai_p.as_ref(),
                Some(&lang),
            );
            let key = vision::cache_key("apple-vision", &sig, &lang, &image_data_url);
            let cached = inner.photo_cache.get(&key).cloned();
            (
                inner.translation.clone(),
                inner.app_data_dir.clone(),
                ai_p,
                key,
                cached,
            )
        };
        if let Some(mut hit) = cached {
            hit.cached = true;
            return Ok(hit);
        }
        let lang_clone = lang.clone();
        let res = tauri::async_runtime::spawn_blocking(move || {
            vision::run_native_ocr_translate(
                &image_data_url,
                &lang_clone,
                &tr_settings,
                &app_data_dir,
                tr_ai_profile.as_ref(),
            )
        })
        .await
        .map_err(|e| format!("Apple Vision OCR task failed: {e}"))?;
        if res.status == "ok" {
            if let Ok(mut inner) = lock(&state) {
                if inner.photo_cache.len() >= 24 {
                    inner.photo_cache.clear();
                }
                inner.photo_cache.insert(key, res.clone());
            }
        }
        return Ok(res);
    }

    let (profile, foreign_target, key, cached) = {
        let inner = lock(&state)?;
        let pid = profile_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&inner.ai.active_profile_id);
        let profile = inner
            .ai
            .profiles
            .iter()
            .find(|p| p.id == pid)
            .or_else(|| inner.ai.profiles.first())
            .cloned()
            .ok_or_else(|| "No AI profile configured".to_owned())?;
        let foreign = inner.translation.foreign_target_lang.clone();
        let sig = format!("{}|{}|{}", profile.id, profile.model.trim(), foreign);
        let key = vision::cache_key("vlm", &sig, &lang, &image_data_url);
        let cached = inner.photo_cache.get(&key).cloned();
        (profile, foreign, key, cached)
    };
    if let Some(mut hit) = cached {
        hit.cached = true;
        return Ok(hit);
    }
    let res = tauri::async_runtime::spawn_blocking(move || {
        vision::run_photo_translate(&image_data_url, &lang, &foreign_target, &profile)
    })
    .await
    .map_err(|e| format!("Photo translation task failed: {e}"))?;
    if res.status == "ok" {
        if let Ok(mut inner) = lock(&state) {
            if inner.photo_cache.len() >= 24 {
                inner.photo_cache.clear();
            }
            inner.photo_cache.insert(key, res.clone());
        }
    }
    Ok(res)
}

/// Exposes the local OCR result before any translation network request starts.
#[tauri::command]
async fn recognize_photo(image_data_url: String) -> Result<PhotoTranslateResponse, String> {
    tauri::async_runtime::spawn_blocking(move || vision::run_native_ocr(&image_data_url))
        .await
        .map_err(|e| format!("Apple Vision OCR task failed: {e}"))
}

#[tauri::command]
async fn translate_ocr_photo(
    segments: Vec<vision::PhotoSegment>,
    target_lang: String,
    state: tauri::State<'_, AppState>,
) -> Result<PhotoTranslateResponse, String> {
    if segments.is_empty() || segments.len() > 200
        || segments.iter().map(|s| s.source.len()).sum::<usize>() > 128_000
        || segments.iter().any(|s| s.source.len() > 12_000)
    {
        return Err("Invalid OCR text for translation.".to_owned());
    }
    let (settings, app_data_dir, ai_profile) = {
        let inner = lock(&state)?;
        (
            inner.translation.clone(),
            inner.app_data_dir.clone(),
            active_translation_ai_profile(&inner),
        )
    };
    tauri::async_runtime::spawn_blocking(move || {
        vision::translate_native_ocr(
            segments,
            &target_lang,
            &settings,
            &app_data_dir,
            ai_profile.as_ref(),
        )
    })
    .await
    .map_err(|e| format!("Photo translation task failed: {e}"))
}

/// Reads a local image file dropped into Photo Translate over Tauri 2 binary IPC (`ArrayBuffer`).
#[tauri::command]
async fn load_local_photo_bytes(path: String) -> Result<tauri::ipc::Response, String> {
    let file_path = PathBuf::from(path);
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        vision::load_local_photo_bytes(&file_path)
    })
    .await
    .map_err(|e| format!("Load photo task failed: {e}"))??;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Loads and parses a local Markdown / TXT / HTML file into layout-preserving blocks (`PD-02`).
#[tauri::command]
async fn load_text_document(
    path: String,
    target_lang: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<LoadedDocument, String> {
    let (app_data_dir, engine_sig) = {
        let inner = lock(&state)?;
        let ai_profile = active_translation_ai_profile(&inner);
        let sig = doc_translate::engine_signature_for_target(
            &inner.translation,
            ai_profile.as_ref(),
            target_lang.as_deref(),
        );
        (inner.app_data_dir.clone(), sig)
    };
    let file_path = PathBuf::from(path);
    tauri::async_runtime::spawn_blocking(move || {
        doc_translate::load_document_from_path(&file_path, &app_data_dir, &engine_sig)
    })
    .await
    .map_err(|e| format!("Load document task failed: {e}"))?
}

/// Parses document text provided directly by WebView drag-drop / mobile `<input type="file">`.
#[tauri::command]
async fn parse_text_document(
    title: String,
    content: String,
    format: String,
    target_lang: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<LoadedDocument, String> {
    let (app_data_dir, engine_sig) = {
        let inner = lock(&state)?;
        let ai_profile = active_translation_ai_profile(&inner);
        let sig = doc_translate::engine_signature_for_target(
            &inner.translation,
            ai_profile.as_ref(),
            target_lang.as_deref(),
        );
        (inner.app_data_dir.clone(), sig)
    };
    tauri::async_runtime::spawn_blocking(move || {
        let fmt = if matches!(format.as_str(), "markdown" | "txt" | "html") {
            format.as_str()
        } else {
            doc_translate::detect_format(&title)?
        };
        doc_translate::parse_document_content(&title, &content, fmt, &app_data_dir, &engine_sig, None)
    })
    .await
    .map_err(|e| format!("Parse document task failed: {e}"))?
}

/// Translates a single document block sentence-by-sentence with persistent per-document caching.
#[tauri::command]
async fn translate_document_block(
    doc_hash: String,
    block: DocBlock,
    bypass_cache: Option<bool>,
    target_lang: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<BlockTranslateResponse, String> {
    let (settings, app_data_dir, ai_profile) = {
        let inner = lock(&state)?;
        (
            inner.translation.clone(),
            inner.app_data_dir.clone(),
            active_translation_ai_profile(&inner),
        )
    };
    let bypass = bypass_cache.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        doc_translate::translate_doc_block_with_target(
            &doc_hash,
            &block,
            &settings,
            &app_data_dir,
            ai_profile.as_ref(),
            bypass,
            target_lang.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("Translate block task failed: {e}"))
}

#[tauri::command]
fn clear_document_cache(doc_hash: String, state: tauri::State<AppState>) -> Result<(), String> {
    let inner = lock(&state)?;
    doc_translate::clear_doc_cache(&inner.app_data_dir, &doc_hash)
}

/// Phase B: loads a local text-based PDF into memory and serves it via `hyres://localhost/pdf/<hash>`
/// (or `http://hyres.localhost/pdf/<hash>` on Windows/Android) with hydrated disk translation cache.
#[tauri::command]
async fn load_pdf_document(
    path: String,
    target_lang: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<LoadedPdfMeta, String> {
    let (app_data_dir, engine_sig) = {
        let inner = lock(&state)?;
        let ai_profile = active_translation_ai_profile(&inner);
        let sig = doc_translate::engine_signature_for_target(
            &inner.translation,
            ai_profile.as_ref(),
            target_lang.as_deref(),
        );
        (inner.app_data_dir.clone(), sig)
    };
    let file_path = PathBuf::from(path);
    let (meta, bytes) = tauri::async_runtime::spawn_blocking(move || {
        doc_translate::load_pdf_from_path(&file_path, &app_data_dir, &engine_sig)
    })
    .await
    .map_err(|e| format!("Load PDF task failed: {e}"))??;

    let mut inner = lock(&state)?;
    inner.active_pdf = Some((meta.doc_hash.clone(), bytes));
    Ok(meta)
}

/// Returns the active PDF's raw bytes over Tauri 2 binary IPC (`ArrayBuffer`, zero base64/JSON bloat),
/// avoiding custom-URI-scheme limitations inside WKWebView Web Workers.
#[tauri::command]
fn get_active_pdf_bytes(
    doc_hash: String,
    state: tauri::State<AppState>,
) -> Result<tauri::ipc::Response, String> {
    let inner = lock(&state)?;
    if let Some((hash, bytes)) = &inner.active_pdf {
        if hash == &doc_hash {
            return Ok(tauri::ipc::Response::new(bytes.clone()));
        }
    }
    Err("PDF bytes not loaded.".to_owned())
}

/// Hydrates cached translations for a PDF opened directly in WebView (drag-drop / mobile picker).
#[tauri::command]
fn hydrate_pdf_cache(
    doc_hash: String,
    target_lang: Option<String>,
    state: tauri::State<AppState>,
) -> Result<HashMap<String, DocBlockTranslation>, String> {
    let inner = lock(&state)?;
    let ai_profile = active_translation_ai_profile(&inner);
    let sig = doc_translate::engine_signature_for_target(
        &inner.translation,
        ai_profile.as_ref(),
        target_lang.as_deref(),
    );
    Ok(doc_translate::hydrate_cache_for_engine(
        &inner.app_data_dir,
        &doc_hash,
        &sig,
    ))
}

/// Reconstructs clean reading-order structural blocks (1-col / 2-col, hyphen repair, heading detection)
/// from raw positioned `PDF.js` text items for a single page.
#[tauri::command]
fn reconstruct_pdf_page(
    items: Vec<PdfTextItem>,
    page_width: f32,
    page_height: f32,
    page_num: usize,
) -> Vec<DocBlock> {
    doc_translate::reconstruct_pdf_page_blocks(items, page_width, page_height, page_num)
}

#[tauri::command]
fn export_document_bilingual(
    title: String,
    format: String,
    blocks: Vec<DocBlock>,
    translations: HashMap<String, DocBlockTranslation>,
    save_path: Option<String>,
) -> Result<String, String> {
    let content = match format.to_ascii_lowercase().as_str() {
        "html" | "htm" => doc_translate::export_bilingual_html(&title, &blocks, &translations),
        "md" | "markdown" => doc_translate::export_bilingual_markdown(&blocks, &translations),
        other => return Err(format!("Unsupported export format: {other}")),
    };
    if let Some(p) = save_path.filter(|s| !s.trim().is_empty()) {
        doc_translate::write_export_file(std::path::Path::new(&p), &content)?;
        return Ok(p);
    }
    Ok(content)
}

#[tauri::command]
fn share_export_file(filename: String, content: String, mime: String) -> Result<bool, String> {
    mobile_bridge::share_export_file(&filename, &content, &mime)
}

fn load_translation_settings(path: &std::path::Path) -> TranslationSettings {
    let mut settings: TranslationSettings = std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    settings.normalize();
    settings
}

fn relocated_app_data_suffix(path: &Path, app_data_dir: &Path) -> Option<PathBuf> {
    let raw = path.to_string_lossy().replace('\\', "/");
    let container_marker = "/Containers/Data/Application/";
    let (_, after_container_marker) = raw.split_once(container_marker)?;
    let container_id = after_container_marker.split('/').next()?;
    if container_id.is_empty() {
        return None;
    }

    let app_data_name = app_data_dir.file_name()?.to_string_lossy();
    let app_data_marker = format!("/Library/Application Support/{app_data_name}/");
    let app_data_name_marker = format!("/{app_data_name}/");
    let relative = raw
        .rfind(&app_data_marker)
        .map(|index| &raw[index + app_data_marker.len()..])
        .or_else(|| {
            raw.rfind(&app_data_name_marker)
                .map(|index| &raw[index + app_data_name_marker.len()..])
        })
        .or_else(|| {
            let marker = "/dictionaries/";
            raw.rfind(marker)
                .map(|index| &raw[index + 1..])
        })?;
    let relative = PathBuf::from(relative);
    if relative.as_os_str().is_empty()
        || !relative
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
    {
        return None;
    }
    Some(relative)
}

fn resolve_catalog_path(
    stored_path: &Path,
    app_data_dir: &Path,
    pack_id: Option<&str>,
    is_builtin: bool,
) -> PathBuf {
    if stored_path.is_file() {
        return stored_path.to_owned();
    }
    if let Some(relative) = relocated_app_data_suffix(stored_path, app_data_dir) {
        let candidate = app_data_dir.join(relative);
        if candidate.is_file() {
            return candidate;
        }
    }

    let pack_id = pack_id
        .filter(|id| dict_packs::is_valid_pack_id(id))
        .or_else(|| is_builtin.then_some(dict_packs::STARTER_PACK_ID));
    if let Some(pack_id) = pack_id {
        if (is_builtin || pack_id == dict_packs::STARTER_PACK_ID)
            && let Some(filename) = stored_path.file_name()
        {
            let candidate = app_data_dir
                .join("dictionaries")
                .join("packs")
                .join(pack_id)
                .join(filename);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    stored_path.to_owned()
}

fn repair_catalog_paths(catalog: &mut Catalog, app_data_dir: &Path) -> bool {
    let sources: Vec<_> = catalog
        .sources()
        .iter()
        .map(|source| {
            (
                source.id,
                source.mdx.clone(),
                source.mdd.clone(),
                source.pack_id.clone(),
                source.is_builtin,
            )
        })
        .collect();
    let mut repaired = false;
    for (id, mdx, mdd, pack_id, is_builtin) in sources {
        let is_starter = pack_id.as_deref() == Some(dict_packs::STARTER_PACK_ID);
        let may_be_pack = is_builtin || is_starter;
        let repaired_mdx = resolve_catalog_path(
            &mdx,
            app_data_dir,
            pack_id.as_deref(),
            may_be_pack,
        );
        let repaired_mdd = mdd.as_deref().map(|path| {
            resolve_catalog_path(path, app_data_dir, pack_id.as_deref(), may_be_pack)
        });
        if repaired_mdx != mdx || repaired_mdd != mdd {
            catalog.update_source_paths(id, repaired_mdx, repaired_mdd);
            repaired = true;
        }
    }
    repaired
}

#[cfg(test)]
fn build_state(app_data_dir: PathBuf) -> AppState {
    build_state_with_resources(app_data_dir, None)
}

fn build_state_with_resources(app_data_dir: PathBuf, resource_dir: Option<PathBuf>) -> AppState {
    let catalog_path = app_data_dir.join("catalog.json");
    let settings_path = app_data_dir.join("translation.json");
    let ai_settings_path = app_data_dir.join("ai.json");
    let history_path = app_data_dir.join("history.json");
    let clipboard_path = app_data_dir.join("clipboard.json");
    let index_dir = app_data_dir.join("indexes");
    let (mut catalog, load_error) = match Catalog::load(&catalog_path) {
        Ok(c) => (c, None),
        Err(e) => (Catalog::default(), Some(e)),
    };
    if load_error.is_none() {
        let mut catalog_changed = repair_catalog_paths(&mut catalog, &app_data_dir);
        if dict_packs::ensure_starter_dictionary(
            &app_data_dir,
            resource_dir.as_deref(),
            &mut catalog,
        )
        .is_some()
        {
            catalog_changed = true;
        }
        if catalog_changed {
            if let Err(e) = catalog.save(&catalog_path) {
                eprintln!("failed to persist repaired dictionary catalog: {e}");
            }
        }
    }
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
        resource_dir,
        index_dir,
        open,
        resources,
        translation,
        tr_cache: HashMap::new(),
        ai,
        ai_cache: HashMap::new(),
        photo_cache: HashMap::new(),
        active_pdf: None,
        history,
        clipboard,
        popup_pinned: false,
        popup_shown_at: None,
        pending_popup_query: None,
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
    if id_str == "pdf" {
        let Ok(guard) = state.0.lock() else {
            return reply(
                StatusCode::INTERNAL_SERVER_ERROR,
                "text/plain",
                b"state poisoned".to_vec(),
            );
        };
        if let Some((hash, bytes)) = &guard.active_pdf {
            if hash == key {
                return reply(StatusCode::OK, "application/pdf", bytes.clone());
            }
        }
        return reply(StatusCode::NOT_FOUND, "text/plain", b"pdf not loaded".to_vec());
    }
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
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(mobile_bridge::init());

    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_global_shortcut::Builder::new().build());

    let app = builder
        .register_uri_scheme_protocol("hyres", |ctx, req| {
            let state = ctx.app_handle().state::<AppState>();
            serve_resource(&state, req.uri().path())
        })
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            #[cfg(target_os = "android")]
            let res_dir = match dict_packs::materialize_android_bundled_resources(&dir) {
                Ok(path) => Some(path),
                Err(e) => {
                    eprintln!("Android bundled dictionary extraction failed: {e}");
                    None
                }
            };
            #[cfg(not(target_os = "android"))]
            let res_dir = app.path().resource_dir().ok();
            let app_state = build_state_with_resources(dir.clone(), res_dir);
            let inner_arc = Arc::clone(&app_state.0);
            #[cfg(desktop)]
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
                            let (pinned, recently_shown) = state_for_pop
                                .lock()
                                .map(|g| {
                                    let recent = g.popup_shown_at.is_some_and(|t| {
                                        t.elapsed() < std::time::Duration::from_millis(500)
                                    });
                                    (g.popup_pinned, recent)
                                })
                                .unwrap_or((false, false));
                            if !pinned && !recently_shown {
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
            app.manage(PackCancelState(Mutex::new(HashMap::new())));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_sources,
            import_dictionary,
            import_dictionary_files,
            cancel_dictionary_import,
            attach_source_companion,
            rename_source,
            remove_source,
            update_source_controls,
            reorder_sources,
            list_dict_packs,
            refresh_dict_packs_manifest,
            install_dict_pack,
            cancel_dict_pack_install,
            uninstall_dict_pack,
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
            cancel_offline_model_install,
            import_offline_model,
            cancel_offline_model_import,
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
            mark_self_copy,
            get_clipboard_settings,
            set_clipboard_settings,
            get_shortcut_status,
            set_popup_pinned,
            take_pending_popup_query,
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
            translate_photo,
            recognize_photo,
            translate_ocr_photo,
            load_local_photo_bytes,
            load_text_document,
            parse_text_document,
            translate_document_block,
            clear_document_cache,
            load_pdf_document,
            get_active_pdf_bytes,
            hydrate_pdf_cache,
            reconstruct_pdf_page,
            export_document_bilingual,
            share_export_file,
            get_voice_status,
            install_voice_model,
            cancel_voice_model_install,
            import_voice_model,
            cancel_voice_model_import,
            remove_voice_model,
            voice_permission_status,
            request_voice_permission,
            open_android_app_settings,
            voice_start_listening,
            voice_stop_listening,
            voice_release_resources,
            voice_translate_utterance,
            voice_inject_wav_test,
            voice_speak_text,
            voice_stop_speaking,
            search
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app_handle, event| {
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
        if let tauri::RunEvent::Opened { urls } = &event {
            for url in urls {
                if let Some(q) = mobile_bridge::parse_lookup_deep_link(url.as_str()) {
                    mobile_bridge::set_pending_lookup(q.clone());
                    let _ = app_handle.emit("hy-quick-lookup", q);
                    break;
                }
            }
        }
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
        #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android")))]
        let _ = (app_handle, event);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relocation_test_dir(label: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "hy-{label}-{}-{nonce}",
            std::process::id()
        ))
    }

    fn catalog_source(
        mdx: PathBuf,
        mdd: Option<PathBuf>,
        pack_id: Option<&str>,
        is_builtin: bool,
    ) -> catalog::Source {
        catalog::Source {
            id: 0,
            name: "relocation-test".to_owned(),
            alias: None,
            mdx,
            mdd,
            entry_count: 1,
            resource_count: None,
            controls: SourceControls::default(),
            format: catalog::SourceFormat::Mdx,
            pack_id: pack_id.map(str::to_owned),
            license: None,
            attribution_url: None,
            is_builtin,
        }
    }

    #[test]
    fn catalog_paths_rebase_across_ios_container_uuid_changes_and_persist() {
        let root = relocation_test_dir("ios-container-relocation");
        let app_data_dir = root
            .join("Containers/Data/Application/049C9AEE-7090-45FF-9859-27D2F8F9F936")
            .join("Library/Application Support/dev.hy.dictionary");
        let current_pack_dir = app_data_dir
            .join("dictionaries/packs/custom-relocation-pack");
        std::fs::create_dir_all(&current_pack_dir).unwrap();
        let current_mdx = current_pack_dir.join("sample.mdx");
        let current_mdd = current_pack_dir.join("sample.mdd");
        std::fs::write(&current_mdx, b"mdx").unwrap();
        std::fs::write(&current_mdd, b"mdd").unwrap();

        let old_app_data = PathBuf::from(
            "/var/mobile/Containers/Data/Application/EE7AEE87-FA38-408D-A954-3A9822FD509D/Library/Application Support/dev.hy.dictionary",
        );
        let old_mdx = old_app_data
            .join("dictionaries/packs/custom-relocation-pack/sample.mdx");
        let old_mdd = old_app_data
            .join("dictionaries/packs/custom-relocation-pack/sample.mdd");
        let catalog_path = app_data_dir.join("catalog.json");
        let mut catalog = Catalog::default();
        catalog
            .add(catalog_source(old_mdx, Some(old_mdd), None, false))
            .unwrap();
        catalog.save(&catalog_path).unwrap();

        let mut loaded = Catalog::load(&catalog_path).unwrap();
        assert!(repair_catalog_paths(&mut loaded, &app_data_dir));
        let repaired = loaded.sources().first().unwrap();
        assert_eq!(repaired.mdx, current_mdx);
        assert_eq!(repaired.mdd.as_deref(), Some(current_mdd.as_path()));
        assert!(repaired.mdx.is_file());
        assert!(repaired.mdd.as_ref().unwrap().is_file());
        loaded.save(&catalog_path).unwrap();

        let reloaded = Catalog::load(&catalog_path).unwrap();
        let persisted = reloaded.sources().first().unwrap();
        assert_eq!(persisted.mdx, current_mdx);
        assert_eq!(persisted.mdd.as_deref(), Some(current_mdd.as_path()));
        assert!(persisted.mdx.is_file());
        assert!(persisted.mdd.as_ref().unwrap().is_file());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn missing_starter_pack_path_is_reseeded_under_the_current_container() {
        let root = relocation_test_dir("ios-starter-relocation");
        let app_data_dir = root
            .join("Containers/Data/Application/049C9AEE-7090-45FF-9859-27D2F8F9F936")
            .join("Library/Application Support/dev.hy.dictionary");
        let old_mdx = PathBuf::from(
            "/var/mobile/Containers/Data/Application/EE7AEE87-FA38-408D-A954-3A9822FD509D/Library/Application Support/dev.hy.dictionary/dictionaries/packs/hy-starter-en-zh/starter-en-zh.hydict.tsv.gz",
        );
        let catalog_path = app_data_dir.join("catalog.json");
        let mut catalog = Catalog::default();
        catalog.starter_initialized = true;
        let id = catalog
            .add(catalog_source(
                old_mdx,
                None,
                Some(dict_packs::STARTER_PACK_ID),
                true,
            ))
            .unwrap();
        catalog.save(&catalog_path).unwrap();

        let mut loaded = Catalog::load(&catalog_path).unwrap();
        assert!(!repair_catalog_paths(&mut loaded, &app_data_dir));
        assert_eq!(
            dict_packs::ensure_starter_dictionary(&app_data_dir, None, &mut loaded),
            Some(id)
        );
        let repaired = loaded.sources().first().unwrap();
        assert!(repaired.mdx.is_file());
        assert_eq!(
            repaired.mdx,
            app_data_dir
                .join("dictionaries/packs/hy-starter-en-zh/starter-en-zh.hydict.tsv.gz")
        );
        loaded.save(&catalog_path).unwrap();
        let reloaded = Catalog::load(&catalog_path).unwrap();
        assert_eq!(reloaded.sources().first().unwrap().mdx, repaired.mdx);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn missing_external_desktop_dictionary_path_is_left_unchanged() {
        let root = relocation_test_dir("external-dictionary-path");
        std::fs::create_dir_all(&root).unwrap();
        let app_data_dir = root.join("Library/Application Support/dev.hy.dictionary");
        let external_path = PathBuf::from("/Users/alice/MyDicts/oald.mdx");
        let mut catalog = Catalog::default();
        catalog
            .add(catalog_source(external_path.clone(), None, None, false))
            .unwrap();

        assert!(!repair_catalog_paths(&mut catalog, &app_data_dir));
        assert_eq!(catalog.sources().first().unwrap().mdx, external_path);
        assert!(!catalog.sources().first().unwrap().mdx.exists());
        std::fs::remove_dir_all(root).unwrap();
    }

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
            format: catalog::SourceFormat::Mdx,
            pack_id: None,
            license: None,
            attribution_url: None,
            is_builtin: false,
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
            resource_dir: None,
            index_dir: PathBuf::from("unused"),
            open,
            resources: HashMap::new(),
            translation: TranslationSettings::default(),
            tr_cache: HashMap::new(),
            ai: AiConfig::default(),
            ai_cache: HashMap::new(),
            photo_cache: HashMap::new(),
            active_pdf: None,
            history: HistoryStore::default(),
            clipboard: ClipboardSettings::default(),
            popup_pinned: false,
            popup_shown_at: None,
            pending_popup_query: None,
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

    #[test]
    fn fresh_launch_starter_lookup_and_user_priority_ranking() {
        let dir = std::env::temp_dir().join(format!("hy-fresh-starter-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let state = build_state(dir.clone());
        {
            let inner = state.0.lock().unwrap();
            assert_eq!(inner.catalog.sources().len(), 1);
            assert!(inner.catalog.sources()[0].is_builtin);
            assert_eq!(inner.catalog.sources()[0].license.as_deref(), Some("MIT"));

            for word in ["run", "algorithm", "ephemeral"] {
                let res = execute_search(&inner, word);
                assert!(
                    !res.hits.is_empty(),
                    "fresh launch must return structured hit for `{word}`"
                );
                assert_eq!(
                    res.hits[0].structured.status,
                    hy_core::structured::StructuredStatus::Structured
                );
            }
        }

        // Import a user dictionary; it must automatically rank above the built-in starter pack.
        let user_csv = dir.join("UserCustom.csv");
        std::fs::write(
            &user_csv,
            "headword,translation,definition\nrun,用户自定义跑,User custom definition for run\n",
        )
        .unwrap();
        {
            let mut inner = state.0.lock().unwrap();
            import_path(&mut inner, user_csv).unwrap();
            let res = execute_search(&inner, "run");
            assert!(res.hits.len() >= 2);
            assert_eq!(res.hits[0].source_name, "UserCustom");
            assert!(res.hits[1].source_name.contains("Hy-Core"));
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
