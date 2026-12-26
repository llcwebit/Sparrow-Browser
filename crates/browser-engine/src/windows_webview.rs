use crate::{adblock::AdBlocker, EngineEvent, Rect};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, EventRegistrationToken, ICoreWebView2,
    ICoreWebView2Controller, ICoreWebView2Environment, ICoreWebView2EnvironmentOptions,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
};
use webview2_com::{
    take_pwstr, AddScriptToExecuteOnDocumentCreatedCompletedHandler,
    CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, DocumentTitleChangedEventHandler,
    NavigationCompletedEventHandler, NavigationStartingEventHandler, SourceChangedEventHandler,
    WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
};
use windows::core::{Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{BOOL, HWND, RECT};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

struct PendingTab {
    url: String,
    bounds: Rect,
    zoom: f64,
    scroll_x: f64,
    scroll_y: f64,
    visible: bool,
}

#[derive(Clone)]
pub struct WindowsController {
    pub controller: ICoreWebView2Controller,
    pub webview: ICoreWebView2,
}

pub struct WindowsWebViewState {
    pub parent_hwnd: Option<isize>,
    pub env: Option<ICoreWebView2Environment>,
    pub env_initializing: bool,
    pub controllers: HashMap<String, WindowsController>,
    pub pending_tabs: HashMap<String, PendingTab>,
    pub creating_tabs: HashMap<String, bool>,
    pub active_tab_id: Option<String>,
    pub all_hidden: bool,
}

impl Default for WindowsWebViewState {
    fn default() -> Self {
        Self {
            parent_hwnd: None,
            env: None,
            env_initializing: false,
            controllers: HashMap::new(),
            pending_tabs: HashMap::new(),
            creating_tabs: HashMap::new(),
            active_tab_id: None,
            all_hidden: false,
        }
    }
}

pub type SharedWinState = Arc<Mutex<WindowsWebViewState>>;

pub fn init_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

pub fn ensure_environment(
    state: &SharedWinState,
    user_data_dir: &Path,
    additional_args: &str,
) {
    {
        let mut st = state.lock().unwrap();
        if st.env.is_some() || st.env_initializing {
            return;
        }
        st.env_initializing = true;
    }

    init_com();
    let _ = std::fs::create_dir_all(user_data_dir);
    let user_data_h = HSTRING::from(user_data_dir.to_string_lossy().as_ref());

    let opts = CoreWebView2EnvironmentOptions::default();
    unsafe {
        opts.set_additional_browser_arguments(additional_args.to_string());
    }
    let opts_iface: ICoreWebView2EnvironmentOptions = opts.into();

    let state_cb = Arc::clone(state);
    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
        move |res, env_opt| {
            if res.is_ok() {
                if let Some(env) = env_opt {
                    let mut st = state_cb.lock().unwrap();
                    st.env = Some(env);
                    st.env_initializing = false;
                }
            } else {
                let mut st = state_cb.lock().unwrap();
                st.env_initializing = false;
                tracing::error!("CreateCoreWebView2EnvironmentWithOptions failed: {:?}", res);
            }
            Ok(())
        },
    ));

    unsafe {
        let res = CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            PCWSTR(user_data_h.as_ptr()),
            &opts_iface,
            &handler,
        );
        if let Err(e) = res {
            tracing::error!("CreateCoreWebView2EnvironmentWithOptions call failed: {:?}", e);
            state.lock().unwrap().env_initializing = false;
        }
    }
}

pub fn create_or_show_tab(
    state: &SharedWinState,
    event_queue: &Arc<Mutex<Vec<EngineEvent>>>,
    adblocker: &Arc<Mutex<AdBlocker>>,
    inject_js: &str,
    tab_id: &str,
    url: &str,
    bounds: Rect,
    zoom: f64,
    scroll_x: f64,
    scroll_y: f64,
) {
    let mut need_create = false;
    let mut env_opt = None;
    let mut hwnd_opt = None;

    {
        let mut st = state.lock().unwrap();
        st.active_tab_id = Some(tab_id.to_string());
        st.all_hidden = false;

        // Hide other controllers
        for (id, ctrl) in &st.controllers {
            let visible = id == tab_id;
            unsafe {
                let _ = ctrl.controller.SetIsVisible(BOOL(visible as i32));
                if visible {
                    let _ = ctrl.controller.SetBounds(to_rect(&bounds));
                    let _ = ctrl.controller.SetZoomFactor(zoom);
                }
            }
        }

        if st.controllers.contains_key(tab_id) {
            return;
        }

        st.pending_tabs.insert(
            tab_id.to_string(),
            PendingTab {
                url: url.to_string(),
                bounds: bounds.clone(),
                zoom,
                scroll_x,
                scroll_y,
                visible: true,
            },
        );

        if !st.creating_tabs.get(tab_id).copied().unwrap_or(false) {
            if let (Some(env), Some(hwnd)) = (st.env.clone(), st.parent_hwnd) {
                st.creating_tabs.insert(tab_id.to_string(), true);
                env_opt = Some(env);
                hwnd_opt = Some(hwnd);
                need_create = true;
            }
        }
    }

    if need_create {
        if let (Some(env), Some(hwnd)) = (env_opt, hwnd_opt) {
            spawn_controller(
                state,
                event_queue,
                adblocker,
                inject_js,
                &env,
                hwnd,
                tab_id,
            );
        }
    }
}

/// Flushes any pending tabs once the WebView2 environment finishes initializing.
pub fn flush_pending(
    state: &SharedWinState,
    event_queue: &Arc<Mutex<Vec<EngineEvent>>>,
    adblocker: &Arc<Mutex<AdBlocker>>,
    inject_js: &str,
) {
    let to_create: Vec<(ICoreWebView2Environment, isize, String)> = {
        let mut st = state.lock().unwrap();
        let (Some(env), Some(hwnd)) = (st.env.clone(), st.parent_hwnd) else {
            return;
        };
        let keys: Vec<String> = st
            .pending_tabs
            .keys()
            .filter(|k| !st.controllers.contains_key(*k) && !st.creating_tabs.get(*k).copied().unwrap_or(false))
            .cloned()
            .collect();
        let mut out = Vec::new();
        for k in keys {
            st.creating_tabs.insert(k.clone(), true);
            out.push((env.clone(), hwnd, k));
        }
        out
    };

    for (env, hwnd, tab_id) in to_create {
        spawn_controller(
            state,
            event_queue,
            adblocker,
            inject_js,
            &env,
            hwnd,
            &tab_id,
        );
    }
}

fn spawn_controller(
    state: &SharedWinState,
    event_queue: &Arc<Mutex<Vec<EngineEvent>>>,
    adblocker: &Arc<Mutex<AdBlocker>>,
    inject_js: &str,
    env: &ICoreWebView2Environment,
    hwnd: isize,
    tab_id: &str,
) {
    let state_cb = Arc::clone(state);
    let eq_cb = Arc::clone(event_queue);
    let ad_cb = Arc::clone(adblocker);
    let env_cb = env.clone();
    let tab_id_owned = tab_id.to_string();
    let inject_js_owned = inject_js.to_string();

    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
        move |res, ctrl_opt| {
            let mut st = state_cb.lock().unwrap();
            st.creating_tabs.remove(&tab_id_owned);

            if res.is_err() {
                tracing::error!("CreateCoreWebView2Controller failed: {:?}", res);
                return Ok(());
            }
            let Some(controller) = ctrl_opt else {
                return Ok(());
            };
            let Ok(webview) = (unsafe { controller.CoreWebView2() }) else {
                return Ok(());
            };

            let pending = st.pending_tabs.remove(&tab_id_owned);
            let is_active = st.active_tab_id.as_deref() == Some(tab_id_owned.as_str()) && !st.all_hidden;

            if let Some(ref p) = pending {
                unsafe {
                    let _ = controller.SetBounds(to_rect(&p.bounds));
                    let _ = controller.SetZoomFactor(p.zoom);
                    let _ = controller.SetIsVisible(BOOL((is_active && p.visible) as i32));
                }
            } else {
                unsafe {
                    let _ = controller.SetIsVisible(BOOL(is_active as i32));
                }
            }

            // Inject EIP-1193 / EIP-6963 Web3 bridge
            if !inject_js_owned.is_empty() {
                let js_h = HSTRING::from(inject_js_owned.as_str());
                let script_cb = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(
                    Box::new(|_, _| Ok(())),
                );
                unsafe {
                    let _ = webview.AddScriptToExecuteOnDocumentCreated(PCWSTR(js_h.as_ptr()), &script_cb);
                }
            }

            // DocumentTitleChanged
            {
                let eq = Arc::clone(&eq_cb);
                let tid = tab_id_owned.clone();
                let mut token = EventRegistrationToken::default();
                let h = DocumentTitleChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(wv) = sender {
                        let mut pw = PWSTR::null();
                        unsafe {
                            if wv.DocumentTitle(&mut pw).is_ok() {
                                let title = take_pwstr(pw);
                                eq.lock().unwrap().push(EngineEvent::TitleChanged {
                                    tab_id: tid.clone(),
                                    title,
                                });
                            }
                        }
                    }
                    Ok(())
                }));
                unsafe {
                    let _ = webview.add_DocumentTitleChanged(&h, &mut token);
                }
            }

            // SourceChanged (URL updated)
            {
                let eq = Arc::clone(&eq_cb);
                let tid = tab_id_owned.clone();
                let mut token = EventRegistrationToken::default();
                let h = SourceChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(wv) = sender {
                        let mut pw = PWSTR::null();
                        unsafe {
                            if wv.Source(&mut pw).is_ok() {
                                let url = take_pwstr(pw);
                                eq.lock().unwrap().push(EngineEvent::UrlChanged {
                                    tab_id: tid.clone(),
                                    url,
                                });
                            }
                        }
                    }
                    Ok(())
                }));
                unsafe {
                    let _ = webview.add_SourceChanged(&h, &mut token);
                }
            }

            // NavigationStarting
            {
                let eq = Arc::clone(&eq_cb);
                let tid = tab_id_owned.clone();
                let mut token = EventRegistrationToken::default();
                let h = NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(a) = args {
                        let mut pw = PWSTR::null();
                        unsafe {
                            if a.Uri(&mut pw).is_ok() {
                                let url = take_pwstr(pw);
                                eq.lock().unwrap().push(EngineEvent::NavigationStarting {
                                    tab_id: tid.clone(),
                                    url,
                                });
                            }
                        }
                    }
                    Ok(())
                }));
                unsafe {
                    let _ = webview.add_NavigationStarting(&h, &mut token);
                }
            }

            // NavigationCompleted + scroll restoration
            {
                let eq = Arc::clone(&eq_cb);
                let tid = tab_id_owned.clone();
                let sx = pending.as_ref().map(|p| p.scroll_x).unwrap_or(0.0);
                let sy = pending.as_ref().map(|p| p.scroll_y).unwrap_or(0.0);
                let mut token = EventRegistrationToken::default();
                let h = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                    let success = args
                        .map(|a| {
                            let mut ok = BOOL(0);
                            unsafe {
                                let _ = a.IsSuccess(&mut ok);
                            }
                            ok.as_bool()
                        })
                        .unwrap_or(true);
                    eq.lock().unwrap().push(EngineEvent::NavigationCompleted {
                        tab_id: tid.clone(),
                        success,
                    });
                    if success && (sx > 0.0 || sy > 0.0) {
                        if let Some(wv) = sender {
                            let js = HSTRING::from(format!("window.scrollTo({}, {});", sx, sy));
                            unsafe {
                                let _ = wv.ExecuteScript(PCWSTR(js.as_ptr()), None);
                            }
                        }
                    }
                    Ok(())
                }));
                unsafe {
                    let _ = webview.add_NavigationCompleted(&h, &mut token);
                }
            }

            // WebMessageReceived (Web3 JSON-RPC IPC)
            {
                let eq = Arc::clone(&eq_cb);
                let tid = tab_id_owned.clone();
                let mut token = EventRegistrationToken::default();
                let h = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                    if let Some(a) = args {
                        let mut pw = PWSTR::null();
                        unsafe {
                            if a.TryGetWebMessageAsString(&mut pw).is_ok() {
                                let raw_json = take_pwstr(pw);
                                eq.lock().unwrap().push(EngineEvent::Web3RpcMessage {
                                    tab_id: tid.clone(),
                                    raw_json,
                                });
                            }
                        }
                    }
                    Ok(())
                }));
                unsafe {
                    let _ = webview.add_WebMessageReceived(&h, &mut token);
                }
            }

            // WebResourceRequested (Aho-Corasick AdBlocker)
            {
                let filter_h = HSTRING::from("*");
                unsafe {
                    let _ = webview.AddWebResourceRequestedFilter(
                        PCWSTR(filter_h.as_ptr()),
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                    );
                }
                let ad = Arc::clone(&ad_cb);
                let env_for_resp = env_cb.clone();
                let mut token = EventRegistrationToken::default();
                let h = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(a) = args {
                        unsafe {
                            if let Ok(req) = a.Request() {
                                let mut pw = PWSTR::null();
                                if req.Uri(&mut pw).is_ok() {
                                    let uri = take_pwstr(pw);
                                    if ad.lock().unwrap().should_block(&uri) {
                                        let reason = HSTRING::from("Blocked by Sparrow AdBlock");
                                        let headers = HSTRING::from("Content-Type: text/plain");
                                        if let Ok(resp) = env_for_resp.CreateWebResourceResponse(
                                            None,
                                            403,
                                            PCWSTR(reason.as_ptr()),
                                            PCWSTR(headers.as_ptr()),
                                        ) {
                                            let _ = a.SetResponse(&resp);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Ok(())
                }));
                unsafe {
                    let _ = webview.add_WebResourceRequested(&h, &mut token);
                }
            }

            if let Some(p) = pending {
                let url_h = HSTRING::from(p.url.as_str());
                unsafe {
                    let _ = webview.Navigate(PCWSTR(url_h.as_ptr()));
                }
            }

            st.controllers.insert(
                tab_id_owned,
                WindowsController {
                    controller,
                    webview,
                },
            );
            Ok(())
        },
    ));

    unsafe {
        let _ = env.CreateCoreWebView2Controller(HWND(hwnd as *mut _), &handler);
    }
}

pub fn navigate(state: &SharedWinState, tab_id: &str, url: &str) {
    let mut st = state.lock().unwrap();
    if let Some(ctrl) = st.controllers.get(tab_id) {
        let url_h = HSTRING::from(url);
        unsafe {
            let _ = ctrl.webview.Navigate(PCWSTR(url_h.as_ptr()));
        }
    } else if let Some(p) = st.pending_tabs.get_mut(tab_id) {
        p.url = url.to_string();
    }
}

pub fn hide_all(state: &SharedWinState) {
    let mut st = state.lock().unwrap();
    st.all_hidden = true;
    for ctrl in st.controllers.values() {
        unsafe {
            let _ = ctrl.controller.SetIsVisible(BOOL(0));
        }
    }
}

pub fn update_bounds(state: &SharedWinState, tab_id: &str, bounds: Rect) {
    let mut st = state.lock().unwrap();
    st.all_hidden = false;
    if let Some(ctrl) = st.controllers.get(tab_id) {
        unsafe {
            let _ = ctrl.controller.SetBounds(to_rect(&bounds));
            let _ = ctrl.controller.SetIsVisible(BOOL(1));
        }
    }
    if let Some(p) = st.pending_tabs.get_mut(tab_id) {
        p.bounds = bounds;
    }
}

pub fn go_back(state: &SharedWinState, tab_id: &str) {
    let st = state.lock().unwrap();
    if let Some(ctrl) = st.controllers.get(tab_id) {
        unsafe {
            let _ = ctrl.webview.GoBack();
        }
    }
}

pub fn go_forward(state: &SharedWinState, tab_id: &str) {
    let st = state.lock().unwrap();
    if let Some(ctrl) = st.controllers.get(tab_id) {
        unsafe {
            let _ = ctrl.webview.GoForward();
        }
    }
}

pub fn reload(state: &SharedWinState, tab_id: &str) {
    let st = state.lock().unwrap();
    if let Some(ctrl) = st.controllers.get(tab_id) {
        unsafe {
            let _ = ctrl.webview.Reload();
        }
    }
}

pub fn destroy_controller(state: &SharedWinState, tab_id: &str) {
    let mut st = state.lock().unwrap();
    st.pending_tabs.remove(tab_id);
    st.creating_tabs.remove(tab_id);
    if let Some(ctrl) = st.controllers.remove(tab_id) {
        unsafe {
            let _ = ctrl.controller.Close();
        }
    }
}

fn to_rect(r: &Rect) -> RECT {
    RECT {
        left: r.x,
        top: r.y,
        right: r.x + r.width.max(1),
        bottom: r.y + r.height.max(1),
    }
}
