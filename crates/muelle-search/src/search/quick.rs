//! A per-popup, local-only subset of the search worker. We only launch an
//! entry that Windows enumerated or that ships in the settings catalogue.
//! In particular user text never becomes a command, path or URL.
use super::{Entry, History, Kind, PreparedQuery, TopK, calc, match_score, rank};
use crate::{index, shell, strings};

#[derive(Debug, PartialEq)]
pub struct QuickIndex {
    entries: Vec<Entry>,
    pub apps_unavailable: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickMatch {
    pub name: String,
    pub is_app: bool,
    target: String,
}
impl QuickMatch {
    pub fn open(self) {
        shell::open(self.target);
    }
}
impl QuickIndex {
    /// Called on an apartment-initialised worker. No file index, history,
    /// clipboard access, online search, or global hotkey is needed.
    pub fn read() -> Self {
        let config = muelle_config::load(&muelle_config::default_path())
            .ok()
            .flatten()
            .unwrap_or_default();
        let mut entries = Vec::new();
        let mut apps_unavailable = false;
        if config.search.show_apps {
            match index::apps() {
                Ok(apps) => entries = apps,
                Err(_) => apps_unavailable = true,
            }
        }
        if config.search.show_system_settings {
            entries.extend(
                index::settings(strings::for_language(config.language))
                    .into_iter()
                    .filter(|e| e.target != index::OWN_SETTINGS),
            );
        }
        Self {
            entries,
            apps_unavailable,
        }
    }
    pub fn matches(&self, text: &str) -> Vec<QuickMatch> {
        let query = text.trim().to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        let history = History::default();
        let prepared = PreparedQuery::new(&query, &history);
        let mut best = TopK::new(7);
        for item in &self.entries {
            if let Some(score) = match_score(&prepared, item) {
                best.push(rank(&prepared, item, &history, score), item);
            }
        }
        best.items
            .into_iter()
            .map(|(_, e)| QuickMatch {
                name: e.name.clone(),
                target: e.target.clone(),
                is_app: e.kind == Kind::App,
            })
            .collect()
    }
    pub fn calculate(text: &str) -> Option<String> {
        calc::evaluate(text).map(calc::format)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_enumerated_apps_and_settings_can_be_opened() {
        let index = QuickIndex {
            entries: vec![
                Entry::new(Kind::App, "Visual Studio Code", "shell:AppsFolder\\1"),
                Entry::new(Kind::Setting, "显示器", "ms-settings:display"),
            ],
            apps_unavailable: false,
        };
        assert!(index.matches("vsc")[0].is_app);
        assert_eq!(index.matches("显示")[0].target, "ms-settings:display");
        assert!(index.matches("https://example.invalid/").is_empty());
        assert!(index.matches("  ").is_empty());
        assert_eq!(QuickIndex::calculate("3 * (5 + 6)").as_deref(), Some("33"));
    }
}
