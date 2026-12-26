# Sparrow Browser

[Українська](README.uk.md) | [English](README.md)

**Sparrow Browser** — це швидкий, надлегкий десктопний веббраузер, написаний на **Rust** (нативний інтерфейс на `eframe`/`egui` + системний рушій рендерингу **Microsoft Edge WebView2**) із вбудованою підтримкою **Web3** (`EIP-1193` та `EIP-6963`) і максимальною оптимізацією для слабкого обладнання.

## Основні можливості

- **100% нативний UI на Rust + Edge WebView2**: жодного Electron, Node.js чи CEF. Єдине оточення `CoreWebView2Environment` з прапорцями оптимізації (`--renderer-process-limit=3`, `--enable-low-end-device-mode`, а також режим сумісності GPU `--disable-gpu-compositing`).
- **Керування вкладками та усипляння (`browser-tabs`)**:
  - Автоматичне **усипляння вкладок (Tab Hibernation)** — у пам'яті утримується не більше `N` (1..5, за замовчуванням 3) неактивних вкладок зі збереженням `scroll_y`, масштабу та історії.
  - Кольорові згортані **групи вкладок** (8 кольорів Chrome), перетягування, закріплення (захист від `Ctrl+W`), дублювання (`Alt+Shift+D`) та відновлення закритих вкладок (`Ctrl+Shift+T`, до 30 елементів).
- **Омнібокс і локальна БД SQLite (`browser-storage`)**:
  - Режим `WAL` та повнотекстовий індекс **FTS5** для миттєвого автодоповнення в адресному рядку.
  - Дерево закладок з імпортом/експортом **Netscape HTML**, історія відвідувань з очищенням за періодом, менеджер завантажень та **режим Інкогніто** (`--incognito` / `Ctrl+Shift+N`).
- **Вбудований Web3-гаманець та блокувальник реклами (`browser-web3`, `browser-engine`)**:
  - Ізольований JS-міст **EIP-1193** (`window.ethereum`) та **EIP-6963** (`eip6963:announceProvider`) через `window.chrome.webview.postMessage` — приватні ключі ніколи не потрапляють у контекст вебсторінки.
  - Генерація/імпорт сід-фраз **BIP-39 / BIP-32**, шифрування **Argon2id + AES-256-GCM**, очищення пам'яті через `zeroize`, попередньо налаштовані мережі EVM (Ethereum, BSC, Polygon, Arbitrum, Optimism, Base, Sepolia, Base Sepolia).
  - Вбудований блокувальник реклами та трекерів на основі **Aho-Corasick**.
- **Динамічна багатомовність (`browser-i18n`)**:
  - Миттєве перемикання мови інтерфейсу без перезапуску: **українська (`uk`, основна)**, **російська (`ru`)**, **англійська (`en`)**.
- **Автооновлення та дистрибуція для Windows (`browser-updater`)**:
  - Перевірка оновлень за SemVer + SHA-256 через `latest.json` і тихе встановлення `/SILENT /CLOSEAPPLICATIONS`.
  - Окремі збірки для **Windows 64-bit (`x64`)** та **32-bit (`x86`)**: інсталятори (`.exe`), портативні архіви (`.zip`) та підписані збірки.

## Структура Cargo Workspace

- `crates/browser-app` — точка входу, маніфест Windows (Per-Monitor DPI v2), `winres`
- `crates/browser-ui` — нативний інтерфейс у стилі Chrome, омнібокс, внутрішні сторінки `browser://*`, модальне вікно Web3
- `crates/browser-tabs` — `TabManager`, кольорові групи, усипляння вкладок, збереження сесій
- `crates/browser-engine` — обгортка WebView2, прапорці оптимізації, блокувальник реклами
- `crates/browser-storage` — SQLite (`WAL`), FTS5, закладки Netscape HTML, завантаження, таблиці Web3
- `crates/browser-web3` — BIP-39/BIP-32, Argon2id + AES-256-GCM, міст EIP-1193/EIP-6963, EVM JSON-RPC
- `crates/browser-i18n` — реактивна локалізація (`locales/uk.json`, `locales/ru.json`, `locales/en.json`)
- `crates/browser-updater` — клієнт автооновлення, перевірка SemVer і SHA-256

## Збірка та версіонування

```bash
# Запуск усіх тестів
cargo test --workspace

# Підвищення версії на 1 (0.0.1 -> 0.0.2 -> ...)
./scripts/bump-version.sh
```

Збірка для Windows (PowerShell):
```powershell
.\scripts\build-windows.ps1 -Arch all
```
