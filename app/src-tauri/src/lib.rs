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
use tauri::Manager;

mod ai;
mod translate;
use ai::{AiSettings, AiSettingsView, AiSupplementResponse};
use translate::{TranslationResult, TranslationSettings};

struct Inner {
    catalog: Catalog,
    catalog_path: PathBuf,
    settings_path: PathBuf,
    ai_settings_path: PathBuf,
    app_data_dir: PathBuf,
    index_dir: PathBuf,
    open: HashMap<u32, Result<Dictionary, String>>,
    resources: HashMap<u32, ResourceStore>,
    translation: TranslationSettings,
    tr_cache: HashMap<String, TranslationResult>,
    ai: AiSettings,
    ai_cache: HashMap<String, AiSupplementResponse>,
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
    if let Some(mdd_path) = mdd {
        if let Ok(store) = ResourceStore::open(&mdd_path) {
            inner.resources.insert(id, store);
        }
    }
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
        let store = source
            .mdd
            .as_ref()
            .and_then(|p| ResourceStore::open(p).ok());
        Ok::<_, String>((source, opened, store))
    })
    .await
    .map_err(|e| format!("import task failed: {e}"))??;

    let mut inner = lock(&state)?;
    let id = inner.catalog.add(source).map_err(|e| describe(&e))?;
    inner.open.insert(id, opened);
    if let Some(s) = store {
        inner.resources.insert(id, s);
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
                        let (rank, dto) = to_dto(s.id, &s.name, h);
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
    if let Some(dir) = inner.settings_path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&inner.settings_path, text).map_err(|e| e.to_string())?;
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
    let (tokens, translation_settings, app_data_dir, cached) = {
        let inner = lock(&state)?;
        let tokens = sentence::tokenize_sentence(&query, |candidate| {
            inner.catalog.ordered_sources().into_iter().any(|s| {
                s.controls.retrieve_enabled
                    && matches!(
                        inner.open.get(&s.id),
                        Some(Ok(d)) if d.lookup(candidate).is_ok_and(|h| h.iter().any(|x| x.match_kind == MatchKind::Exact))
                    )
            })
        });
        let cached = inner.tr_cache.get(query.trim()).cloned();
        (
            tokens,
            inner.translation.clone(),
            inner.app_data_dir.clone(),
            cached,
        )
    };
    let translation = if let Some(hit) = cached {
        hit
    } else {
        let q_clone = query.clone();
        let res = tauri::async_runtime::spawn_blocking(move || {
            translate::translate_sentence(&q_clone, &translation_settings, &app_data_dir)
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
fn get_ai_settings(state: tauri::State<AppState>) -> Result<AiSettingsView, String> {
    let inner = lock(&state)?;
    Ok(AiSettingsView {
        base_url: inner.ai.base_url.clone(),
        model: inner.ai.model.clone(),
        timeout_seconds: inner.ai.timeout_seconds,
        max_tokens: inner.ai.max_tokens,
        has_api_key: ai::read_api_key().is_some(),
    })
}

#[tauri::command]
fn set_ai_settings(
    settings: AiSettings,
    state: tauri::State<AppState>,
) -> Result<AiSettingsView, String> {
    let mut inner = lock(&state)?;
    ai::save_settings(&inner.ai_settings_path, &settings)?;
    inner.ai = settings;
    inner.ai_cache.clear();
    Ok(AiSettingsView {
        base_url: inner.ai.base_url.clone(),
        model: inner.ai.model.clone(),
        timeout_seconds: inner.ai.timeout_seconds,
        max_tokens: inner.ai.max_tokens,
        has_api_key: ai::read_api_key().is_some(),
    })
}

#[tauri::command]
fn save_ai_key(api_key: String, state: tauri::State<AppState>) -> Result<bool, String> {
    ai::save_api_key(&api_key)?;
    if let Ok(mut inner) = lock(&state) {
        inner.ai_cache.clear();
    }
    Ok(true)
}

#[tauri::command]
fn clear_ai_key(state: tauri::State<AppState>) -> Result<bool, String> {
    ai::clear_api_key()?;
    if let Ok(mut inner) = lock(&state) {
        inner.ai_cache.clear();
    }
    Ok(false)
}

#[tauri::command]
async fn test_ai_connection(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let settings = {
        let inner = lock(&state)?;
        inner.ai.clone()
    };
    tauri::async_runtime::spawn_blocking(move || ai::test_connection(&settings))
        .await
        .map_err(|e| format!("test task failed: {e}"))?
}

#[tauri::command]
async fn run_ai_supplement(
    task: String,
    query: String,
    context: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<AiSupplementResponse, String> {
    let cache_key = format!(
        "{}|{}|{}",
        task.trim(),
        query.trim(),
        context.as_deref().unwrap_or("").trim()
    );
    let (settings, cached) = {
        let inner = lock(&state)?;
        (inner.ai.clone(), inner.ai_cache.get(&cache_key).cloned())
    };
    if let Some(mut hit) = cached {
        hit.cached = true;
        return Ok(hit);
    }
    let res = tauri::async_runtime::spawn_blocking(move || {
        ai::run_supplement(&task, &query, context.as_deref(), &settings)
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
    let index_dir = app_data_dir.join("indexes");
    let (catalog, load_error) = match Catalog::load(&catalog_path) {
        Ok(c) => (c, None),
        Err(e) => (Catalog::default(), Some(e)),
    };
    let mut open = HashMap::new();
    let mut resources = HashMap::new();
    for s in catalog.sources() {
        open.insert(s.id, open_source(&index_dir, &s.mdx));
        if let Some(mdd_path) = &s.mdd {
            if let Ok(store) = ResourceStore::open(mdd_path) {
                resources.insert(s.id, store);
            }
        }
    }
    let translation = load_translation_settings(&settings_path);
    let ai = ai::load_settings(&ai_settings_path);
    let mut inner = Inner {
        catalog,
        catalog_path,
        settings_path,
        ai_settings_path,
        app_data_dir,
        index_dir,
        open,
        resources,
        translation,
        tr_cache: HashMap::new(),
        ai,
        ai_cache: HashMap::new(),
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
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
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
            remove_source,
            update_source_controls,
            get_module_visibility,
            set_module_visibility,
            get_translation_settings,
            set_translation_settings,
            get_ai_settings,
            set_ai_settings,
            save_ai_key,
            clear_ai_key,
            test_ai_connection,
            run_ai_supplement,
            analyze_sentence,
            search
        ])
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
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
            app_data_dir: PathBuf::from("unused_dir"),
            index_dir: PathBuf::from("unused"),
            open,
            resources: HashMap::new(),
            translation: TranslationSettings::default(),
            tr_cache: HashMap::new(),
            ai: AiSettings::default(),
            ai_cache: HashMap::new(),
        };
        let res = execute_search(&inner, "run");
        assert!(res.hits.is_empty());
        assert_eq!(res.source_errors, vec!["broken: corrupt".to_owned()]);
    }
}
