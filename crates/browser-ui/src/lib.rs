pub mod icons;
pub mod omnibox;
pub mod theme;

use browser_engine::{BrowserEngine, EngineConfig, Rect as EngineRect};
use browser_i18n::{I18nManager, Language};
use browser_storage::models::{HistoryClearRange, OmniboxSuggestion};
use browser_storage::StorageManager;
use browser_tabs::{GroupColor, TabLifecycle, TabManager};
use browser_updater::UpdateManifest;
use browser_web3::{PendingWeb3Request, Web3WalletManager};
use eframe::egui::{self, Color32, Pos2, RichText, Rounding, Sense, Stroke, Vec2};
use omnibox::{resolve_omnibox_input, SearchEngine};
use theme::{apply_chrome_visuals, ChromeColors};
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
    pub ntp_search_text: String,
    pub omnibox_suggestions: Vec<OmniboxSuggestion>,
    pub omnibox_has_focus: bool,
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
    visuals_applied: bool,
    hwnd_bound: bool,
    last_bounds: Option<(i32, i32, i32, i32)>,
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

        let mut engine = BrowserEngine::new(EngineConfig {
            user_data_dir: StorageManager::resolve_user_data_dir(),
            gpu_compat_mode,
            incognito,
        });
        engine.set_web3_inject_script(browser_web3::js_bridge::EIP1193_EIP6963_INJECT_JS.to_string());

        let web3 = Web3WalletManager::new(storage.clone());
        let omnibox_text = tabs
            .active_tab()
            .map(|t| {
                if t.url == "browser://newtab" {
                    String::new()
                } else {
                    t.url.clone()
                }
            })
            .unwrap_or_default();

        Self {
            i18n,
            storage,
            tabs,
            engine,
            web3,
            search_engine: SearchEngine::Google,
            custom_search_template: String::from("https://example.com/?q=%s"),
            omnibox_text,
            ntp_search_text: String::new(),
            omnibox_suggestions: Vec::new(),
            omnibox_has_focus: false,
            show_bookmarks_bar: true,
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
            visuals_applied: false,
            hwnd_bound: false,
            last_bounds: None,
        }
    }

    fn sync_omnibox_from_active_tab(&mut self) {
        if let Some(t) = self.tabs.active_tab() {
            self.omnibox_text = if t.url == "browser://newtab" {
                String::new()
            } else {
                t.url.clone()
            };
        }
    }

    pub fn navigate_active(&mut self, raw_input: &str) {
        let resolved = resolve_omnibox_input(raw_input, &self.search_engine);
        self.omnibox_text = if resolved == "browser://newtab" {
            String::new()
        } else {
            resolved.clone()
        };
        self.omnibox_suggestions.clear();

        if let Some(tab) = self.tabs.active_tab_mut() {
            tab.url = resolved.clone();
            tab.title = if resolved == "browser://newtab" {
                self.i18n.t("tabs.new_tab").to_string()
            } else {
                resolved
                    .trim_start_matches("https://")
                    .trim_start_matches("http://")
                    .trim_start_matches("browser://")
                    .to_string()
            };
            tab.history_stack.push(resolved.clone());
            tab.can_go_back = tab.history_stack.len() > 1;
            let tid = tab.id.to_string();
            let zoom = tab.zoom_factor;
            if !resolved.starts_with("browser://") {
                let _ = self.engine.create_or_show_tab(
                    &tid,
                    &resolved,
                    EngineRect {
                        x: 0,
                        y: 112,
                        width: 1280,
                        height: 688,
                    },
                    zoom,
                    0.0,
                    0.0,
                );
                if !self.incognito {
                    let _ = self.storage.record_visit(&resolved, Some(&tab.title), None);
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let ctrl = ctx.input(|i| i.modifiers.ctrl);
        let shift = ctx.input(|i| i.modifiers.shift);
        let alt = ctx.input(|i| i.modifiers.alt);

        if ctrl && !shift && ctx.input(|i| i.key_pressed(egui::Key::T)) {
            let id = self.tabs.open_tab("browser://newtab", true);
            if let Some(t) = self.tabs.tabs.iter_mut().find(|t| t.id == id) {
                t.title = self.i18n.t("tabs.new_tab").to_string();
            }
            self.sync_omnibox_from_active_tab();
        }
        if ctrl && shift && ctx.input(|i| i.key_pressed(egui::Key::T)) {
            if self.tabs.restore_closed().is_some() {
                self.sync_omnibox_from_active_tab();
            }
        }
        if ctrl && !shift && ctx.input(|i| i.key_pressed(egui::Key::W)) {
            if let Some(id) = self.tabs.active_tab_id {
                self.tabs.close_tab(id, true);
                self.sync_omnibox_from_active_tab();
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
            self.sync_omnibox_from_active_tab();
        }
    }

    fn icon_button(
        ui: &mut egui::Ui,
        size: f32,
        tooltip: &str,
        paint_fn: impl FnOnce(&egui::Painter, egui::Rect, Color32),
    ) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
        if resp.hovered() {
            ui.painter()
                .circle_filled(rect.center(), size * 0.46, ChromeColors::ICON_HOVER_BG);
        }
        paint_fn(ui.painter(), rect, ChromeColors::TEXT_SECONDARY);
        resp.on_hover_text(tooltip)
    }

    fn render_tab_strip_and_window_controls(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let strip_bg = if self.incognito {
            ChromeColors::TAB_STRIP_INCOGNITO
        } else {
            ChromeColors::TAB_STRIP_BG
        };
        let strip_rect = ui.available_rect_before_wrap();
        let bar_rect = egui::Rect::from_min_size(strip_rect.min, Vec2::new(strip_rect.width(), 40.0));
        ui.painter().rect_filled(bar_rect, Rounding::ZERO, strip_bg);

        let mut action_activate: Option<Uuid> = None;
        let mut action_close: Option<Uuid> = None;
        let mut action_dup: Option<Uuid> = None;
        let mut action_pin: Option<Uuid> = None;
        let mut action_group: Option<Uuid> = None;
        let mut action_toggle_group: Option<Uuid> = None;

        ui.allocate_ui_at_rect(bar_rect, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(40.0);
                ui.add_space(8.0);

                if self.incognito {
                    let badge_frame = egui::Frame::none()
                        .fill(Color32::from_rgb(55, 57, 62))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(egui::Margin::symmetric(8.0, 3.0));
                    badge_frame.show(ui, |ui| {
                        ui.label(
                            RichText::new(self.i18n.t("nav.incognito_badge"))
                                .size(11.5)
                                .color(Color32::from_rgb(200, 180, 255)),
                        );
                    });
                    ui.add_space(4.0);
                }

                let active_id = self.tabs.active_tab_id;
                let mut last_rendered_group: Option<Uuid> = None;

                for (idx, tab) in self.tabs.tabs.iter().enumerate() {
                    // Render colored Chrome-style group pill when entering a group
                    if let Some(gid) = tab.group_id {
                        if last_rendered_group != Some(gid) {
                            if let Some(g) = self.tabs.groups.iter().find(|g| g.id == gid) {
                                let [r, gr, b] = g.color.rgb();
                                let pill_color = Color32::from_rgb(r, gr, b);
                                let pill_resp = ui.add(
                                    egui::Button::new(
                                        RichText::new(&g.title)
                                            .size(11.5)
                                            .strong()
                                            .color(ChromeColors::TEXT_PRIMARY),
                                    )
                                    .fill(pill_color)
                                    .rounding(Rounding::same(8.0))
                                    .min_size(Vec2::new(0.0, 22.0)),
                                );
                                if pill_resp.clicked() {
                                    action_toggle_group = Some(gid);
                                }
                            }
                            last_rendered_group = Some(gid);
                        }
                        if self
                            .tabs
                            .groups
                            .iter()
                            .find(|g| g.id == gid)
                            .map(|g| g.is_collapsed)
                            .unwrap_or(false)
                            && Some(tab.id) != active_id
                        {
                            continue;
                        }
                    } else {
                        last_rendered_group = None;
                    }

                    let is_active = Some(tab.id) == active_id;
                    let tab_width = if tab.pinned { 38.0 } else { 184.0 };
                    let tab_height = if is_active { 34.0 } else { 30.0 };

                    let (tab_rect, tab_resp) = ui.allocate_exact_size(
                        Vec2::new(tab_width, 40.0),
                        Sense::click(),
                    );

                    let visual_rect = egui::Rect::from_min_max(
                        Pos2::new(tab_rect.min.x, tab_rect.max.y - tab_height),
                        Pos2::new(tab_rect.max.x, tab_rect.max.y),
                    );

                    if is_active {
                        ui.painter().rect_filled(
                            visual_rect,
                            Rounding {
                                nw: 10.0,
                                ne: 10.0,
                                sw: 0.0,
                                se: 0.0,
                            },
                            ChromeColors::TAB_ACTIVE_BG,
                        );
                    } else {
                        if tab_resp.hovered() {
                            let hover_rect = visual_rect.shrink2(Vec2::new(2.0, 3.0));
                            ui.painter().rect_filled(
                                hover_rect,
                                Rounding::same(8.0),
                                ChromeColors::TAB_HOVER_BG,
                            );
                        }
                        if idx > 0 {
                            let prev_active = self
                                .tabs
                                .tabs
                                .get(idx - 1)
                                .map(|t| Some(t.id) == active_id)
                                .unwrap_or(false);
                            if !prev_active && !tab_resp.hovered() {
                                ui.painter().line_segment(
                                    [
                                        Pos2::new(tab_rect.min.x, tab_rect.min.y + 11.0),
                                        Pos2::new(tab_rect.min.x, tab_rect.max.y - 11.0),
                                    ],
                                    Stroke::new(1.0, ChromeColors::TAB_DIVIDER),
                                );
                            }
                        }
                    }

                    // Group underline indicator
                    if let Some(gid) = tab.group_id {
                        if let Some(g) = self.tabs.groups.iter().find(|g| g.id == gid) {
                            let [r, gr, b] = g.color.rgb();
                            ui.painter().line_segment(
                                [
                                    Pos2::new(visual_rect.min.x + 8.0, visual_rect.min.y + 2.0),
                                    Pos2::new(visual_rect.max.x - 8.0, visual_rect.min.y + 2.0),
                                ],
                                Stroke::new(2.5, Color32::from_rgb(r, gr, b)),
                            );
                        }
                    }

                    // Tab favicon / status icon
                    let icon_rect = egui::Rect::from_center_size(
                        Pos2::new(visual_rect.min.x + 17.0, visual_rect.center().y),
                        Vec2::splat(14.0),
                    );
                    if tab.url == "browser://newtab" {
                        icons::paint_sparrow_logo(
                            ui.painter(),
                            icon_rect.center(),
                            6.5,
                            ChromeColors::ACCENT_BLUE,
                        );
                    } else {
                        let icon_col = if tab.lifecycle == TabLifecycle::Sleeping {
                            ChromeColors::TEXT_SECONDARY
                        } else {
                            ChromeColors::ACCENT_BLUE
                        };
                        icons::paint_globe(ui.painter(), icon_rect, icon_col);
                    }

                    if !tab.pinned {
                        let text_color = if is_active {
                            ChromeColors::TEXT_PRIMARY
                        } else if self.incognito {
                            Color32::from_rgb(220, 224, 230)
                        } else {
                            ChromeColors::TEXT_PRIMARY
                        };
                        let title_text = if tab.title.trim().is_empty() {
                            self.i18n.t("tabs.new_tab").to_string()
                        } else {
                            tab.title.chars().take(18).collect()
                        };
                        ui.painter().text(
                            Pos2::new(visual_rect.min.x + 30.0, visual_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            title_text,
                            egui::FontId::proportional(12.0),
                            text_color,
                        );

                        // Tab close button
                        let close_rect = egui::Rect::from_center_size(
                            Pos2::new(visual_rect.max.x - 15.0, visual_rect.center().y),
                            Vec2::splat(18.0),
                        );
                        let close_resp = ui.interact(
                            close_rect,
                            ui.id().with(("tab_close", tab.id)),
                            Sense::click(),
                        );
                        if close_resp.hovered() {
                            ui.painter().circle_filled(
                                close_rect.center(),
                                8.5,
                                ChromeColors::ICON_HOVER_BG,
                            );
                        }
                        icons::paint_close(ui.painter(), close_rect, ChromeColors::TEXT_SECONDARY);
                        if close_resp.clicked() {
                            action_close = Some(tab.id);
                        }
                    }

                    if tab_resp.clicked() {
                        action_activate = Some(tab.id);
                    }
                    tab_resp.context_menu(|ui| {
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
                }

                // "+" New Tab button
                if Self::icon_button(ui, 28.0, self.i18n.t("tabs.new_tab"), icons::paint_plus)
                    .clicked()
                {
                    let id = self.tabs.open_tab("browser://newtab", true);
                    if let Some(t) = self.tabs.tabs.iter_mut().find(|t| t.id == id) {
                        t.title = self.i18n.t("tabs.new_tab").to_string();
                    }
                    self.sync_omnibox_from_active_tab();
                }

                // Draggable empty titlebar space + Window Controls on the right
                let remaining = ui.available_width();
                let controls_width = 138.0;
                if remaining > controls_width {
                    let drag_rect = ui
                        .allocate_exact_size(
                            Vec2::new(remaining - controls_width, 40.0),
                            Sense::click_and_drag(),
                        )
                        .0;
                    let drag_resp = ui.interact(
                        drag_rect,
                        ui.id().with("titlebar_drag"),
                        Sense::click_and_drag(),
                    );
                    if drag_resp.drag_started() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    if drag_resp.double_clicked() {
                        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                    }
                }

                // Windows-style Minimize / Maximize / Close buttons
                let (min_rect, min_resp) =
                    ui.allocate_exact_size(Vec2::new(44.0, 40.0), Sense::click());
                if min_resp.hovered() {
                    ui.painter()
                        .rect_filled(min_rect, Rounding::ZERO, ChromeColors::TAB_HOVER_BG);
                }
                icons::paint_minimize(ui.painter(), min_rect, ChromeColors::TEXT_PRIMARY);
                if min_resp.clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }

                let (max_rect, max_resp) =
                    ui.allocate_exact_size(Vec2::new(44.0, 40.0), Sense::click());
                if max_resp.hovered() {
                    ui.painter()
                        .rect_filled(max_rect, Rounding::ZERO, ChromeColors::TAB_HOVER_BG);
                }
                icons::paint_maximize(ui.painter(), max_rect, ChromeColors::TEXT_PRIMARY);
                if max_resp.clicked() {
                    let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                }

                let (cls_rect, cls_resp) =
                    ui.allocate_exact_size(Vec2::new(46.0, 40.0), Sense::click());
                if cls_resp.hovered() {
                    ui.painter()
                        .rect_filled(cls_rect, Rounding::ZERO, ChromeColors::CLOSE_HOVER_BG);
                }
                icons::paint_close(
                    ui.painter(),
                    cls_rect,
                    if cls_resp.hovered() {
                        Color32::WHITE
                    } else {
                        ChromeColors::TEXT_PRIMARY
                    },
                );
                if cls_resp.clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });

        if let Some(id) = action_activate {
            self.tabs.activate_tab(id);
            self.sync_omnibox_from_active_tab();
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
        if let Some(gid) = action_toggle_group {
            self.tabs.toggle_group_collapse(gid);
        }
        if let Some(id) = action_close {
            self.tabs.close_tab(id, false);
            self.sync_omnibox_from_active_tab();
        }
    }

    fn render_navbar(&mut self, ui: &mut egui::Ui) {
        let nav_frame = egui::Frame::none()
            .fill(ChromeColors::TOOLBAR_BG)
            .inner_margin(egui::Margin::symmetric(8.0, 6.0));

        nav_frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(34.0);
                if Self::icon_button(ui, 30.0, self.i18n.t("nav.back"), icons::paint_back)
                    .clicked()
                {
                    if let Some(id) = self.tabs.active_tab_id {
                        self.engine.go_back(&id.to_string());
                    }
                }
                if Self::icon_button(ui, 30.0, self.i18n.t("nav.forward"), icons::paint_forward)
                    .clicked()
                {
                    if let Some(id) = self.tabs.active_tab_id {
                        self.engine.go_forward(&id.to_string());
                    }
                }
                if Self::icon_button(ui, 30.0, self.i18n.t("nav.reload"), icons::paint_reload)
                    .clicked()
                {
                    if let Some(t) = self.tabs.active_tab() {
                        if t.url.starts_with("browser://") {
                            let u = t.url.clone();
                            self.navigate_active(&u);
                        } else {
                            let id = t.id.to_string();
                            self.engine.reload(&id);
                        }
                    }
                }
                if Self::icon_button(ui, 30.0, self.i18n.t("nav.home"), icons::paint_home)
                    .clicked()
                {
                    self.navigate_active("browser://newtab");
                }

                // Pill-shaped Chrome Omnibox
                let right_icons_width = 118.0;
                let pill_width = (ui.available_width() - right_icons_width).max(160.0);
                let (pill_rect, _) =
                    ui.allocate_exact_size(Vec2::new(pill_width, 34.0), Sense::hover());

                let pill_bg = if self.omnibox_has_focus {
                    Color32::WHITE
                } else {
                    ChromeColors::OMNIBOX_BG
                };
                let pill_stroke = if self.omnibox_has_focus {
                    Stroke::new(2.0, ChromeColors::OMNIBOX_FOCUS_BORDER)
                } else {
                    Stroke::NONE
                };
                ui.painter()
                    .rect_filled(pill_rect, Rounding::same(17.0), pill_bg);
                if pill_stroke != Stroke::NONE {
                    ui.painter()
                        .rect_stroke(pill_rect, Rounding::same(17.0), pill_stroke);
                }

                // Left icon inside pill (Lock / Search)
                let left_icon_rect = egui::Rect::from_center_size(
                    Pos2::new(pill_rect.min.x + 18.0, pill_rect.center().y),
                    Vec2::splat(16.0),
                );
                let active_url = self
                    .tabs
                    .active_tab()
                    .map(|t| t.url.as_str())
                    .unwrap_or("browser://newtab");
                if active_url.starts_with("https://") {
                    icons::paint_lock(ui.painter(), left_icon_rect, ChromeColors::TEXT_SECONDARY);
                } else {
                    icons::paint_search(ui.painter(), left_icon_rect, ChromeColors::TEXT_SECONDARY);
                }

                // TextEdit inside pill
                let text_rect = egui::Rect::from_min_max(
                    Pos2::new(pill_rect.min.x + 34.0, pill_rect.min.y + 5.0),
                    Pos2::new(pill_rect.max.x - 34.0, pill_rect.max.y - 5.0),
                );
                let mut enter_pressed = false;
                ui.allocate_ui_at_rect(text_rect, |ui| {
                    let edit = egui::TextEdit::singleline(&mut self.omnibox_text)
                        .frame(false)
                        .desired_width(text_rect.width())
                        .font(egui::FontId::proportional(13.5))
                        .hint_text(self.i18n.t("nav.omnibox_placeholder"));
                    let resp = ui.add(edit);
                    self.omnibox_has_focus = resp.has_focus();
                    if resp.changed() {
                        self.omnibox_suggestions = self
                            .storage
                            .omnibox_suggest(&self.omnibox_text, 6)
                            .unwrap_or_default();
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        enter_pressed = true;
                    }
                });
                if enter_pressed {
                    let target = self.omnibox_text.clone();
                    self.navigate_active(&target);
                }

                // Bookmark Star inside right side of pill
                let star_rect = egui::Rect::from_center_size(
                    Pos2::new(pill_rect.max.x - 18.0, pill_rect.center().y),
                    Vec2::splat(20.0),
                );
                let star_resp = ui.interact(star_rect, ui.id().with("omnibox_star"), Sense::click());
                let current_url = self
                    .tabs
                    .active_tab()
                    .map(|t| t.url.clone())
                    .unwrap_or_default();
                let is_bm = self.storage.is_bookmarked(&current_url).unwrap_or(false);
                if star_resp.hovered() {
                    ui.painter()
                        .circle_filled(star_rect.center(), 11.0, ChromeColors::ICON_HOVER_BG);
                }
                icons::paint_star(
                    ui.painter(),
                    star_rect,
                    if is_bm {
                        ChromeColors::ACCENT_BLUE
                    } else {
                        ChromeColors::TEXT_SECONDARY
                    },
                    is_bm,
                );
                if star_resp.clicked() && !current_url.is_empty() {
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

                // Right-side Chrome-style action buttons
                if Self::icon_button(ui, 30.0, self.i18n.t("menu.wallet"), icons::paint_wallet)
                    .clicked()
                {
                    self.navigate_active("browser://wallet");
                }
                if Self::icon_button(
                    ui,
                    30.0,
                    self.i18n.t("menu.downloads"),
                    icons::paint_download,
                )
                .clicked()
                {
                    self.navigate_active("browser://downloads");
                }
                if Self::icon_button(
                    ui,
                    30.0,
                    self.i18n.t("nav.menu"),
                    icons::paint_dots_vertical,
                )
                .clicked()
                {
                    self.show_menu = !self.show_menu;
                }
            });
        });
    }

    fn render_bookmarks_bar(&mut self, ui: &mut egui::Ui) {
        if !self.show_bookmarks_bar {
            return;
        }
        let bms = self.storage.list_bookmarks(None).unwrap_or_default();
        let bar_frame = egui::Frame::none()
            .fill(ChromeColors::TOOLBAR_BG)
            .inner_margin(egui::Margin::symmetric(12.0, 4.0));
        bar_frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(24.0);
                if bms.is_empty() {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(self.i18n.t("bookmarks.bar"))
                                    .size(12.0)
                                    .color(ChromeColors::TEXT_SECONDARY),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        self.navigate_active("browser://bookmarks");
                    }
                } else {
                    for bm in bms.into_iter().take(10) {
                        let label = bm.title.chars().take(22).collect::<String>();
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(label)
                                        .size(12.0)
                                        .color(ChromeColors::TEXT_PRIMARY),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            if let Some(u) = bm.url {
                                self.navigate_active(&u);
                            } else {
                                self.navigate_active("browser://bookmarks");
                            }
                        }
                    }
                }
            });
        });
    }

    fn render_internal_page(&mut self, ui: &mut egui::Ui, url: &str) {
        let mut nav_target: Option<String> = None;

        if url == "browser://newtab" {
            ui.vertical_centered(|ui| {
                ui.add_space(72.0);
                let logo_rect = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover()).0;
                icons::paint_sparrow_logo(
                    ui.painter(),
                    logo_rect.center(),
                    28.0,
                    ChromeColors::ACCENT_BLUE,
                );
                ui.add_space(12.0);
                ui.label(
                    RichText::new(self.i18n.t("app.name"))
                        .size(28.0)
                        .strong()
                        .color(ChromeColors::TEXT_PRIMARY),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(self.i18n.t("app.tagline"))
                        .size(13.5)
                        .color(ChromeColors::TEXT_SECONDARY),
                );
                ui.add_space(26.0);

                // Centered Chrome-style search pill
                let search_w = ui.available_width().min(560.0);
                let (pill_rect, _) =
                    ui.allocate_exact_size(Vec2::new(search_w, 44.0), Sense::hover());
                ui.painter()
                    .rect_filled(pill_rect, Rounding::same(22.0), ChromeColors::OMNIBOX_BG);
                ui.painter().rect_stroke(
                    pill_rect,
                    Rounding::same(22.0),
                    Stroke::new(1.0, ChromeColors::TOOLBAR_BORDER),
                );
                let icon_rect = egui::Rect::from_center_size(
                    Pos2::new(pill_rect.min.x + 22.0, pill_rect.center().y),
                    Vec2::splat(16.0),
                );
                icons::paint_search(ui.painter(), icon_rect, ChromeColors::TEXT_SECONDARY);

                let text_rect = egui::Rect::from_min_max(
                    Pos2::new(pill_rect.min.x + 42.0, pill_rect.min.y + 10.0),
                    Pos2::new(pill_rect.max.x - 18.0, pill_rect.max.y - 10.0),
                );
                ui.allocate_ui_at_rect(text_rect, |ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.ntp_search_text)
                            .frame(false)
                            .desired_width(text_rect.width())
                            .font(egui::FontId::proportional(14.5))
                            .hint_text(self.i18n.t("nav.omnibox_placeholder")),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        nav_target = Some(self.ntp_search_text.clone());
                        self.ntp_search_text.clear();
                    }
                });

                ui.add_space(28.0);
                // Quick access cards
                ui.horizontal(|ui| {
                    let items = [
                        (self.i18n.t("history.title"), "browser://history"),
                        (self.i18n.t("bookmarks.title"), "browser://bookmarks"),
                        (self.i18n.t("downloads.title"), "browser://downloads"),
                        (self.i18n.t("web3.title"), "browser://wallet"),
                        (self.i18n.t("settings.title"), "browser://settings"),
                    ];
                    let total_w = items.len() as f32 * 124.0;
                    let pad = ((ui.available_width() - total_w) * 0.5).max(0.0);
                    ui.add_space(pad);
                    for (label, target) in items {
                        let btn = egui::Button::new(
                            RichText::new(label)
                                .size(12.5)
                                .color(ChromeColors::TEXT_PRIMARY),
                        )
                        .fill(ChromeColors::SURFACE_CARD)
                        .stroke(Stroke::new(1.0, ChromeColors::TOOLBAR_BORDER))
                        .rounding(Rounding::same(12.0))
                        .min_size(Vec2::new(116.0, 42.0));
                        if ui.add(btn).clicked() {
                            nav_target = Some(target.to_string());
                        }
                    }
                });
            });
        } else {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let max_w = 760.0;
                let side_pad = ((ui.available_width() - max_w) * 0.5).max(24.0);
                ui.horizontal(|ui| {
                    ui.add_space(side_pad);
                    ui.vertical(|ui| {
                        ui.set_max_width(max_w);
                        ui.add_space(24.0);
                        self.render_subpage_content(ui, url, &mut nav_target);
                    });
                });
            });
        }

        if let Some(target) = nav_target {
            self.navigate_active(&target);
        }
    }

    fn render_subpage_content(
        &mut self,
        ui: &mut egui::Ui,
        url: &str,
        nav_target: &mut Option<String>,
    ) {
        if url.starts_with("browser://history") {
            ui.label(RichText::new(self.i18n.t("history.title")).size(22.0).strong());
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.history_search)
                        .desired_width(320.0)
                        .hint_text(self.i18n.t("history.search")),
                );
                if ui.button(self.i18n.t("history.clear_1h")).clicked() {
                    let _ = self.storage.clear_history(HistoryClearRange::LastHour);
                }
                if ui.button(self.i18n.t("history.clear_all")).clicked() {
                    let _ = self.storage.clear_history(HistoryClearRange::AllTime);
                }
            });
            ui.add_space(12.0);
            let items = self
                .storage
                .list_history(Some(&self.history_search), 100)
                .unwrap_or_default();
            if items.is_empty() {
                ui.label(
                    RichText::new(self.i18n.t("history.empty"))
                        .color(ChromeColors::TEXT_SECONDARY),
                );
            } else {
                for h in items {
                    ui.horizontal(|ui| {
                        let title = h.title.unwrap_or_else(|| h.url.clone());
                        if ui.link(format!("{} — {}", title, h.url)).clicked() {
                            *nav_target = Some(h.url);
                        }
                        if ui.small_button(self.i18n.t("history.delete")).clicked() {
                            let _ = self.storage.delete_history_entry(h.id);
                        }
                    });
                }
            }
        } else if url.starts_with("browser://bookmarks") {
            ui.label(RichText::new(self.i18n.t("bookmarks.title")).size(22.0).strong());
            ui.add_space(12.0);
            let bms = self.storage.list_bookmarks(None).unwrap_or_default();
            if bms.is_empty() {
                ui.label(
                    RichText::new(self.i18n.t("bookmarks.empty"))
                        .color(ChromeColors::TEXT_SECONDARY),
                );
            } else {
                for bm in bms {
                    if let Some(u) = bm.url {
                        if ui.link(format!("{} ({})", bm.title, u)).clicked() {
                            *nav_target = Some(u);
                        }
                    } else {
                        ui.label(RichText::new(bm.title).strong());
                    }
                }
            }
        } else if url.starts_with("browser://downloads") {
            ui.label(RichText::new(self.i18n.t("downloads.title")).size(22.0).strong());
            ui.add_space(12.0);
            let dls = self.storage.list_downloads().unwrap_or_default();
            if dls.is_empty() {
                ui.label(
                    RichText::new(self.i18n.t("downloads.empty"))
                        .color(ChromeColors::TEXT_SECONDARY),
                );
            } else {
                for dl in dls {
                    ui.label(format!("{} — {:?}", dl.file_path, dl.state));
                }
            }
        } else if url.starts_with("browser://settings") {
            ui.label(RichText::new(self.i18n.t("settings.title")).size(22.0).strong());
            ui.add_space(14.0);
            egui::Frame::none()
                .fill(ChromeColors::SURFACE_CARD)
                .stroke(Stroke::new(1.0, ChromeColors::TOOLBAR_BORDER))
                .rounding(Rounding::same(12.0))
                .inner_margin(egui::Margin::same(16.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(self.i18n.t("settings.language")).strong());
                        ui.add_space(12.0);
                        for &lang in Language::all() {
                            let selected = self.i18n.language() == lang;
                            let btn = egui::Button::new(
                                RichText::new(lang.display_name()).color(if selected {
                                    Color32::WHITE
                                } else {
                                    ChromeColors::TEXT_PRIMARY
                                }),
                            )
                            .fill(if selected {
                                ChromeColors::ACCENT_BLUE
                            } else {
                                Color32::WHITE
                            })
                            .rounding(Rounding::same(8.0));
                            if ui.add(btn).clicked() {
                                self.i18n.set_language(lang);
                                let _ = self.storage.set_setting("language", lang.code());
                            }
                        }
                    });
                    ui.add_space(10.0);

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
                        .add(
                            egui::Slider::new(&mut limit, 1..=5)
                                .text(self.i18n.t("settings.hibernation_limit")),
                        )
                        .changed()
                    {
                        self.tabs.set_max_warm_tabs(limit as usize);
                        let _ = self
                            .storage
                            .set_setting("hibernation_limit", &limit.to_string());
                    }
                });

            ui.add_space(16.0);
            ui.label(RichText::new(self.i18n.t("settings.about")).size(16.0).strong());
            ui.label(format!(
                "{}: v{}",
                self.i18n.t("settings.version"),
                env!("CARGO_PKG_VERSION")
            ));
        } else if url.starts_with("browser://wallet") {
            ui.label(RichText::new(self.i18n.t("web3.title")).size(22.0).strong());
            ui.add_space(12.0);
            egui::Frame::none()
                .fill(ChromeColors::SURFACE_CARD)
                .stroke(Stroke::new(1.0, ChromeColors::TOOLBAR_BORDER))
                .rounding(Rounding::same(12.0))
                .inner_margin(egui::Margin::same(16.0))
                .show(ui, |ui| {
                    if self.web3.is_unlocked() {
                        ui.label(format!(
                            "{}: {}",
                            self.i18n.t("web3.address"),
                            self.web3.active_address().unwrap_or("-")
                        ));
                        ui.add_space(8.0);
                        if ui.button(self.i18n.t("web3.lock")).clicked() {
                            self.web3.lock();
                        }
                    } else {
                        ui.horizontal(|ui| {
                            ui.label(self.i18n.t("web3.password"));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.wallet_password_input)
                                    .password(true),
                            );
                        });
                        ui.add_space(8.0);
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
                            ui.add_space(8.0);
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
                });
        }
    }
}

impl eframe::App for SparrowApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if !self.visuals_applied {
            apply_chrome_visuals(ctx);
            self.visuals_applied = true;
        }
        if !self.hwnd_bound {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(wh) = frame.window_handle() {
                if let RawWindowHandle::Win32(h) = wh.as_raw() {
                    self.engine.set_parent_hwnd(h.hwnd.get());
                    self.hwnd_bound = true;
                }
            }
        }
        self.engine.tick();
        for ev in self.engine.drain_events() {
            match ev {
                browser_engine::EngineEvent::TitleChanged { tab_id, title } => {
                    if let Some(t) = self.tabs.tabs.iter_mut().find(|t| t.id.to_string() == tab_id) {
                        t.title = title;
                    }
                }
                browser_engine::EngineEvent::UrlChanged { tab_id, url } => {
                    let is_active = self.tabs.active_tab_id.map(|id| id.to_string()) == Some(tab_id.clone());
                    if let Some(t) = self.tabs.tabs.iter_mut().find(|t| t.id.to_string() == tab_id) {
                        t.url = url.clone();
                    }
                    if is_active && !self.omnibox_has_focus {
                        self.omnibox_text = url;
                    }
                }
                _ => {}
            }
        }
        for hid in self.tabs.hibernated_queue.drain(..) {
            self.engine.destroy_tab_controller(&hid.to_string());
        }

        self.handle_shortcuts(ctx);
        if !self.incognito {
            self.tabs.flush_session_if_due(&self.storage);
        }

        egui::TopBottomPanel::top("sparrow_chrome_top")
            .frame(egui::Frame::none().fill(ChromeColors::TOOLBAR_BG))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                self.render_tab_strip_and_window_controls(ctx, ui);
                self.render_navbar(ui);
                self.render_bookmarks_bar(ui);
                let rect = ui.available_rect_before_wrap();
                ui.painter().line_segment(
                    [rect.min, Pos2::new(rect.max.x, rect.min.y)],
                    Stroke::new(1.0, ChromeColors::TOOLBAR_BORDER),
                );
                if self.show_find_bar {
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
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
            egui::Window::new("sparrow_menu")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::RIGHT_TOP, [-12.0, 92.0])
                .frame(
                    egui::Frame::window(&ctx.style())
                        .fill(Color32::WHITE)
                        .rounding(Rounding::same(12.0))
                        .inner_margin(egui::Margin::same(8.0)),
                )
                .show(ctx, |ui| {
                    ui.set_min_width(210.0);
                    let mut clicked_action: Option<&'static str> = None;
                    for (label, action) in [
                        (self.i18n.t("menu.new_tab"), "newtab"),
                        (self.i18n.t("menu.history"), "browser://history"),
                        (self.i18n.t("menu.bookmarks"), "browser://bookmarks"),
                        (self.i18n.t("menu.downloads"), "browser://downloads"),
                        (self.i18n.t("menu.wallet"), "browser://wallet"),
                        (self.i18n.t("menu.settings"), "browser://settings"),
                    ] {
                        let btn = egui::Button::new(
                            RichText::new(label)
                                .size(13.0)
                                .color(ChromeColors::TEXT_PRIMARY),
                        )
                        .frame(false)
                        .min_size(Vec2::new(200.0, 28.0));
                        if ui.add(btn).clicked() {
                            clicked_action = Some(action);
                        }
                    }
                    if let Some(action) = clicked_action {
                        if action == "newtab" {
                            let id = self.tabs.open_tab("browser://newtab", true);
                            if let Some(t) = self.tabs.tabs.iter_mut().find(|t| t.id == id) {
                                t.title = self.i18n.t("tabs.new_tab").to_string();
                            }
                            self.sync_omnibox_from_active_tab();
                        } else {
                            self.navigate_active(action);
                        }
                        self.show_menu = false;
                    }
                });
        }

        if self.show_onboarding {
            egui::Window::new("sparrow_onboarding")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .frame(
                    egui::Frame::window(&ctx.style())
                        .fill(Color32::WHITE)
                        .rounding(Rounding::same(16.0))
                        .stroke(Stroke::new(1.0, ChromeColors::TOOLBAR_BORDER))
                        .inner_margin(egui::Margin::same(24.0)),
                )
                .show(ctx, |ui| {
                    ui.set_width(360.0);
                    ui.vertical_centered(|ui| {
                        let logo_rect = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover()).0;
                        icons::paint_sparrow_logo(
                            ui.painter(),
                            logo_rect.center(),
                            20.0,
                            ChromeColors::ACCENT_BLUE,
                        );
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(self.i18n.t("onboarding.welcome"))
                                .size(18.0)
                                .strong()
                                .color(ChromeColors::TEXT_PRIMARY),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(self.i18n.t("onboarding.subtitle"))
                                .size(12.5)
                                .color(ChromeColors::TEXT_SECONDARY),
                        );
                    });
                    ui.add_space(16.0);
                    ui.label(
                        RichText::new(self.i18n.t("onboarding.language_label"))
                            .size(12.5)
                            .strong()
                            .color(ChromeColors::TEXT_PRIMARY),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        for &lang in Language::all() {
                            let selected = self.i18n.language() == lang;
                            let btn = egui::Button::new(
                                RichText::new(lang.display_name())
                                    .size(12.5)
                                    .color(if selected {
                                        Color32::WHITE
                                    } else {
                                        ChromeColors::TEXT_PRIMARY
                                    }),
                            )
                            .fill(if selected {
                                ChromeColors::ACCENT_BLUE
                            } else {
                                ChromeColors::OMNIBOX_BG
                            })
                            .rounding(Rounding::same(8.0))
                            .min_size(Vec2::new(108.0, 32.0));
                            if ui.add(btn).clicked() {
                                self.i18n.set_language(lang);
                                let _ = self.storage.set_setting("language", lang.code());
                            }
                        }
                    });
                    ui.add_space(18.0);
                    let cta = egui::Button::new(
                        RichText::new(self.i18n.t("onboarding.start"))
                            .size(13.5)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(ChromeColors::ACCENT_BLUE)
                    .rounding(Rounding::same(18.0))
                    .min_size(Vec2::new(360.0, 36.0));
                    if ui.add(cta).clicked() {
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

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(ChromeColors::PAGE_BG))
            .show(ctx, |ui| {
                let active_tab = self.tabs.active_tab().cloned();
                let active_url = active_tab
                    .as_ref()
                    .map(|t| t.url.clone())
                    .unwrap_or_else(|| "browser://newtab".to_string());
                let overlay_open =
                    self.show_onboarding || self.show_menu || self.pending_web3_request.is_some();

                if active_url.starts_with("browser://") {
                    self.engine.hide_all();
                    self.last_bounds = None;
                    self.render_internal_page(ui, &active_url);
                } else if overlay_open {
                    self.engine.hide_all();
                    self.last_bounds = None;
                } else if let Some(tab) = active_tab {
                    let avail = ui.available_rect_before_wrap();
                    let ppp = ctx.pixels_per_point();
                    let bounds_tuple = (
                        (avail.min.x * ppp).round() as i32,
                        (avail.min.y * ppp).round() as i32,
                        (avail.width() * ppp).round().max(1.0) as i32,
                        (avail.height() * ppp).round().max(1.0) as i32,
                    );
                    let rect = EngineRect {
                        x: bounds_tuple.0,
                        y: bounds_tuple.1,
                        width: bounds_tuple.2,
                        height: bounds_tuple.3,
                    };
                    let tid = tab.id.to_string();
                    if self.last_bounds != Some(bounds_tuple) {
                        let _ = self.engine.create_or_show_tab(
                            &tid,
                            &tab.url,
                            rect.clone(),
                            tab.zoom_factor,
                            tab.scroll_x,
                            tab.scroll_y,
                        );
                        self.engine.update_bounds(&tid, rect);
                        self.last_bounds = Some(bounds_tuple);
                    }
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                }
            });
    }
}
