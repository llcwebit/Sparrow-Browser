pub mod adblock;
#[cfg(target_os = "windows")]
mod windows_webview;

use adblock::AdBlocker;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("WebView2 initialization failed: {0}")]
    Init(String),
    #[error("WebView2 operation failed: {0}")]
    Operation(String),
}

pub type Result<T> = std::result::Result<T, EngineError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineConfig {
    pub user_data_dir: PathBuf,
    pub gpu_compat_mode: bool,
    pub incognito: bool,
}

impl EngineConfig {
    /// Builds the exact WebView2 command-line arguments required by Section 2.2 of the spec.
    pub fn build_browser_arguments(&self) -> String {
        let mut args = vec![
            "--renderer-process-limit=3",
            "--enable-low-end-device-mode",
            "--disable-background-networking",
            "--disable-component-update",
            "--disable-sync",
            "--disable-default-apps",
            "--disable-extensions",
            "--disable-features=Translate,OptimizationHints,MediaRouter,CalculateNativeWinOcclusion,InterestFeedContentSuggestions",
        ];
        if self.gpu_compat_mode {
            args.push("--disable-gpu-compositing");
        }
        args.join(" ")
    }
}

#[derive(Debug, Clone)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone)]
pub enum EngineEvent {
    TitleChanged { tab_id: String, title: String },
    UrlChanged { tab_id: String, url: String },
    NavigationStarting { tab_id: String, url: String },
    NavigationCompleted { tab_id: String, success: bool },
    Web3RpcMessage { tab_id: String, raw_json: String },
    DownloadStarted { url: String, suggested_path: String, total_bytes: Option<i64> },
    AudibleChanged { tab_id: String, is_audible: bool },
}

pub struct BrowserEngine {
    pub config: EngineConfig,
    pub adblocker: Arc<Mutex<AdBlocker>>,
    pub event_queue: Arc<Mutex<Vec<EngineEvent>>>,
    inject_js: String,
    active_tabs: HashMap<String, TabWebViewHandle>,
    #[cfg(target_os = "windows")]
    win_state: windows_webview::SharedWinState,
}

struct TabWebViewHandle {
    url: String,
    zoom: f64,
    visible: bool,
}

impl BrowserEngine {
    pub fn new(config: EngineConfig) -> Self {
        Self {
            config,
            adblocker: Arc::new(Mutex::new(AdBlocker::default())),
            event_queue: Arc::new(Mutex::new(Vec::new())),
            inject_js: String::new(),
            active_tabs: HashMap::new(),
            #[cfg(target_os = "windows")]
            win_state: Arc::new(Mutex::new(windows_webview::WindowsWebViewState::default())),
        }
    }

    pub fn set_web3_inject_script(&mut self, js: String) {
        self.inject_js = js;
    }

    pub fn set_parent_hwnd(&mut self, hwnd: isize) {
        #[cfg(target_os = "windows")]
        {
            self.win_state.lock().unwrap().parent_hwnd = Some(hwnd);
            let args = self.browser_arguments();
            windows_webview::ensure_environment(
                &self.win_state,
                &self.config.user_data_dir,
                &args,
            );
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = hwnd;
        }
    }

    pub fn tick(&mut self) {
        #[cfg(target_os = "windows")]
        {
            windows_webview::flush_pending(
                &self.win_state,
                &self.event_queue,
                &self.adblocker,
                &self.inject_js,
            );
        }
    }

    pub fn browser_arguments(&self) -> String {
        self.config.build_browser_arguments()
    }

    pub fn drain_events(&mut self) -> Vec<EngineEvent> {
        let mut q = self.event_queue.lock().unwrap();
        std::mem::take(&mut *q)
    }

    pub fn create_or_show_tab(
        &mut self,
        tab_id: &str,
        url: &str,
        bounds: Rect,
        zoom: f64,
        scroll_x: f64,
        scroll_y: f64,
    ) -> Result<()> {
        for (id, handle) in &mut self.active_tabs {
            handle.visible = id == tab_id;
        }
        let existed = self.active_tabs.contains_key(tab_id);
        let url_changed = self
            .active_tabs
            .get(tab_id)
            .map(|h| h.url != url)
            .unwrap_or(true);

        if let Some(handle) = self.active_tabs.get_mut(tab_id) {
            handle.visible = true;
            handle.zoom = zoom;
            handle.url = url.to_string();
        } else {
            self.active_tabs.insert(
                tab_id.to_string(),
                TabWebViewHandle {
                    url: url.to_string(),
                    zoom,
                    visible: true,
                },
            );
        }

        #[cfg(target_os = "windows")]
        {
            windows_webview::create_or_show_tab(
                &self.win_state,
                &self.event_queue,
                &self.adblocker,
                &self.inject_js,
                tab_id,
                url,
                bounds.clone(),
                zoom,
                scroll_x,
                scroll_y,
            );
            if existed && url_changed {
                windows_webview::navigate(&self.win_state, tab_id, url);
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (bounds, scroll_x, scroll_y, existed, url_changed);
        }
        Ok(())
    }

    pub fn navigate(&mut self, tab_id: &str, url: &str) -> Result<()> {
        if let Some(handle) = self.active_tabs.get_mut(tab_id) {
            handle.url = url.to_string();
        }
        #[cfg(target_os = "windows")]
        {
            windows_webview::navigate(&self.win_state, tab_id, url);
        }
        Ok(())
    }

    pub fn update_bounds(&mut self, tab_id: &str, bounds: Rect) {
        #[cfg(target_os = "windows")]
        {
            windows_webview::update_bounds(&self.win_state, tab_id, bounds);
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (tab_id, bounds);
        }
    }

    pub fn hide_all(&mut self) {
        #[cfg(target_os = "windows")]
        {
            windows_webview::hide_all(&self.win_state);
        }
    }

    pub fn go_back(&mut self, tab_id: &str) {
        #[cfg(target_os = "windows")]
        windows_webview::go_back(&self.win_state, tab_id);
        #[cfg(not(target_os = "windows"))]
        let _ = tab_id;
    }

    pub fn go_forward(&mut self, tab_id: &str) {
        #[cfg(target_os = "windows")]
        windows_webview::go_forward(&self.win_state, tab_id);
        #[cfg(not(target_os = "windows"))]
        let _ = tab_id;
    }

    pub fn reload(&mut self, tab_id: &str) {
        #[cfg(target_os = "windows")]
        windows_webview::reload(&self.win_state, tab_id);
        #[cfg(not(target_os = "windows"))]
        let _ = tab_id;
    }

    pub fn destroy_tab_controller(&mut self, tab_id: &str) {
        self.active_tabs.remove(tab_id);
        #[cfg(target_os = "windows")]
        {
            windows_webview::destroy_controller(&self.win_state, tab_id);
        }
    }

    pub fn active_controller_count(&self) -> usize {
        self.active_tabs.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webview2_flags_match_spec() {
        let cfg = EngineConfig {
            user_data_dir: PathBuf::from("./data"),
            gpu_compat_mode: false,
            incognito: false,
        };
        let args = cfg.build_browser_arguments();
        assert!(args.contains("--renderer-process-limit=3"));
        assert!(args.contains("--enable-low-end-device-mode"));
        assert!(args.contains("--disable-background-networking"));
        assert!(!args.contains("--disable-gpu-compositing"));

        let cfg_compat = EngineConfig {
            gpu_compat_mode: true,
            ..cfg
        };
        assert!(cfg_compat.build_browser_arguments().contains("--disable-gpu-compositing"));
    }
}
