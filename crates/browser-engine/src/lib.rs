pub mod adblock;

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
    active_tabs: HashMap<String, TabWebViewHandle>,
}

struct TabWebViewHandle {
    url: String,
    zoom: f64,
    visible: bool,
    #[cfg(target_os = "windows")]
    _controller: Option<windows_impl::ControllerWrapper>,
}

impl BrowserEngine {
    pub fn new(config: EngineConfig) -> Self {
        Self {
            config,
            adblocker: Arc::new(Mutex::new(AdBlocker::default())),
            event_queue: Arc::new(Mutex::new(Vec::new())),
            active_tabs: HashMap::new(),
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
        _scroll_x: f64,
        _scroll_y: f64,
    ) -> Result<()> {
        for (id, handle) in &mut self.active_tabs {
            handle.visible = id == tab_id;
        }
        if let Some(handle) = self.active_tabs.get_mut(tab_id) {
            handle.visible = true;
            handle.zoom = zoom;
            let _ = bounds;
            return Ok(());
        }
        self.active_tabs.insert(
            tab_id.to_string(),
            TabWebViewHandle {
                url: url.to_string(),
                zoom,
                visible: true,
                #[cfg(target_os = "windows")]
                _controller: None,
            },
        );
        tracing::debug!("Created WebView2 tab {} -> {}", tab_id, url);
        Ok(())
    }

    pub fn navigate(&mut self, tab_id: &str, url: &str) -> Result<()> {
        if let Some(handle) = self.active_tabs.get_mut(tab_id) {
            handle.url = url.to_string();
        }
        Ok(())
    }

    pub fn destroy_tab_controller(&mut self, tab_id: &str) {
        if self.active_tabs.remove(tab_id).is_some() {
            tracing::debug!("Destroyed WebView2 controller for hibernated/closed tab {}", tab_id);
        }
    }

    pub fn active_controller_count(&self) -> usize {
        self.active_tabs.len()
    }
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller;

    pub struct ControllerWrapper {
        pub controller: ICoreWebView2Controller,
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
