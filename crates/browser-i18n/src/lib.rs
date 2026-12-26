use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use thiserror::Error;

const EMBEDDED_UK: &str = include_str!("../../../locales/uk.json");
const EMBEDDED_RU: &str = include_str!("../../../locales/ru.json");
const EMBEDDED_EN: &str = include_str!("../../../locales/en.json");

#[derive(Debug, Error)]
pub enum I18nError {
    #[error("Failed to parse locale JSON: {0}")]
    Parse(#[from] serde_json::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Uk,
    Ru,
    En,
}

impl Language {
    pub fn code(self) -> &'static str {
        match self {
            Language::Uk => "uk",
            Language::Ru => "ru",
            Language::En => "en",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Language::Uk => "Українська",
            Language::Ru => "Русский",
            Language::En => "English",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code.trim().to_lowercase().as_str() {
            "uk" | "ua" => Some(Language::Uk),
            "ru" => Some(Language::Ru),
            "en" => Some(Language::En),
            _ => None,
        }
    }

    pub fn all() -> &'static [Language] {
        &[Language::Uk, Language::Ru, Language::En]
    }
}

#[derive(Debug, Clone)]
pub struct I18nManager {
    current: Language,
    bundles: HashMap<Language, HashMap<String, String>>,
}

impl Default for I18nManager {
    fn default() -> Self {
        Self::new(Language::Uk)
    }
}

impl I18nManager {
    pub fn new(default_lang: Language) -> Self {
        let mut bundles = HashMap::new();
        bundles.insert(Language::Uk, Self::parse_embedded(EMBEDDED_UK));
        bundles.insert(Language::Ru, Self::parse_embedded(EMBEDDED_RU));
        bundles.insert(Language::En, Self::parse_embedded(EMBEDDED_EN));

        Self {
            current: default_lang,
            bundles,
        }
    }

    pub fn load_external_locales(&mut self, locales_dir: &Path) -> Result<(), I18nError> {
        for &lang in Language::all() {
            let file_path = locales_dir.join(format!("{}.json", lang.code()));
            if file_path.exists() {
                let raw = std::fs::read_to_string(&file_path)?;
                let parsed: HashMap<String, String> = serde_json::from_str(&raw)?;
                if let Some(bundle) = self.bundles.get_mut(&lang) {
                    bundle.extend(parsed);
                }
            }
        }
        Ok(())
    }

    fn parse_embedded(raw: &str) -> HashMap<String, String> {
        serde_json::from_str(raw).unwrap_or_default()
    }

    pub fn language(&self) -> Language {
        self.current
    }

    /// Switches the active UI language immediately without requiring restart.
    pub fn set_language(&mut self, lang: Language) {
        self.current = lang;
    }

    /// Translates a key in the active language, falling back to English, then the key itself.
    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        if let Some(bundle) = self.bundles.get(&self.current) {
            if let Some(val) = bundle.get(key) {
                return val.as_str();
            }
        }
        if let Some(en) = self.bundles.get(&Language::En) {
            if let Some(val) = en.get(key) {
                return val.as_str();
            }
        }
        key
    }

    pub fn keys_for(&self, lang: Language) -> Vec<String> {
        let mut keys: Vec<String> = self
            .bundles
            .get(&lang)
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();
        keys.sort();
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_language_is_ukrainian() {
        let mgr = I18nManager::default();
        assert_eq!(mgr.language(), Language::Uk);
        assert_eq!(mgr.t("tabs.new_tab"), "Нова вкладка");
    }

    #[test]
    fn instant_language_switching() {
        let mut mgr = I18nManager::default();
        assert_eq!(mgr.t("settings.title"), "Налаштування");
        mgr.set_language(Language::Ru);
        assert_eq!(mgr.t("settings.title"), "Настройки");
        mgr.set_language(Language::En);
        assert_eq!(mgr.t("settings.title"), "Settings");
    }

    #[test]
    fn all_locales_have_matching_keys() {
        let mgr = I18nManager::default();
        let uk = mgr.keys_for(Language::Uk);
        let ru = mgr.keys_for(Language::Ru);
        let en = mgr.keys_for(Language::En);
        assert!(!uk.is_empty());
        assert_eq!(uk, ru, "uk.json and ru.json keys mismatch");
        assert_eq!(uk, en, "uk.json and en.json keys mismatch");
    }
}
