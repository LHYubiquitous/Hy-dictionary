use hy_core::catalog::{self, Catalog, ImportError};
use hy_core::{Dictionary, Hit, LookupError, MatchKind, RedirectStatus};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::Manager;

struct Inner {
    catalog: Catalog,
    catalog_path: PathBuf,
    index_dir: PathBuf,
    open: HashMap<u32, Result<Dictionary, String>>,
}

struct AppState(Mutex<Inner>);

#[derive(Serialize)]
struct HitDto {
    source_id: u32,
    source_name: String,
    headword: String,
    raw: String,
    redirect: &'static str,
    redirected_from: Option<String>,
    match_kind: &'static str,
    matched_via: Option<String>,
}

#[derive(Serialize)]
struct SearchResponse {
    hits: Vec<HitDto>,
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
    (
        rank,
        HitDto {
            source_id,
            source_name: source_name.to_owned(),
            headword: hit.headword,
            raw: hit.raw,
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
        .sources()
        .iter()
        .map(|s| SourceDto {
            id: s.id,
            name: s.name.clone(),
            entry_count: s.entry_count,
            has_mdd: s.mdd.is_some(),
            resource_count: s.resource_count,
            error: inner.open.get(&s.id).and_then(|r| r.as_ref().err().cloned()),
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
    let id = inner.catalog.add(source).map_err(|e| describe(&e))?;
    let opened = open_source(&inner.index_dir, &mdx);
    inner.open.insert(id, opened);
    inner.catalog.save(&inner.catalog_path)
}

#[tauri::command]
fn list_sources(state: tauri::State<AppState>) -> Result<Vec<SourceDto>, String> {
    let inner = lock(&state)?;
    Ok(sources_dto(&inner))
}

#[tauri::command]
fn import_dictionary(path: String, state: tauri::State<AppState>) -> Result<Vec<SourceDto>, String> {
    let mut inner = lock(&state)?;
    import_path(&mut inner, PathBuf::from(path))?;
    Ok(sources_dto(&inner))
}

#[tauri::command]
fn remove_source(id: u32, state: tauri::State<AppState>) -> Result<Vec<SourceDto>, String> {
    let mut inner = lock(&state)?;
    inner.catalog.remove(id);
    inner.open.remove(&id);
    inner.catalog.save(&inner.catalog_path)?;
    Ok(sources_dto(&inner))
}

#[tauri::command]
fn search(query: String, state: tauri::State<AppState>) -> Result<SearchResponse, String> {
    let inner = lock(&state)?;
    let mut ranked: Vec<(u8, HitDto)> = Vec::new();
    let mut source_errors = Vec::new();
    for s in inner.catalog.sources() {
        match inner.open.get(&s.id) {
            Some(Ok(d)) => match d.lookup(&query) {
                Ok(found) => ranked.extend(found.into_iter().map(|h| to_dto(s.id, &s.name, h))),
                Err(LookupError::EmptyQuery) => {
                    return Ok(SearchResponse {
                        hits: Vec::new(),
                        source_errors,
                    });
                }
                Err(e) => source_errors.push(format!("{}: {e}", s.name)),
            },
            Some(Err(e)) => source_errors.push(format!("{}: {e}", s.name)),
            None => source_errors.push(format!("{}: not opened", s.name)),
        }
    }
    ranked.sort_by_key(|(rank, _)| *rank);
    let hits = ranked.into_iter().map(|(_, dto)| dto).collect();
    Ok(SearchResponse { hits, source_errors })
}

fn build_state(catalog_path: PathBuf, index_dir: PathBuf) -> AppState {
    let (catalog, load_error) = match Catalog::load(&catalog_path) {
        Ok(c) => (c, None),
        Err(e) => (Catalog::default(), Some(e)),
    };
    let mut open = HashMap::new();
    for s in catalog.sources() {
        open.insert(s.id, open_source(&index_dir, &s.mdx));
    }
    let mut inner = Inner {
        catalog,
        catalog_path,
        index_dir,
        open,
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            app.manage(build_state(dir.join("catalog.json"), dir.join("indexes")));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_sources,
            import_dictionary,
            remove_source,
            search
        ])
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}
