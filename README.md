# Sparrow Browser

[English](README.md) | [Українська](README.uk.md)

**Sparrow Browser** is a fast, ultra-lightweight desktop web browser written in **Rust** (native UI via `eframe`/`egui` + system **Edge WebView2** rendering engine) with built-in **Web3** (`EIP-1193` & `EIP-6963`) support and extreme optimization for low-end hardware.

---

## Key Features

- **100% Native Rust UI + Edge WebView2**: Zero Electron, Node.js, or CEF overhead. Single `CoreWebView2Environment` with low-end device optimization flags (`--renderer-process-limit=3`, `--enable-low-end-device-mode`, and optional `--disable-gpu-compositing` compatibility mode).
- **Tab Management & Hibernation (`browser-tabs`)**:
  - Automatic **Tab Hibernation** keeping at most `N` (1..5, default 3) non-exempt tabs warm in memory, preserving `scroll_y`, `zoom_factor`, and `history_stack`.
  - Colored, collapsible **Tab Groups** (`8` Chrome-style colors), drag-and-drop reordering, pinning (`Ctrl+W` protection), duplication (`Alt+Shift+D`), and closed tab stack (`Ctrl+Shift+T`, up to 30 items).
- **Omnibox & SQLite Storage (`browser-storage`)**:
  - SQLite (`WAL` mode) with **FTS5** full-text search for instant omnibox autocomplete.
  - Hierarchical bookmarks with **Netscape HTML** import/export, browsing history with time-range clearing, download manager, and **Incognito mode** (`--incognito` / `Ctrl+Shift+N`).
- **Built-in Web3 Wallet & Ad Blocker (`browser-web3`, `browser-engine`)**:
  - Isolated **EIP-1193** (`window.ethereum`) and **EIP-6963** (`eip6963:announceProvider`) JS bridge over `window.chrome.webview.postMessage` — private keys never touch web page context.
  - **BIP-39 / BIP-32** key derivation, **Argon2id + AES-256-GCM** encrypted storage, `zeroize` memory wiping, and preconfigured EVM networks (Ethereum, BSC, Polygon, Arbitrum, Optimism, Base, Sepolia, Base Sepolia).
  - Built-in **Aho-Corasick** ad & tracker blocker filtering `WebResourceRequested`.
- **Dynamic Localization (`browser-i18n`)**:
  - Instant UI language switching without restart: **Ukrainian (`uk`, default)**, **Russian (`ru`)**, and **English (`en`)**.
- **Auto-Updater & Windows Distribution (`browser-updater`)**:
  - SemVer + SHA-256 verified updates via `latest.json` and `/SILENT /CLOSEAPPLICATIONS`.
  - 64-bit (`x64`) & 32-bit (`x86`) Windows builds (Installer `.exe` & Portable `.zip`), both unsigned and Authenticode-signed.

## Architecture (Cargo Workspace)

- `crates/browser-app` — Entry point, Windows manifest (Per-Monitor DPI v2), `winres`
- `crates/browser-ui` — Native Chrome-style UI, Omnibox, internal `browser://*` pages, Web3 confirmation modal
- `crates/browser-tabs` — `TabManager`, colored `TabGroup`, hibernation, session persistence
- `crates/browser-engine` — WebView2 wrapper, optimization flags, Aho-Corasick ad blocker
- `crates/browser-storage` — SQLite (`WAL`), FTS5 history, Netscape bookmarks, downloads, Web3 tables
- `crates/browser-web3` — BIP-39/BIP-32, Argon2id + AES-256-GCM, EIP-1193/EIP-6963 bridge, EVM JSON-RPC
- `crates/browser-i18n` — Reactive localization (`locales/uk.json`, `locales/ru.json`, `locales/en.json`)
- `crates/browser-updater` — SemVer update check, SHA-256 verification, silent installer launch

## Building & Versioning

```bash
# Run all workspace tests
cargo test --workspace

# Bump version (0.0.1 -> 0.0.2 -> ...)
./scripts/bump-version.sh
```

On Windows (PowerShell):
```powershell
.\scripts\build-windows.ps1 -Arch all
```

---

# Sparrow Browser (Українська)

Повна документація українською мовою доступна у файлі [README.uk.md](README.uk.md).

**Sparrow Browser** — швидкий, надлегкий десктопний веббраузер на **Rust** (нативний UI на `eframe`/`egui` + системний рушій **Edge WebView2**) із вбудованим **Web3**-гаманцем (`EIP-1193` та `EIP-6963`) і глибокою оптимізацією для слабких ПК.

- **Нативний інтерфейс на Rust + Edge WebView2** без Electron/CEF.
- **Усипляння вкладок (Tab Hibernation)**, кольорові групи вкладок, закріплення, дублювання та відновлення сесій.
- **SQLite (WAL + FTS5)** для миттєвого пошуку в омнібоксі, імпорту/експорту закладок Netscape HTML, історії та завантажень.
- **Вбудований Web3-провайдер** (`BIP-39`, `Argon2id + AES-256-GCM`, `zeroize`) та **блокувальник реклами** на основі `Aho-Corasick`.
- **Миттєва локалізація** без перезапуску: українська (`uk`, за замовчуванням), російська (`ru`), англійська (`en`).
- **Збірки для Windows 64-bit (`x64`) та 32-bit (`x86`)**: інсталятори та портативні архіви (звичайні та окремо підписані).
