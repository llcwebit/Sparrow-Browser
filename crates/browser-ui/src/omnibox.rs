use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchEngine {
    Google,
    DuckDuckGo,
    Bing,
    Brave,
    Startpage,
    Custom(String),
}

impl Default for SearchEngine {
    fn default() -> Self {
        SearchEngine::Google
    }
}

impl SearchEngine {
    pub fn name(&self) -> &str {
        match self {
            SearchEngine::Google => "Google",
            SearchEngine::DuckDuckGo => "DuckDuckGo",
            SearchEngine::Bing => "Bing",
            SearchEngine::Brave => "Brave Search",
            SearchEngine::Startpage => "Startpage",
            SearchEngine::Custom(_) => "Custom",
        }
    }

    pub fn search_url(&self, query: &str) -> String {
        let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
        match self {
            SearchEngine::Google => format!("https://www.google.com/search?q={}", encoded),
            SearchEngine::DuckDuckGo => format!("https://duckduckgo.com/?q={}", encoded),
            SearchEngine::Bing => format!("https://www.bing.com/search?q={}", encoded),
            SearchEngine::Brave => format!("https://search.brave.com/search?q={}", encoded),
            SearchEngine::Startpage => format!("https://www.startpage.com/do/search?q={}", encoded),
            SearchEngine::Custom(tpl) => tpl.replace("%s", &encoded),
        }
    }
}

/// Resolves raw omnibox input into a navigable URL (internal browser://, direct URL, localhost/IP, or search query).
pub fn resolve_omnibox_input(raw: &str, engine: &SearchEngine) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "browser://newtab".to_string();
    }
    if trimmed.starts_with("browser://")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("file://")
    {
        return trimmed.to_string();
    }
    if !trimmed.contains(' ') {
        if trimmed.starts_with("localhost")
            || trimmed.starts_with("127.0.0.1")
            || trimmed.parse::<std::net::IpAddr>().is_ok()
        {
            return format!("http://{}", trimmed);
        }
        if trimmed.contains('.') {
            return format!("https://{}", trimmed);
        }
    }
    engine.search_url(trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omnibox_resolution_handles_urls_localhost_and_search() {
        let eng = SearchEngine::Google;
        assert_eq!(resolve_omnibox_input("browser://settings", &eng), "browser://settings");
        assert_eq!(resolve_omnibox_input("localhost:3000", &eng), "http://localhost:3000");
        assert_eq!(resolve_omnibox_input("uniswap.org", &eng), "https://uniswap.org");
        assert_eq!(
            resolve_omnibox_input("rust webview2 browser", &eng),
            "https://www.google.com/search?q=rust+webview2+browser"
        );
    }
}
