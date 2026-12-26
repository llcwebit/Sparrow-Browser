pub mod omnibox;

use browser_engine::{BrowserEngine, EngineConfig, Rect};
use browser_i18n::{I18nManager, Language};
use browser_storage::models::{HistoryClearRange, OmniboxSuggestion};
use browser_storage::StorageManager;
use browser_tabs::{GroupColor, TabLifecycle, TabManager};
use browser_updater::UpdateManifest;
use browser_web3::{PendingWeb3Request, Web3WalletManager};
use eframe::egui;
use omnibox::{resolve_omnibox_input, SearchEngine};
use uuid::Uuid;

pub struct SparrowApp {
    pub i18n: I18nManager,
    pub storage: StorageManager,
    pub tabs: TabManager,
    pub engine: BrowserEngine,
    pub web3: Web3WalletManager,
    pub search_engine: SearchEngine,
    pub custom_search_template: String,
    pub omnibox_text: String,
    pub omnibox_suggestions: Vec<OmniboxSuggestion>,
    pub show_bookmarks_bar: bool,
    pub show_find_bar: bool,
    pub find_query: String,
    pub show_menu: bool,
    pub show_downloads_popover: bool,
    pub show_onboarding: bool,
    pub gpu_compat_mode: bool,
    pub incognito: bool,
    pub history_search: String,
    pub wallet_password_input: String,
    pub wallet_mnemonic_input: String,
    pub pending_web3_request: Option<PendingWeb3Request>,
    pub available_update: Option<UpdateManifest>,
    pub update_status_msg: Option<String>,
}

impl SparrowApp {
    pub fn new(storage: StorageManager, incognito: bool) -> Self {
        let lang = storage
            .get_setting("language")
            .ok()
            .flatten()
            .and_then(|c| Language::from_code(&c))
            .unwrap_or(Language::Uk);

        let mut i18n = I18nManager::new(lang);
        let locales_path = std::path::Path::new("locales");
        if locales_path.exists() {
            let _ = i18n.load_external_locales(locales_path);
        }

        let gpu_compat_mode = storage
            .get_setting("gpu_compat_mode")
            .ok()
            .flatten()
            .map(|v| v == "true")
            .unwrap_or(false);

        let max_warm = storage
            .get_setting("hibernation_limit")
            .ok()
            .flatten()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(3);

        let show_onboarding = !incognito
            && storage
                .get_setting("onboarding_done")
                .ok()
                .flatten()
                .is_none();

        let mut tabs = TabManager::new(max_warm);
        if incognito || !tabs.restore_session(&storage) {
            tabs.open_tab("browser://newtab", true);
        }

        let engine = BrowserEngine::new(EngineConfig {
            user_data_dir: StorageManager::resolve_user_data_dir(),
            gpu_compat_mode,
            incognito,
        });

        let web3 = Web3WalletManager::new(storage.clone());
        let omnibox_text = tabs
            .active_tab()
            .map(|t| t.url.clone())
            .unwrap_or_else(|| "browser://newtab".to_string());

        Self {
            i18n,
            storage,
            tabs,
            engine,
            web3,
            search_engine: SearchEngine::Google,
            custom_search_template: String::from("https://example.com/?q=%s"),
            omnibox_text,
            omnibox_suggestions: Vec::new(),
            show_bookmarks_bar: false,
            show_find_bar: false,
            find_query: String::new(),
            show_menu: false,
            show_downloads_popover: false,
            show_onboarding,
            gpu_compat_mode,
            incognito,
            history_search: String::new(),
            wallet_password_input: String::new(),
            wallet_mnemonic_input: String::new(),
            pending_web3_request: None,
            available_update: None,
            update_status_msg: None,
        }
    }

    pub fn navigate_active(&mut self, raw_input: &str) {
        let resolved = resolve_omnibox_input(raw_input, &self.search_engine);
        self.omnibox_text = resolved.clone();
        self.omnibox_suggestions.clear();

        if let Some(tab) = self.tabs.active_tab_mut() {
            tab.url = resolved.clone();
            tab.title = resolved.clone();
            tab.history_stack.push(resolved.clone());
            tab.can_go_back = tab.history_stack.len() > 1;
            let tid = tab.id.to_string();
            let zoom = tab.zoom_factor;
            if !resolved.starts_with("browser://") {
                let _ = self.engine.create_or_show_tab(
                    &tid,
                    &resolved,
                    Rect {
                        x: 0,
                        y: 88,
                        width: 1280,
                        height: 720,
                    },
                    zoom,
                    0.0,
                    0.0,
                );
                if !self.incognito {
                    let _ = self.storage.record_visit(&resolved, Some(&resolved), None);
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let ctrl = ctx.input(|i| i.modifiers.ctrl);
        let shift = ctx.input(|i| i.modifiers.shift);
        let alt = ctx.input(|i| i.modifiers.alt);

        if ctrl && !shift && ctx.input(|i| i.key_pressed(egui::Key::T)) {
            self.tabs.open_tab("browser://newtab", true);
            self.omnibox_text = "browser://newtab".into();
        }
        if ctrl && shift && ctx.input(|i| i.key_pressed(egui::Key::T)) {
            if self.tabs.restore_closed().is_some() {
                if let Some(t) = self.tabs.active_tab() {
                    self.omnibox_text = t.url.clone();
                }
            }
        }
        if ctrl && !shift && ctx.input(|i| i.key_pressed(egui::Key::W)) {
            if let Some(id) = self.tabs.active_tab_id {
                self.tabs.close_tab(id, true);
                if let Some(t) = self.tabs.active_tab() {
                    self.omnibox_text = t.url.clone();
                }
            }
        }
        if alt && shift && ctx.input(|i| i.key_pressed(egui::Key::D)) {
            if let Some(id) = self.tabs.active_tab_id {
                self.tabs.duplicate_tab(id);
            }
        }
        if ctrl && !shift && ctx.input(|i| i.key_pressed(egui::Key::F)) {
            self.show_find_bar = !self.show_find_bar;
        }
        if ctrl && shift && ctx.input(|i| i.key_pressed(egui::Key::B)) {
            self.show_bookmarks_bar = !self.show_bookmarks_bar;
        }
        if ctrl && !shift && ctx.input(|i| i.key_pressed(egui::Key::H)) {
            self.navigate_active("browser://history");
        }
        if ctrl && !shift && ctx.input(|i| i.key_pressed(egui::Key::J)) {
            self.navigate_active("browser://downloads");
        }
        if ctrl && ctx.input(|i| i.key_pressed(egui::Key::Tab)) {
            if shift {
                self.tabs.prev_tab();
            } else {
                self.tabs.next_tab();
            }
            if let Some(t) = self.tabs.active_tab() {
                self.omnibox_text = t.url.clone();
            }
        }
    }

    fn render_tab_strip(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if self.incognito {
                ui.colored_label(
                    egui::Color32::from_rgb(187, 134, 252),
                    self.i18n.t("nav.incognito_badge"),
                );
                ui.separator();
            }

            let active_id = self.tabs.active_tab_id;
            let mut action_activate: Option<Uuid> = None;
            let mut action_close: Option<Uuid> = None;
            let mut action_dup: Option<Uuid> = None;
            let mut action_pin: Option<Uuid> = None;
            let mut action_group: Option<Uuid> = None;

            for tab in &self.tabs.tabs {
                let is_active = Some(tab.id) == active_id;
                let group_color = tab.group_id.and_then(|gid| {
                    self.tabs
                        .groups
                        .iter()
                        .find(|g| g.id == gid)
                        .map(|g| g.color.rgb())
                });

                if let Some(gid) = tab.group_id {
                    if self
                        .tabs
                        .groups
                        .iter()
                        .find(|g| g.id == gid)
                        .map(|g| g.is_collapsed)
                        .unwrap_or(false)
                        && !is_active
                    {
                        continue;
                    }
                }

                let label = if tab.pinned {
                    "📌".to_string()
                } else {
                    let prefix = match tab.lifecycle {
                        TabLifecycle::Sleeping => "💤 ",
                        _ if tab.is_audible => "🔊 ",
                        _ => "",
                    };
                    let short_title: String = tab.title.chars().take(18).collect();
                    format!("{}{}", prefix, short_title)
                };

                let mut btn = egui::Button::new(label);
                if is_active {
                    btn = btn.fill(egui::Color32::from_rgb(53, 54, 58));
                } else if let Some([r, g, b]) = group_color {
                    btn = btn.stroke(egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(r, g, b)));
                }

                let resp = ui.add(btn);
                if resp.clicked() {
                    action_activate = Some(tab.id);
                }
                resp.context_menu(|ui| {
                    if ui.button(self.i18n.t("tabs.duplicate")).clicked() {
                        action_dup = Some(tab.id);
                        ui.close_menu();
                    }
                    let pin_label = if tab.pinned {
                        self.i18n.t("tabs.unpin")
                    } else {
                        self.i18n.t("tabs.pin")
                    };
                    if ui.button(pin_label).clicked() {
                        action_pin = Some(tab.id);
                        ui.close_menu();
                    }
                    if ui.button(self.i18n.t("tabs.new_group")).clicked() {
                        action_group = Some(tab.id);
                        ui.close_menu();
                    }
                    if ui.button(self.i18n.t("tabs.close")).clicked() {
                        action_close = Some(tab.id);
                        ui.close_menu();
                    }
                });

                if !tab.pinned && ui.small_button("×").clicked() {
                    action_close = Some(tab.id);
                }
            }

            if ui.button("+").on_hover_text(self.i18n.t("tabs.new_tab")).clicked() {
                self.tabs.open_tab("browser://newtab", true);
                self.omnibox_text = "browser://newtab".into();
            }

            if let Some(id) = action_activate {
                self.tabs.activate_tab(id);
                if let Some(t) = self.tabs.active_tab() {
                    self.omnibox_text = t.url.clone();
                }
            }
            if let Some(id) = action_dup {
                self.tabs.duplicate_tab(id);
            }
            if let Some(id) = action_pin {
                self.tabs.toggle_pin(id);
            }
            if let Some(id) = action_group {
                let name = self.i18n.t("tabs.group_default_name").to_string();
                self.tabs.create_group_from_tab(id, name, GroupColor::Blue);
            }
            if let Some(id) = action_close {
                self.tabs.close_tab(id, false);
                if let Some(t) = self.tabs.active_tab() {
                    self.omnibox_text = t.url.clone();
                }
            }
        });
    }

    fn render_navbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("◀").on_hover_text(self.i18n.t("nav.back")).clicked() {}
            if ui.button("▶").on_hover_text(self.i18n.t("nav.forward")).clicked() {}
            if ui.button("⟳").on_hover_text(self.i18n.t("nav.reload")).clicked() {
                let u = self.omnibox_text.clone();
                self.navigate_active(&u);
            }
            if ui.button("🏠").on_hover_text(self.i18n.t("nav.home")).clicked() {
                self.navigate_active("browser://newtab");
            }

            let tls_icon = if self.omnibox_text.starts_with("https://") {
                "🔒"
            } else if self.omnibox_text.starts_with("browser://") {
                "⚡"
            } else {
                "⚠"
            };
            ui.label(tls_icon);

            let edit = egui::TextEdit::singleline(&mut self.omnibox_text)
                .desired_width(ui.available_width() - 160.0)
                .hint_text(self.i18n.t("nav.omnibox_placeholder"));
            let resp = ui.add(edit);
            if resp.changed() {
                self.omnibox_suggestions = self
                    .storage
                    .omnibox_suggest(&self.omnibox_text, 6)
                    .unwrap_or_default();
            }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                let target = self.omnibox_text.clone();
                self.navigate_active(&target);
            }

            let current_url = self
                .tabs
                .active_tab()
                .map(|t| t.url.clone())
                .unwrap_or_default();
            let is_bm = self.storage.is_bookmarked(&current_url).unwrap_or(false);
            let star = if is_bm { "★" } else { "☆" };
            if ui.button(star).clicked() {
                if is_bm {
                    let _ = self.storage.remove_bookmark_by_url(&current_url);
                } else {
                    let title = self
                        .tabs
                        .active_tab()
                        .map(|t| t.title.clone())
                        .unwrap_or_else(|| current_url.clone());
                    let _ = self
                        .storage
                        .add_bookmark(None, &title, Some(&current_url), false);
                }
            }

            if ui.button("🦊 Web3").clicked() {
                self.navigate_active("browser://wallet");
            }
            if ui.button("⬇").clicked() {
                self.show_downloads_popover = !self.show_downloads_popover;
            }
            if ui.button("⋮").on_hover_text(self.i18n.t("nav.menu")).clicked() {
                self.show_menu = !self.show_menu;
            }
        });
    }

    fn render_internal_page(&mut self, ui: &mut egui::Ui, url: &str) {
        if url.starts_with("browser://history") {
            ui.heading(self.i18n.t("history.title"));
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.history_search)
                        .hint_text(self.i18n.t("history.search")),
                );
                if ui.button(self.i18n.t("history.clear_1h")).clicked() {
                    let _ = self.storage.clear_history(HistoryClearRange::LastHour);
                }
                if ui.button(self.i18n.t("history.clear_all")).clicked() {
                    let _ = self.storage.clear_history(HistoryClearRange::AllTime);
                }
            });
            ui.separator();
            let items = self
                .storage
                .list_history(Some(&self.history_search), 100)
                .unwrap_or_default();
            if items.is_empty() {
                ui.label(self.i18n.t("history.empty"));
            } else {
                for h in items {
                    ui.horizontal(|ui| {
                        let title = h.title.unwrap_or_else(|| h.url.clone());
                        if ui.link(format!("{} — {}", title, h.url)).clicked() {
                            self.navigate_active(&h.url);
                        }
                        if ui.small_button(self.i18n.t("history.delete")).clicked() {
                            let _ = self.storage.delete_history_entry(h.id);
                        }
                    });
                }
            }
        } else if url.starts_with("browser://bookmarks") {
            ui.heading(self.i18n.t("bookmarks.title"));
            let bms = self.storage.list_bookmarks(None).unwrap_or_default();
            if bms.is_empty() {
                ui.label(self.i18n.t("bookmarks.empty"));
            } else {
                for bm in bms {
                    if let Some(u) = bm.url {
                        if ui.link(format!("{} ({})", bm.title, u)).clicked() {
                            self.navigate_active(&u);
                        }
                    } else {
                        ui.label(format!("📁 {}", bm.title));
                    }
                }
            }
        } else if url.starts_with("browser://downloads") {
            ui.heading(self.i18n.t("downloads.title"));
            let dls = self.storage.list_downloads().unwrap_or_default();
            if dls.is_empty() {
                ui.label(self.i18n.t("downloads.empty"));
            } else {
                for dl in dls {
                    ui.label(format!("{} — {:?}", dl.file_path, dl.state));
                }
            }
        } else if url.starts_with("browser://settings") {
            ui.heading(self.i18n.t("settings.title"));
            ui.horizontal(|ui| {
                ui.label(self.i18n.t("settings.language"));
                for &lang in Language::all() {
                    if ui
                        .selectable_label(self.i18n.language() == lang, lang.display_name())
                        .clicked()
                    {
                        self.i18n.set_language(lang);
                        let _ = self.storage.set_setting("language", lang.code());
                    }
                }
            });

            let mut gpu = self.gpu_compat_mode;
            if ui.checkbox(&mut gpu, self.i18n.t("settings.gpu_compat")).changed() {
                self.gpu_compat_mode = gpu;
                let _ = self
                    .storage
                    .set_setting("gpu_compat_mode", if gpu { "true" } else { "false" });
            }

            let mut adblock = self.engine.adblocker.lock().unwrap().is_enabled();
            if ui.checkbox(&mut adblock, self.i18n.t("settings.adblock")).changed() {
                self.engine.adblocker.lock().unwrap().set_enabled(adblock);
            }

            let mut limit = self.tabs.max_warm_tabs as u32;
            if ui
                .add(egui::Slider::new(&mut limit, 1..=5).text(self.i18n.t("settings.hibernation_limit")))
                .changed()
            {
                self.tabs.set_max_warm_tabs(limit as usize);
                let _ = self
                    .storage
                    .set_setting("hibernation_limit", &limit.to_string());
            }

            ui.separator();
            ui.heading(self.i18n.t("settings.about"));
            ui.label(format!(
                "{}: v{}",
                self.i18n.t("settings.version"),
                env!("CARGO_PKG_VERSION")
            ));
        } else if url.starts_with("browser://wallet") {
            ui.heading(self.i18n.t("web3.title"));
            if self.web3.is_unlocked() {
                ui.label(format!(
                    "{}: {}",
                    self.i18n.t("web3.address"),
                    self.web3.active_address().unwrap_or("-")
                ));
                if ui.button(self.i18n.t("web3.lock")).clicked() {
                    self.web3.lock();
                }
            } else {
                ui.horizontal(|ui| {
                    ui.label(self.i18n.t("web3.password"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.wallet_password_input).password(true),
                    );
                });
                if self.web3.has_wallet() {
                    if ui.button(self.i18n.t("web3.unlock")).clicked() {
                        let _ = self.web3.unlock(&self.wallet_password_input);
                        self.wallet_password_input.clear();
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.label(self.i18n.t("web3.mnemonic"));
                        ui.text_edit_singleline(&mut self.wallet_mnemonic_input);
                    });
                    ui.horizontal(|ui| {
                        if ui.button(self.i18n.t("web3.create_wallet")).clicked() {
                            if let Ok(m) = Web3WalletManager::generate_mnemonic(12) {
                                self.wallet_mnemonic_input = m;
                            }
                        }
                        if ui.button(self.i18n.t("web3.import_wallet")).clicked() {
                            let _ = self.web3.create_or_import_wallet(
                                "Account 1",
                                &self.wallet_mnemonic_input,
                                &self.wallet_password_input,
                            );
                            self.wallet_password_input.clear();
                        }
                    });
                }
            }
        } else {
            // browser://newtab
            ui.vertical_centered(|ui| {
                ui.add_space(48.0);
                ui.heading(self.i18n.t("app.name"));
                ui.label(self.i18n.t("app.tagline"));
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    if ui.button(self.i18n.t("menu.history")).clicked() {
                        self.navigate_active("browser://history");
                    }
                    if ui.button(self.i18n.t("menu.bookmarks")).clicked() {
                        self.navigate_active("browser://bookmarks");
                    }
                    if ui.button(self.i18n.t("menu.wallet")).clicked() {
                        self.navigate_active("browser://wallet");
                    }
                    if ui.button(self.i18n.t("menu.settings")).clicked() {
                        self.navigate_active("browser://settings");
                    }
                });
            });
        }
    }
}

impl eframe::App for SparrowApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_shortcuts(ctx);
        if !self.incognito {
            self.tabs.flush_session_if_due(&self.storage);
        }

        egui::TopBottomPanel::top("sparrow_chrome_top").show(ctx, |ui| {
            self.render_tab_strip(ui);
            self.render_navbar(ui);
            if self.show_find_bar {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.find_query)
                            .hint_text(self.i18n.t("nav.find_placeholder")),
                    );
                    if ui.button(self.i18n.t("nav.find_prev")).clicked() {}
                    if ui.button(self.i18n.t("nav.find_next")).clicked() {}
                    if ui.button("×").clicked() {
                        self.show_find_bar = false;
                    }
                });
            }
        });

        if self.show_menu {
            egui::Window::new(self.i18n.t("nav.menu"))
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    if ui.button(self.i18n.t("menu.new_tab")).clicked() {
                        self.tabs.open_tab("browser://newtab", true);
                        self.show_menu = false;
                    }
                    if ui.button(self.i18n.t("menu.history")).clicked() {
                        self.navigate_active("browser://history");
                        self.show_menu = false;
                    }
                    if ui.button(self.i18n.t("menu.bookmarks")).clicked() {
                        self.navigate_active("browser://bookmarks");
                        self.show_menu = false;
                    }
                    if ui.button(self.i18n.t("menu.downloads")).clicked() {
                        self.navigate_active("browser://downloads");
                        self.show_menu = false;
                    }
                    if ui.button(self.i18n.t("menu.settings")).clicked() {
                        self.navigate_active("browser://settings");
                        self.show_menu = false;
                    }
                });
        }

        if self.show_onboarding {
            egui::Window::new(self.i18n.t("onboarding.welcome"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(self.i18n.t("onboarding.subtitle"));
                    ui.horizontal(|ui| {
                        ui.label(self.i18n.t("onboarding.language_label"));
                        for &lang in Language::all() {
                            if ui
                                .selectable_label(self.i18n.language() == lang, lang.display_name())
                                .clicked()
                            {
                                self.i18n.set_language(lang);
                                let _ = self.storage.set_setting("language", lang.code());
                            }
                        }
                    });
                    if ui.button(self.i18n.t("onboarding.start")).clicked() {
                        self.show_onboarding = false;
                        let _ = self.storage.set_setting("onboarding_done", "true");
                    }
                });
        }

        if let Some(req) = self.pending_web3_request.clone() {
            egui::Window::new(self.i18n.t("web3.tx_confirm_title"))
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label(format!("{}: {}", self.i18n.t("web3.tx_origin"), req.origin));
                    ui.label(format!("{}: {}", self.i18n.t("web3.tx_method"), req.method));
                    if let Some(to) = &req.to {
                        ui.label(format!("{}: {}", self.i18n.t("web3.tx_to"), to));
                    }
                    ui.horizontal(|ui| {
                        if ui.button(self.i18n.t("web3.tx_approve")).clicked() {
                            self.pending_web3_request = None;
                        }
                        if ui.button(self.i18n.t("web3.tx_reject")).clicked() {
                            self.pending_web3_request = None;
                        }
                    });
                });
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            let active_url = self
                .tabs
                .active_tab()
                .map(|t| t.url.clone())
                .unwrap_or_else(|| "browser://newtab".to_string());
            if active_url.starts_with("browser://") {
                self.render_internal_page(ui, &active_url);
            } else {
                ui.centered_and_justified(|ui| {
                    ui.label(format!("WebView2: {}", active_url));
                });
            }
        });
    }
}
