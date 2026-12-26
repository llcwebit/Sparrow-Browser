pub mod models;

use chrono::Utc;
use models::*;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, StorageError>;

#[derive(Clone)]
pub struct StorageManager {
    conn: Arc<Mutex<Connection>>,
    db_path: PathBuf,
}

impl StorageManager {
    /// Resolves the database path according to portable.flag or %LOCALAPPDATA%/SparrowBrowser/UserData/browser.db.
    pub fn resolve_user_data_dir() -> PathBuf {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if dir.join("portable.flag").exists() {
                    return dir.join("data");
                }
            }
        }
        if Path::new("portable.flag").exists() {
            return PathBuf::from("./data");
        }
        let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("SparrowBrowser").join("UserData")
    }

    pub fn open_default() -> Result<Self> {
        let dir = Self::resolve_user_data_dir();
        std::fs::create_dir_all(&dir)?;
        Self::open(dir.join("browser.db"))
    }

    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        let db_path = path.as_ref().to_path_buf();
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(&db_path)?;
        let mgr = Self {
            conn: Arc::new(Mutex::new(conn)),
            db_path,
        };
        mgr.init_pragmas_and_schema()?;
        Ok(mgr)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let mgr = Self {
            conn: Arc::new(Mutex::new(conn)),
            db_path: PathBuf::from(":memory:"),
        };
        mgr.init_pragmas_and_schema()?;
        Ok(mgr)
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    fn init_pragmas_and_schema(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                url TEXT NOT NULL UNIQUE,
                title TEXT,
                favicon BLOB,
                visit_count INTEGER NOT NULL DEFAULT 1,
                last_visit_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_history_last_visit ON history(last_visit_at DESC);

            CREATE VIRTUAL TABLE IF NOT EXISTS history_fts USING fts5(
                url,
                title,
                content='history',
                content_rowid='id'
            );

            CREATE TRIGGER IF NOT EXISTS history_ai AFTER INSERT ON history BEGIN
                INSERT INTO history_fts(rowid, url, title)
                VALUES (new.id, new.url, COALESCE(new.title, ''));
            END;

            CREATE TRIGGER IF NOT EXISTS history_ad AFTER DELETE ON history BEGIN
                INSERT INTO history_fts(history_fts, rowid, url, title)
                VALUES ('delete', old.id, old.url, COALESCE(old.title, ''));
            END;

            CREATE TRIGGER IF NOT EXISTS history_au AFTER UPDATE ON history BEGIN
                INSERT INTO history_fts(history_fts, rowid, url, title)
                VALUES ('delete', old.id, old.url, COALESCE(old.title, ''));
                INSERT INTO history_fts(rowid, url, title)
                VALUES (new.id, new.url, COALESCE(new.title, ''));
            END;

            CREATE TABLE IF NOT EXISTS bookmarks (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                parent_id INTEGER,
                title TEXT NOT NULL,
                url TEXT,
                is_folder INTEGER NOT NULL,
                position INTEGER NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_bookmarks_parent_pos ON bookmarks(parent_id, position);

            CREATE TABLE IF NOT EXISTS tab_groups (
                id TEXT PRIMARY KEY,
                title TEXT,
                color TEXT NOT NULL,
                collapsed INTEGER NOT NULL DEFAULT 0,
                position INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS session_tabs (
                id TEXT PRIMARY KEY,
                group_id TEXT,
                url TEXT NOT NULL,
                title TEXT,
                pinned INTEGER NOT NULL DEFAULT 0,
                scroll_x REAL DEFAULT 0,
                scroll_y REAL DEFAULT 0,
                zoom REAL DEFAULT 1.0,
                position INTEGER NOT NULL,
                is_active INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS downloads (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                url TEXT NOT NULL,
                file_path TEXT NOT NULL,
                total_bytes INTEGER,
                received_bytes INTEGER DEFAULT 0,
                state TEXT NOT NULL,
                started_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS web3_accounts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                label TEXT NOT NULL,
                address TEXT NOT NULL UNIQUE,
                encrypted_secret BLOB NOT NULL,
                salt BLOB NOT NULL,
                nonce BLOB NOT NULL,
                active_chain_id INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS web3_networks (
                chain_id INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                rpc_url TEXT NOT NULL,
                symbol TEXT NOT NULL,
                explorer_url TEXT
            );
            ",
        )?;

        // Seed default EVM networks if empty
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM web3_networks", [], |r| r.get(0))?;
        if count == 0 {
            let defaults = [
                (1i64, "Ethereum Mainnet", "https://eth.llamarpc.com", "ETH", Some("https://etherscan.io")),
                (56, "BNB Smart Chain", "https://bsc-dataseed.binance.org", "BNB", Some("https://bscscan.com")),
                (137, "Polygon", "https://polygon-rpc.com", "POL", Some("https://polygonscan.com")),
                (42161, "Arbitrum One", "https://arb1.arbitrum.io/rpc", "ETH", Some("https://arbiscan.io")),
                (10, "Optimism", "https://mainnet.optimism.io", "ETH", Some("https://optimistic.etherscan.io")),
                (8453, "Base", "https://mainnet.base.org", "ETH", Some("https://basescan.org")),
                (11155111, "Sepolia Testnet", "https://rpc.sepolia.org", "ETH", Some("https://sepolia.etherscan.io")),
                (84532, "Base Sepolia", "https://sepolia.base.org", "ETH", Some("https://sepolia.basescan.org")),
            ];
            for (cid, name, rpc, sym, exp) in defaults {
                conn.execute(
                    "INSERT OR IGNORE INTO web3_networks (chain_id, name, rpc_url, symbol, explorer_url) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![cid, name, rpc, sym, exp],
                )?;
            }
        }
        Ok(())
    }

    // --- Settings ---
    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        let val = conn
            .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get(0))
            .optional()?;
        Ok(val)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    // --- History & FTS5 ---
    pub fn record_visit(&self, url: &str, title: Option<&str>, favicon: Option<&[u8]>) -> Result<()> {
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO history (url, title, favicon, visit_count, last_visit_at)
             VALUES (?1, ?2, ?3, 1, ?4)
             ON CONFLICT(url) DO UPDATE SET
               title = COALESCE(excluded.title, history.title),
               favicon = COALESCE(excluded.favicon, history.favicon),
               visit_count = history.visit_count + 1,
               last_visit_at = excluded.last_visit_at",
            params![url, title, favicon, now],
        )?;
        Ok(())
    }

    pub fn list_history(&self, query: Option<&str>, limit: usize) -> Result<Vec<HistoryEntry>> {
        let conn = self.conn.lock().unwrap();
        let mut out = Vec::new();
        if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
            let fts_query = format!("\"{}\"*", q.replace('"', "\"\""));
            let mut stmt = conn.prepare(
                "SELECT h.id, h.url, h.title, h.favicon, h.visit_count, h.last_visit_at
                 FROM history_fts f
                 JOIN history h ON h.id = f.rowid
                 WHERE history_fts MATCH ?1
                 ORDER BY h.last_visit_at DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![fts_query, limit as i64], |r| {
                Ok(HistoryEntry {
                    id: r.get(0)?,
                    url: r.get(1)?,
                    title: r.get(2)?,
                    favicon: r.get(3)?,
                    visit_count: r.get(4)?,
                    last_visit_at: r.get(5)?,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, url, title, favicon, visit_count, last_visit_at
                 FROM history
                 ORDER BY last_visit_at DESC
                 LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![limit as i64], |r| {
                Ok(HistoryEntry {
                    id: r.get(0)?,
                    url: r.get(1)?,
                    title: r.get(2)?,
                    favicon: r.get(3)?,
                    visit_count: r.get(4)?,
                    last_visit_at: r.get(5)?,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
        }
        Ok(out)
    }

    pub fn delete_history_entry(&self, id: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM history WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn clear_history(&self, range: HistoryClearRange) -> Result<()> {
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().unwrap();
        match range {
            HistoryClearRange::AllTime => {
                conn.execute("DELETE FROM history", [])?;
            }
            _ => {
                let seconds = match range {
                    HistoryClearRange::LastHour => 3600,
                    HistoryClearRange::Last24Hours => 86400,
                    HistoryClearRange::Last7Days => 7 * 86400,
                    HistoryClearRange::Last4Weeks => 28 * 86400,
                    HistoryClearRange::AllTime => 0,
                };
                conn.execute(
                    "DELETE FROM history WHERE last_visit_at >= ?1",
                    params![now - seconds],
                )?;
            }
        }
        Ok(())
    }

    /// Omnibox predictive autocomplete combining bookmarks and FTS5 history ranked by frequency & recency.
    pub fn omnibox_suggest(&self, prefix: &str, limit: usize) -> Result<Vec<OmniboxSuggestion>> {
        let q = prefix.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock().unwrap();
        let mut results = Vec::new();
        let like_pat = format!("%{}%", q);

        // Bookmarks first
        {
            let mut stmt = conn.prepare(
                "SELECT title, url FROM bookmarks
                 WHERE is_folder = 0 AND url IS NOT NULL AND (url LIKE ?1 OR title LIKE ?1)
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![like_pat, limit as i64], |r| {
                Ok(OmniboxSuggestion {
                    title: r.get(0)?,
                    url: r.get(1)?,
                    is_bookmark: true,
                    score: 1000.0,
                })
            })?;
            for row in rows {
                results.push(row?);
            }
        }

        // FTS5 history ranked by visit_count and recency
        let fts_query = format!("\"{}\"*", q.replace('"', "\"\""));
        let now = Utc::now().timestamp() as f64;
        {
            let mut stmt = conn.prepare(
                "SELECT h.url, COALESCE(h.title, h.url), h.visit_count, h.last_visit_at
                 FROM history_fts f
                 JOIN history h ON h.id = f.rowid
                 WHERE history_fts MATCH ?1
                 ORDER BY (h.visit_count * 10.0) + (1.0 / MAX(1.0, (?2 - h.last_visit_at) / 3600.0)) DESC
                 LIMIT ?3",
            )?;
            let rows = stmt.query_map(params![fts_query, now, limit as i64], |r| {
                let url: String = r.get(0)?;
                let title: String = r.get(1)?;
                let visits: i64 = r.get(2)?;
                let last_visit: i64 = r.get(3)?;
                let age_hours = ((now - last_visit as f64) / 3600.0).max(1.0);
                let score = (visits as f64) * 10.0 + (100.0 / age_hours);
                Ok(OmniboxSuggestion {
                    url,
                    title,
                    is_bookmark: false,
                    score,
                })
            })?;
            for row in rows {
                let item = row?;
                if !results.iter().any(|r| r.url == item.url) {
                    results.push(item);
                }
            }
        }

        results.truncate(limit);
        Ok(results)
    }

    // --- Bookmarks & Netscape HTML Import/Export ---
    pub fn add_bookmark(&self, parent_id: Option<i64>, title: &str, url: Option<&str>, is_folder: bool) -> Result<i64> {
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().unwrap();
        let pos: i64 = conn.query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM bookmarks WHERE parent_id IS ?1",
            params![parent_id],
            |r| r.get(0),
        )?;
        conn.execute(
            "INSERT INTO bookmarks (parent_id, title, url, is_folder, position, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![parent_id, title, url, is_folder as i64, pos, now],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_bookmarks(&self, parent_id: Option<i64>) -> Result<Vec<BookmarkEntry>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, parent_id, title, url, is_folder, position, created_at
             FROM bookmarks
             WHERE parent_id IS ?1
             ORDER BY position ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![parent_id], |r| {
            Ok(BookmarkEntry {
                id: r.get(0)?,
                parent_id: r.get(1)?,
                title: r.get(2)?,
                url: r.get(3)?,
                is_folder: r.get::<_, i64>(4)? != 0,
                position: r.get(5)?,
                created_at: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn is_bookmarked(&self, url: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let found: Option<i64> = conn
            .query_row(
                "SELECT id FROM bookmarks WHERE is_folder = 0 AND url = ?1 LIMIT 1",
                params![url],
                |r| r.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    pub fn remove_bookmark_by_url(&self, url: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM bookmarks WHERE is_folder = 0 AND url = ?1", params![url])?;
        Ok(())
    }

    pub fn delete_bookmark(&self, id: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM bookmarks WHERE parent_id = ?1", params![id])?;
        conn.execute("DELETE FROM bookmarks WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn export_bookmarks_netscape_html(&self) -> Result<String> {
        let mut html = String::from(
            "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n\
             <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n\
             <TITLE>Bookmarks</TITLE>\n\
             <H1>Bookmarks</H1>\n<DL><p>\n",
        );
        self.write_bookmark_children_html(None, &mut html, 1)?;
        html.push_str("</DL><p>\n");
        Ok(html)
    }

    fn write_bookmark_children_html(&self, parent_id: Option<i64>, out: &mut String, depth: usize) -> Result<()> {
        let items = self.list_bookmarks(parent_id)?;
        let indent = "  ".repeat(depth);
        for item in items {
            if item.is_folder {
                out.push_str(&format!("{indent}<DT><H3>{}</H3>\n{indent}<DL><p>\n", escape_html(&item.title)));
                self.write_bookmark_children_html(Some(item.id), out, depth + 1)?;
                out.push_str(&format!("{indent}</DL><p>\n"));
            } else if let Some(url) = item.url {
                out.push_str(&format!(
                    "{indent}<DT><A HREF=\"{}\" ADD_DATE=\"{}\">{}</A>\n",
                    escape_html(&url),
                    item.created_at,
                    escape_html(&item.title)
                ));
            }
        }
        Ok(())
    }

    pub fn import_bookmarks_netscape_html(&self, html: &str) -> Result<usize> {
        let mut count = 0;
        let mut folder_stack: Vec<Option<i64>> = vec![None];
        for line in html.lines() {
            let trimmed = line.trim();
            let upper = trimmed.to_ascii_uppercase();
            if upper.contains("<H3") {
                if let Some(title) = extract_tag_text(trimmed, "H3") {
                    let parent = *folder_stack.last().unwrap_or(&None);
                    let id = self.add_bookmark(parent, &title, None, true)?;
                    folder_stack.push(Some(id));
                }
            } else if upper.starts_with("</DL>") && folder_stack.len() > 1 {
                folder_stack.pop();
            } else if upper.contains("<A ") {
                if let (Some(href), Some(title)) = (extract_attr(trimmed, "HREF"), extract_tag_text(trimmed, "A")) {
                    let parent = *folder_stack.last().unwrap_or(&None);
                    self.add_bookmark(parent, &title, Some(&href), false)?;
                    count += 1;
                }
            }
        }
        Ok(count)
    }

    // --- Session & Tab Groups ---
    pub fn save_session(&self, groups: &[StoredTabGroup], tabs: &[StoredSessionTab]) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM session_tabs", [])?;
        tx.execute("DELETE FROM tab_groups", [])?;

        for g in groups {
            tx.execute(
                "INSERT INTO tab_groups (id, title, color, collapsed, position) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![g.id, g.title, g.color, g.collapsed as i64, g.position],
            )?;
        }
        for t in tabs {
            tx.execute(
                "INSERT INTO session_tabs (id, group_id, url, title, pinned, scroll_x, scroll_y, zoom, position, is_active)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    t.id,
                    t.group_id,
                    t.url,
                    t.title,
                    t.pinned as i64,
                    t.scroll_x,
                    t.scroll_y,
                    t.zoom,
                    t.position,
                    t.is_active as i64
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load_session(&self) -> Result<(Vec<StoredTabGroup>, Vec<StoredSessionTab>)> {
        let conn = self.conn.lock().unwrap();
        let mut groups = Vec::new();
        {
            let mut stmt = conn.prepare("SELECT id, title, color, collapsed, position FROM tab_groups ORDER BY position ASC")?;
            let rows = stmt.query_map([], |r| {
                Ok(StoredTabGroup {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    color: r.get(2)?,
                    collapsed: r.get::<_, i64>(3)? != 0,
                    position: r.get(4)?,
                })
            })?;
            for r in rows {
                groups.push(r?);
            }
        }
        let mut tabs = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT id, group_id, url, title, pinned, scroll_x, scroll_y, zoom, position, is_active
                 FROM session_tabs ORDER BY position ASC",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(StoredSessionTab {
                    id: r.get(0)?,
                    group_id: r.get(1)?,
                    url: r.get(2)?,
                    title: r.get(3)?,
                    pinned: r.get::<_, i64>(4)? != 0,
                    scroll_x: r.get(5)?,
                    scroll_y: r.get(6)?,
                    zoom: r.get(7)?,
                    position: r.get(8)?,
                    is_active: r.get::<_, i64>(9)? != 0,
                })
            })?;
            for r in rows {
                tabs.push(r?);
            }
        }
        Ok((groups, tabs))
    }

    // --- Downloads ---
    pub fn insert_download(&self, url: &str, file_path: &str, total_bytes: Option<i64>) -> Result<i64> {
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO downloads (url, file_path, total_bytes, received_bytes, state, started_at)
             VALUES (?1, ?2, ?3, 0, 'in_progress', ?4)",
            params![url, file_path, total_bytes, now],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn update_download_progress(&self, id: i64, received_bytes: i64, state: DownloadState) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE downloads SET received_bytes = ?1, state = ?2 WHERE id = ?3",
            params![received_bytes, state.as_str(), id],
        )?;
        Ok(())
    }

    pub fn list_downloads(&self) -> Result<Vec<DownloadEntry>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, url, file_path, total_bytes, received_bytes, state, started_at
             FROM downloads ORDER BY started_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            let state_str: String = r.get(5)?;
            Ok(DownloadEntry {
                id: r.get(0)?,
                url: r.get(1)?,
                file_path: r.get(2)?,
                total_bytes: r.get(3)?,
                received_bytes: r.get(4)?,
                state: DownloadState::from_str(&state_str),
                started_at: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // --- Web3 Accounts & Networks ---
    pub fn list_web3_networks(&self) -> Result<Vec<Web3NetworkRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT chain_id, name, rpc_url, symbol, explorer_url FROM web3_networks ORDER BY chain_id ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Web3NetworkRecord {
                chain_id: r.get(0)?,
                name: r.get(1)?,
                rpc_url: r.get(2)?,
                symbol: r.get(3)?,
                explorer_url: r.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn upsert_web3_network(&self, net: &Web3NetworkRecord) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO web3_networks (chain_id, name, rpc_url, symbol, explorer_url)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(chain_id) DO UPDATE SET
               name = excluded.name,
               rpc_url = excluded.rpc_url,
               symbol = excluded.symbol,
               explorer_url = excluded.explorer_url",
            params![net.chain_id, net.name, net.rpc_url, net.symbol, net.explorer_url],
        )?;
        Ok(())
    }

    pub fn save_web3_account(
        &self,
        label: &str,
        address: &str,
        encrypted_secret: &[u8],
        salt: &[u8],
        nonce: &[u8],
        active_chain_id: i64,
    ) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO web3_accounts (label, address, encrypted_secret, salt, nonce, active_chain_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(address) DO UPDATE SET
               label = excluded.label,
               encrypted_secret = excluded.encrypted_secret,
               salt = excluded.salt,
               nonce = excluded.nonce,
               active_chain_id = excluded.active_chain_id",
            params![label, address, encrypted_secret, salt, nonce, active_chain_id],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_web3_accounts(&self) -> Result<Vec<Web3AccountRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, label, address, encrypted_secret, salt, nonce, active_chain_id FROM web3_accounts ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Web3AccountRecord {
                id: r.get(0)?,
                label: r.get(1)?,
                address: r.get(2)?,
                encrypted_secret: r.get(3)?,
                salt: r.get(4)?,
                nonce: r.get(5)?,
                active_chain_id: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn update_web3_account_chain(&self, address: &str, chain_id: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE web3_accounts SET active_chain_id = ?1 WHERE address = ?2",
            params![chain_id, address],
        )?;
        Ok(())
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn extract_tag_text(line: &str, tag: &str) -> Option<String> {
    let open = format!("<{}", tag);
    let close = format!("</{}>", tag);
    let upper = line.to_ascii_uppercase();
    let start_tag = upper.find(&open)?;
    let gt = line[start_tag..].find('>')? + start_tag + 1;
    let end = upper[gt..].find(&close)? + gt;
    Some(line[gt..end].trim().to_string())
}

fn extract_attr(line: &str, attr: &str) -> Option<String> {
    let needle = format!("{}=", attr);
    let upper = line.to_ascii_uppercase();
    let idx = upper.find(&needle)? + needle.len();
    let rest = line[idx..].trim_start();
    if let Some(stripped) = rest.strip_prefix('"') {
        let end = stripped.find('"')?;
        Some(stripped[..end].to_string())
    } else if let Some(stripped) = rest.strip_prefix('\'') {
        let end = stripped.find('\'')?;
        Some(stripped[..end].to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_fts5_and_omnibox_work() {
        let db = StorageManager::open_in_memory().unwrap();
        db.record_visit("https://uniswap.org", Some("Uniswap Interface"), None).unwrap();
        db.record_visit("https://github.com/llcwebit/Sparrow-Browser", Some("Sparrow Browser"), None).unwrap();

        let results = db.list_history(Some("Sparrow"), 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].url, "https://github.com/llcwebit/Sparrow-Browser");

        let suggestions = db.omnibox_suggest("uni", 5).unwrap();
        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].url, "https://uniswap.org");
    }

    #[test]
    fn bookmarks_netscape_roundtrip() {
        let db = StorageManager::open_in_memory().unwrap();
        let folder = db.add_bookmark(None, "Web3", None, true).unwrap();
        db.add_bookmark(Some(folder), "Uniswap", Some("https://app.uniswap.org"), false).unwrap();

        let html = db.export_bookmarks_netscape_html().unwrap();
        assert!(html.contains("https://app.uniswap.org"));

        let db2 = StorageManager::open_in_memory().unwrap();
        let imported = db2.import_bookmarks_netscape_html(&html).unwrap();
        assert_eq!(imported, 1);
    }

    #[test]
    fn default_web3_networks_seeded() {
        let db = StorageManager::open_in_memory().unwrap();
        let nets = db.list_web3_networks().unwrap();
        assert!(nets.iter().any(|n| n.chain_id == 1 && n.name == "Ethereum Mainnet"));
        assert!(nets.iter().any(|n| n.chain_id == 11155111));
        assert!(nets.iter().any(|n| n.chain_id == 84532));
    }
}
