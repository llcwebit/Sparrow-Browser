use browser_storage::models::{StoredSessionTab, StoredTabGroup};
use browser_storage::StorageManager;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use uuid::Uuid;

pub const MAX_CLOSED_STACK: usize = 30;
pub const DEFAULT_MAX_WARM_TABS: usize = 3;
pub const SESSION_DEBOUNCE: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupColor {
    Grey,
    Blue,
    Red,
    Yellow,
    Green,
    Pink,
    Purple,
    Cyan,
}

impl GroupColor {
    pub fn all() -> &'static [GroupColor] {
        &[
            GroupColor::Grey,
            GroupColor::Blue,
            GroupColor::Red,
            GroupColor::Yellow,
            GroupColor::Green,
            GroupColor::Pink,
            GroupColor::Purple,
            GroupColor::Cyan,
        ]
    }

    pub fn rgb(self) -> [u8; 3] {
        match self {
            GroupColor::Grey => [154, 160, 166],
            GroupColor::Blue => [138, 180, 248],
            GroupColor::Red => [242, 139, 130],
            GroupColor::Yellow => [253, 214, 99],
            GroupColor::Green => [129, 201, 149],
            GroupColor::Pink => [255, 139, 203],
            GroupColor::Purple => [197, 138, 249],
            GroupColor::Cyan => [120, 217, 236],
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            GroupColor::Grey => "grey",
            GroupColor::Blue => "blue",
            GroupColor::Red => "red",
            GroupColor::Yellow => "yellow",
            GroupColor::Green => "green",
            GroupColor::Pink => "pink",
            GroupColor::Purple => "purple",
            GroupColor::Cyan => "cyan",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "blue" => GroupColor::Blue,
            "red" => GroupColor::Red,
            "yellow" => GroupColor::Yellow,
            "green" => GroupColor::Green,
            "pink" => GroupColor::Pink,
            "purple" => GroupColor::Purple,
            "cyan" => GroupColor::Cyan,
            _ => GroupColor::Grey,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TabGroup {
    pub id: Uuid,
    pub title: String,
    pub color: GroupColor,
    pub is_collapsed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TabLifecycle {
    Active,
    Warm,
    Sleeping,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabState {
    pub id: Uuid,
    pub url: String,
    pub title: String,
    pub favicon_bytes: Option<Vec<u8>>,
    pub group_id: Option<Uuid>,
    pub pinned: bool,
    pub is_audible: bool,
    pub pending_web3_tx: bool,
    pub is_loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub scroll_x: f64,
    pub scroll_y: f64,
    pub zoom_factor: f64,
    pub history_stack: Vec<String>,
    pub lifecycle: TabLifecycle,
    #[serde(skip, default = "Instant::now")]
    pub last_active_at: Instant,
}

impl TabState {
    pub fn new(url: impl Into<String>) -> Self {
        let u = url.into();
        Self {
            id: Uuid::new_v4(),
            title: if u.is_empty() {
                "New Tab".to_string()
            } else {
                u.clone()
            },
            history_stack: if u.is_empty() { vec![] } else { vec![u.clone()] },
            url: u,
            favicon_bytes: None,
            group_id: None,
            pinned: false,
            is_audible: false,
            pending_web3_tx: false,
            is_loading: false,
            can_go_back: false,
            can_go_forward: false,
            scroll_x: 0.0,
            scroll_y: 0.0,
            zoom_factor: 1.0,
            lifecycle: TabLifecycle::Active,
            last_active_at: Instant::now(),
        }
    }

    pub fn is_hibernation_exempt(&self, active_tab_id: Option<Uuid>) -> bool {
        Some(self.id) == active_tab_id || self.pinned || self.is_audible || self.pending_web3_tx
    }
}

#[derive(Debug, Clone)]
pub enum ClosedItem {
    Tab { tab: TabState, index: usize },
    Group { group: TabGroup, tabs: Vec<TabState>, start_index: usize },
}

pub struct TabManager {
    pub tabs: Vec<TabState>,
    pub groups: Vec<TabGroup>,
    pub active_tab_id: Option<Uuid>,
    pub max_warm_tabs: usize,
    pub closed_stack: VecDeque<ClosedItem>,
    pub hibernated_queue: Vec<Uuid>,
    session_dirty_since: Option<Instant>,
}

impl Default for TabManager {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_WARM_TABS)
    }
}

impl TabManager {
    pub fn new(max_warm_tabs: usize) -> Self {
        Self {
            tabs: Vec::new(),
            groups: Vec::new(),
            active_tab_id: None,
            max_warm_tabs: max_warm_tabs.clamp(1, 5),
            closed_stack: VecDeque::with_capacity(MAX_CLOSED_STACK),
            hibernated_queue: Vec::new(),
            session_dirty_since: None,
        }
    }

    pub fn set_max_warm_tabs(&mut self, n: usize) {
        self.max_warm_tabs = n.clamp(1, 5);
        self.enforce_hibernation();
    }

    fn mark_dirty(&mut self) {
        if self.session_dirty_since.is_none() {
            self.session_dirty_since = Some(Instant::now());
        }
    }

    pub fn active_tab(&self) -> Option<&TabState> {
        let id = self.active_tab_id?;
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut TabState> {
        let id = self.active_tab_id?;
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub fn open_tab(&mut self, url: impl Into<String>, activate: bool) -> Uuid {
        let mut tab = TabState::new(url);
        let id = tab.id;
        tab.lifecycle = if activate {
            TabLifecycle::Active
        } else {
            TabLifecycle::Warm
        };
        self.tabs.push(tab);
        if activate || self.active_tab_id.is_none() {
            self.activate_tab(id);
        } else {
            self.enforce_hibernation();
        }
        self.mark_dirty();
        id
    }

    /// Activates a tab, waking it from Sleeping if needed, and enforces the N-tab warm limit.
    /// Returns true if the tab was previously Sleeping and needs WebView2 recreation + scroll restore.
    pub fn activate_tab(&mut self, id: Uuid) -> bool {
        let mut woke_from_sleep = false;
        let now = Instant::now();
        for tab in &mut self.tabs {
            if tab.id == id {
                if tab.lifecycle == TabLifecycle::Sleeping {
                    woke_from_sleep = true;
                }
                tab.lifecycle = TabLifecycle::Active;
                tab.last_active_at = now;
            } else if tab.lifecycle == TabLifecycle::Active {
                tab.lifecycle = TabLifecycle::Warm;
            }
        }
        if self.tabs.iter().any(|t| t.id == id) {
            self.active_tab_id = Some(id);
        }
        self.enforce_hibernation();
        self.mark_dirty();
        woke_from_sleep
    }

    /// Enforces that at most `max_warm_tabs` non-exempt tabs remain Active/Warm in memory.
    /// Returns IDs of tabs newly transitioned to Sleeping.
    pub fn enforce_hibernation(&mut self) -> Vec<Uuid> {
        let active_id = self.active_tab_id;
        let mut candidates: Vec<(usize, Instant)> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| t.lifecycle != TabLifecycle::Sleeping && !t.is_hibernation_exempt(active_id))
            .map(|(idx, t)| (idx, t.last_active_at))
            .collect();

        // Keep active tab + up to (max_warm_tabs - 1) most recently used non-exempt warm tabs
        let allowed_non_exempt_warm = self.max_warm_tabs.saturating_sub(1);
        if candidates.len() <= allowed_non_exempt_warm {
            return Vec::new();
        }

        // Sort oldest first
        candidates.sort_by_key(|&(_, ts)| ts);
        let to_sleep_count = candidates.len() - allowed_non_exempt_warm;
        let mut slept = Vec::with_capacity(to_sleep_count);
        for &(idx, _) in candidates.iter().take(to_sleep_count) {
            self.tabs[idx].lifecycle = TabLifecycle::Sleeping;
            let tid = self.tabs[idx].id;
            slept.push(tid);
            self.hibernated_queue.push(tid);
        }
        slept
    }

    /// Closes a tab. If `respect_pin` is true (e.g. Ctrl+W), pinned tabs are NOT closed.
    pub fn close_tab(&mut self, id: Uuid, respect_pin: bool) -> bool {
        let Some(idx) = self.tabs.iter().position(|t| t.id == id) else {
            return false;
        };
        if respect_pin && self.tabs[idx].pinned {
            return false;
        }
        let mut removed = self.tabs.remove(idx);
        removed.lifecycle = TabLifecycle::Sleeping;
        if self.closed_stack.len() >= MAX_CLOSED_STACK {
            self.closed_stack.pop_front();
        }
        self.closed_stack.push_back(ClosedItem::Tab {
            tab: removed,
            index: idx,
        });

        if self.active_tab_id == Some(id) {
            if self.tabs.is_empty() {
                self.active_tab_id = None;
            } else {
                let next_idx = idx.min(self.tabs.len() - 1);
                let next_id = self.tabs[next_idx].id;
                self.activate_tab(next_id);
            }
        }
        self.mark_dirty();
        true
    }

    /// Duplicates a tab immediately to the right (Alt+Shift+D).
    pub fn duplicate_tab(&mut self, id: Uuid) -> Option<Uuid> {
        let idx = self.tabs.iter().position(|t| t.id == id)?;
        let src = &self.tabs[idx];
        let mut copy = TabState::new(src.url.clone());
        copy.title = src.title.clone();
        copy.group_id = src.group_id;
        copy.zoom_factor = src.zoom_factor;
        let new_id = copy.id;
        self.tabs.insert(idx + 1, copy);
        self.activate_tab(new_id);
        self.mark_dirty();
        Some(new_id)
    }

    pub fn toggle_pin(&mut self, id: Uuid) {
        if let Some(idx) = self.tabs.iter().position(|t| t.id == id) {
            self.tabs[idx].pinned = !self.tabs[idx].pinned;
            let pinned = self.tabs[idx].pinned;
            // Keep pinned tabs grouped on the left
            if pinned {
                let tab = self.tabs.remove(idx);
                let insert_at = self.tabs.iter().take_while(|t| t.pinned).count();
                self.tabs.insert(insert_at, tab);
            }
            self.mark_dirty();
        }
    }

    /// Restores the most recently closed tab or group (Ctrl+Shift+T).
    pub fn restore_closed(&mut self) -> Option<Uuid> {
        let item = self.closed_stack.pop_back()?;
        match item {
            ClosedItem::Tab { mut tab, index } => {
                let id = tab.id;
                tab.lifecycle = TabLifecycle::Active;
                let pos = index.min(self.tabs.len());
                self.tabs.insert(pos, tab);
                self.activate_tab(id);
                self.mark_dirty();
                Some(id)
            }
            ClosedItem::Group {
                group,
                tabs,
                start_index,
            } => {
                let mut pos = start_index.min(self.tabs.len());
                let mut first_id = None;
                self.groups.push(group);
                for mut t in tabs {
                    if first_id.is_none() {
                        first_id = Some(t.id);
                    }
                    t.lifecycle = TabLifecycle::Warm;
                    self.tabs.insert(pos, t);
                    pos += 1;
                }
                if let Some(id) = first_id {
                    self.activate_tab(id);
                }
                self.mark_dirty();
                first_id
            }
        }
    }

    pub fn create_group_from_tab(&mut self, tab_id: Uuid, title: String, color: GroupColor) -> Option<Uuid> {
        let tab = self.tabs.iter_mut().find(|t| t.id == tab_id)?;
        let group = TabGroup {
            id: Uuid::new_v4(),
            title,
            color,
            is_collapsed: false,
        };
        let gid = group.id;
        tab.group_id = Some(gid);
        self.groups.push(group);
        self.mark_dirty();
        Some(gid)
    }

    pub fn toggle_group_collapse(&mut self, group_id: Uuid) {
        if let Some(g) = self.groups.iter_mut().find(|g| g.id == group_id) {
            g.is_collapsed = !g.is_collapsed;
            self.mark_dirty();
        }
    }

    pub fn ungroup_tabs(&mut self, group_id: Uuid) {
        for t in &mut self.tabs {
            if t.group_id == Some(group_id) {
                t.group_id = None;
            }
        }
        self.groups.retain(|g| g.id != group_id);
        self.mark_dirty();
    }

    pub fn close_group(&mut self, group_id: Uuid) {
        let Some(g_idx) = self.groups.iter().position(|g| g.id == group_id) else {
            return;
        };
        let group = self.groups.remove(g_idx);
        let start_index = self
            .tabs
            .iter()
            .position(|t| t.group_id == Some(group_id))
            .unwrap_or(0);
        let mut removed_tabs = Vec::new();
        let mut i = 0;
        while i < self.tabs.len() {
            if self.tabs[i].group_id == Some(group_id) {
                let mut t = self.tabs.remove(i);
                t.lifecycle = TabLifecycle::Sleeping;
                removed_tabs.push(t);
            } else {
                i += 1;
            }
        }
        if !removed_tabs.is_empty() {
            if self.closed_stack.len() >= MAX_CLOSED_STACK {
                self.closed_stack.pop_front();
            }
            self.closed_stack.push_back(ClosedItem::Group {
                group,
                tabs: removed_tabs,
                start_index,
            });
        }
        if let Some(active) = self.active_tab_id {
            if !self.tabs.iter().any(|t| t.id == active) {
                self.active_tab_id = self.tabs.first().map(|t| t.id);
                if let Some(id) = self.active_tab_id {
                    self.activate_tab(id);
                }
            }
        }
        self.mark_dirty();
    }

    /// Drag-and-drop move tab to a new index and optional group.
    pub fn move_tab(&mut self, tab_id: Uuid, target_index: usize, new_group_id: Option<Uuid>) {
        let Some(from_idx) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        let mut tab = self.tabs.remove(from_idx);
        tab.group_id = new_group_id;
        let to_idx = target_index.min(self.tabs.len());
        self.tabs.insert(to_idx, tab);
        self.mark_dirty();
    }

    pub fn next_tab(&mut self) {
        if self.tabs.is_empty() {
            return;
        }
        let cur = self
            .active_tab_id
            .and_then(|id| self.tabs.iter().position(|t| t.id == id))
            .unwrap_or(0);
        let next = (cur + 1) % self.tabs.len();
        let id = self.tabs[next].id;
        self.activate_tab(id);
    }

    pub fn prev_tab(&mut self) {
        if self.tabs.is_empty() {
            return;
        }
        let cur = self
            .active_tab_id
            .and_then(|id| self.tabs.iter().position(|t| t.id == id))
            .unwrap_or(0);
        let prev = if cur == 0 { self.tabs.len() - 1 } else { cur - 1 };
        let id = self.tabs[prev].id;
        self.activate_tab(id);
    }

    pub fn flush_session_if_due(&mut self, storage: &StorageManager) {
        let Some(since) = self.session_dirty_since else {
            return;
        };
        if since.elapsed() < SESSION_DEBOUNCE {
            return;
        }
        self.save_session_now(storage);
    }

    pub fn save_session_now(&mut self, storage: &StorageManager) {
        let stored_groups: Vec<StoredTabGroup> = self
            .groups
            .iter()
            .enumerate()
            .map(|(i, g)| StoredTabGroup {
                id: g.id.to_string(),
                title: Some(g.title.clone()),
                color: g.color.as_str().to_string(),
                collapsed: g.is_collapsed,
                position: i as i64,
            })
            .collect();

        let stored_tabs: Vec<StoredSessionTab> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| StoredSessionTab {
                id: t.id.to_string(),
                group_id: t.group_id.map(|g| g.to_string()),
                url: t.url.clone(),
                title: Some(t.title.clone()),
                pinned: t.pinned,
                scroll_x: t.scroll_x,
                scroll_y: t.scroll_y,
                zoom: t.zoom_factor,
                position: i as i64,
                is_active: Some(t.id) == self.active_tab_id,
            })
            .collect();

        if let Err(e) = storage.save_session(&stored_groups, &stored_tabs) {
            tracing::warn!("Failed to save session: {}", e);
        } else {
            self.session_dirty_since = None;
        }
    }

    pub fn restore_session(&mut self, storage: &StorageManager) -> bool {
        let Ok((groups, tabs)) = storage.load_session() else {
            return false;
        };
        if tabs.is_empty() {
            return false;
        }
        self.groups = groups
            .into_iter()
            .filter_map(|g| {
                Some(TabGroup {
                    id: Uuid::parse_str(&g.id).ok()?,
                    title: g.title.unwrap_or_default(),
                    color: GroupColor::from_str(&g.color),
                    is_collapsed: g.collapsed,
                })
            })
            .collect();

        self.tabs.clear();
        let mut active_id = None;
        for t in tabs {
            let id = Uuid::parse_str(&t.id).unwrap_or_else(|_| Uuid::new_v4());
            if t.is_active {
                active_id = Some(id);
            }
            let mut tab = TabState::new(t.url);
            tab.id = id;
            tab.title = t.title.unwrap_or_else(|| tab.url.clone());
            tab.group_id = t.group_id.and_then(|s| Uuid::parse_str(&s).ok());
            tab.pinned = t.pinned;
            tab.scroll_x = t.scroll_x;
            tab.scroll_y = t.scroll_y;
            tab.zoom_factor = t.zoom;
            tab.lifecycle = TabLifecycle::Sleeping;
            self.tabs.push(tab);
        }
        let target = active_id.or_else(|| self.tabs.first().map(|t| t.id));
        if let Some(id) = target {
            self.activate_tab(id);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hibernation_respects_limit_and_exemptions() {
        let mut mgr = TabManager::new(3);
        let t1 = mgr.open_tab("https://example.com/1", true);
        mgr.tabs.iter_mut().find(|t| t.id == t1).unwrap().pinned = true;
        let t2 = mgr.open_tab("https://example.com/2", true);
        mgr.tabs.iter_mut().find(|t| t.id == t2).unwrap().is_audible = true;
        let t3 = mgr.open_tab("https://example.com/3", true);
        let t4 = mgr.open_tab("https://example.com/4", true);
        let t5 = mgr.open_tab("https://example.com/5", true);
        let t6 = mgr.open_tab("https://example.com/6", true);
        mgr.enforce_hibernation();

        // t1 (pinned), t2 (audible), t6 (active) must NOT be sleeping
        assert_ne!(mgr.tabs.iter().find(|t| t.id == t1).unwrap().lifecycle, TabLifecycle::Sleeping);
        assert_ne!(mgr.tabs.iter().find(|t| t.id == t2).unwrap().lifecycle, TabLifecycle::Sleeping);
        assert_eq!(mgr.tabs.iter().find(|t| t.id == t6).unwrap().lifecycle, TabLifecycle::Active);
        // t3 and t4 are older non-exempt tabs, at least one should be sleeping
        let sleeping_count = mgr.tabs.iter().filter(|t| t.lifecycle == TabLifecycle::Sleeping).count();
        assert!(sleeping_count >= 1);
        let _ = (t3, t4);
    }

    #[test]
    fn duplicate_pin_and_restore_closed() {
        let mut mgr = TabManager::new(3);
        let t1 = mgr.open_tab("https://uniswap.org", true);
        let t2 = mgr.duplicate_tab(t1).unwrap();
        assert_eq!(mgr.tabs.len(), 2);
        assert_eq!(mgr.tabs[1].url, "https://uniswap.org");

        mgr.toggle_pin(t2);
        assert!(!mgr.close_tab(t2, true)); // Ctrl+W does not close pinned tab
        assert!(mgr.close_tab(t2, false)); // Explicit close works
        assert_eq!(mgr.tabs.len(), 1);

        let restored = mgr.restore_closed().unwrap();
        assert_eq!(restored, t2);
        assert_eq!(mgr.tabs.len(), 2);
    }
}
