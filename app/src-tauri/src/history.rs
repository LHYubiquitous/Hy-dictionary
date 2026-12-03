use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const DEFAULT_MAX_ITEMS: usize = 100;
const MIN_MAX_ITEMS: usize = 10;
const MAX_MAX_ITEMS: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryItem {
    pub query: String,
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub timestamp: u64,
}

fn default_mode() -> String {
    "auto".to_owned()
}

fn default_max_items() -> usize {
    DEFAULT_MAX_ITEMS
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryStore {
    #[serde(default = "default_max_items")]
    pub max_items: usize,
    #[serde(default)]
    pub items: Vec<HistoryItem>,
}

impl Default for HistoryStore {
    fn default() -> Self {
        Self {
            max_items: DEFAULT_MAX_ITEMS,
            items: Vec::new(),
        }
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl HistoryStore {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .map(|mut store| {
                store.max_items = store.max_items.clamp(MIN_MAX_ITEMS, MAX_MAX_ITEMS);
                store.items.truncate(store.max_items);
                store
            })
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }

    pub fn record(&mut self, query: &str, mode: &str) {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return;
        }
        self.items.retain(|it| it.query != trimmed);
        self.items.insert(
            0,
            HistoryItem {
                query: trimmed.to_owned(),
                mode: if mode.is_empty() {
                    "auto".to_owned()
                } else {
                    mode.to_owned()
                },
                timestamp: now_unix(),
            },
        );
        self.items.truncate(self.max_items);
    }

    pub fn set_max_items(&mut self, max_items: usize) {
        self.max_items = max_items.clamp(MIN_MAX_ITEMS, MAX_MAX_ITEMS);
        self.items.truncate(self.max_items);
    }

    pub fn remove(&mut self, query: &str) {
        self.items.retain(|it| it.query != query);
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_dedups_truncates_and_persists() {
        let dir = std::env::temp_dir().join(format!("hy-history-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("history.json");

        let mut store = HistoryStore::default();
        assert_eq!(store.max_items, 100);
        store.set_max_items(10);

        for i in 0..15 {
            store.record(&format!("word-{i}"), "auto");
        }
        assert_eq!(store.items.len(), 10);
        assert_eq!(store.items[0].query, "word-14");
        assert_eq!(store.items[9].query, "word-5");

        // Re-recording an existing item moves it to the top without duplicating.
        store.record("word-8", "word");
        assert_eq!(store.items.len(), 10);
        assert_eq!(store.items[0].query, "word-8");
        assert_eq!(store.items[0].mode, "word");

        store.save(&path).unwrap();
        let reloaded = HistoryStore::load(&path);
        assert_eq!(reloaded.max_items, 10);
        assert_eq!(reloaded.items.len(), 10);
        assert_eq!(reloaded.items[0].query, "word-8");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
