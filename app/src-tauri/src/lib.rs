use hy_core::{Dictionary, Hit, LookupError, RedirectStatus};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;

struct AppState {
    // P1-02 replaces this dev-only source (HY_DICT_DIR) with an import catalog.
    dictionary: Mutex<Result<Dictionary, String>>,
}

#[derive(Serialize)]
struct HitDto {
    headword: String,
    raw: String,
    redirect: &'static str,
    redirected_from: Option<String>,
}

#[derive(Serialize)]
struct SearchResponse {
    hits: Vec<HitDto>,
}

fn to_dto(hit: Hit) -> HitDto {
    let (redirect, redirected_from) = match hit.redirect {
        RedirectStatus::None => ("none", None),
        RedirectStatus::Followed { from } => ("followed", Some(from)),
        RedirectStatus::Missing => ("missing", None),
        RedirectStatus::Cycle => ("cycle", None),
        RedirectStatus::DepthExceeded => ("depth_exceeded", None),
        RedirectStatus::Malformed => ("malformed", None),
    };
    HitDto {
        headword: hit.headword,
        raw: hit.raw,
        redirect,
        redirected_from,
    }
}

fn open_dev_dictionary() -> Result<Dictionary, String> {
    let dir = std::env::var_os("HY_DICT_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| "no dictionary configured (set HY_DICT_DIR for development)".to_owned())?;
    let mdx = std::fs::read_dir(&dir)
        .map_err(|e| format!("cannot read dictionary directory: {e}"))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .find(|p| {
            p.extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("mdx"))
        })
        .ok_or_else(|| "no .mdx file found in dictionary directory".to_owned())?;
    Dictionary::open(&mdx).map_err(|e| e.to_string())
}

#[tauri::command]
fn dictionary_status(state: tauri::State<AppState>) -> Result<u64, String> {
    match &*state.dictionary.lock().map_err(|_| "state poisoned")? {
        Ok(d) => Ok(d.entry_count()),
        Err(e) => Err(e.clone()),
    }
}

#[tauri::command]
fn search(query: String, state: tauri::State<AppState>) -> Result<SearchResponse, String> {
    let guard = state.dictionary.lock().map_err(|_| "state poisoned".to_owned())?;
    let dictionary = guard.as_ref().map_err(|e| e.clone())?;
    match dictionary.lookup(&query) {
        Ok(hits) => Ok(SearchResponse {
            hits: hits.into_iter().map(to_dto).collect(),
        }),
        Err(LookupError::EmptyQuery) => Ok(SearchResponse { hits: Vec::new() }),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState {
            dictionary: Mutex::new(open_dev_dictionary()),
        })
        .invoke_handler(tauri::generate_handler![dictionary_status, search])
        .run(tauri::generate_context!())
        .expect("error while building tauri application");
}
