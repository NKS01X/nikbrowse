# Changelog

All notable changes to RustBrowser will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/2.0.0.html).

## [Unreleased]

### Changed

- Redesigned the Deck around persistent browser controls and workspace tabs, with native Chromium website views in the page area.
- Connected real bookmarks, browsing history, downloads, and session recovery to the Deck.
- Added private tabs, site permission prompts, a protected embedded Deck origin, and an Ubuntu package smoke test.

### Added
- **M3 wiring — native tabs**: `TabManager` now owns real `BrowserView`s in the CEF window (one per tab; show/hide on switch, destroy on discard, recreate from snapshot on return). Shell-owned accelerators: `Ctrl+T`/`Ctrl+W`/`Ctrl(+Shift)+Tab`/`Ctrl+1…9` (high priority) and `Ctrl+D` bookmark. Idle-timeout (10 min) and memory-pressure (PSI/`MemAvailable`) discards run on a 60 s maintenance tick posted to the UI thread.
- **M2 wiring — real request blocking**: every resource load passes through a `ResourceRequestHandler` backed by the shared `netfilter` engine, with proper CEF→adblock request-type mapping (`document`, `script`, `image`, … instead of everything being `"other"`). Blocked-request counter printed at exit.
- **M4 wiring — filter-list lifecycle**: `listupdater` now caches the downloaded list atomically at `<profile>/filters/easylist.txt`, validates downloads before caching, exposes staleness, and a background thread hot-swaps the shared engine daily. Boot order: cached list → tiny built-in starter rules. `NIKBROWSE_FILTER_URL` overrides the default EasyList URL.
- **M8/M9 wiring — real persistence**: history (on title change, web URLs only), bookmarks (`Ctrl+D`) and download state changes append JSONL records under the profile dir (`history.jsonl`, `bookmarks.jsonl`, `downloads.jsonl`). Downloads are real via CEF `DownloadHandler`: sanitized, de-duplicated file names into `$XDG_DOWNLOAD_DIR`/`~/Downloads`, and a downloading tab is exempt from discarding.
- **IPC bridge — Deck ↔ shell**: renderer-process `RenderProcessHandler` injects `window.nikbrowse.invoke(cmd, args) -> Promise` into Deck frames only (gated by the frontend's `file://` prefix), backed by `nb.invoke`/`nb.reply` process messages. Commands v1: `ping`, `stats` (real blocked counter + tab counts), `tab.list`, `tab.new`, `tab.activate`, `tab.close`, `bookmark.add`, `records.tail` (history/bookmarks/downloads from the JSONL journals), `window.minimize`/`toggle_maximize`/`close`. The Deck polls `stats` every 5 s and its title-bar blocked counter + window controls become real when the bridge is present; standalone previews keep the simulated behavior.
- **IPC push events**: the shell broadcasts `nb.event` "tabs" (full tab snapshot) to every Deck frame on any tab lifecycle or title/URL change; the Deck keeps a live `NativeBridge.nativeTabs` mirror. Command palette `#` scope lists real shell tabs (activating one switches the native BrowserView); the command bar opens web URLs as real shell tabs when running natively (the Deck stays on tab 1 — `Ctrl+1` returns).
- **Frontend**: new `js/native.js` bridge module (feature-detects the native host; 5 s stats polling); title-bar window controls and the blocked counter use the native bridge when available.

### Changed
- `netfilter::Netfilter::should_block` now takes `(url, source_url, request_type)` for correct first/third-party and type-specific matching.

- **Frontend — "The Deck"** (`frontend/`): a complete, dependency-free HTML/CSS/JS browser frontend. Keyboard-first command deck instead of a traditional chrome: workspace orbits (Personal/Work/Research/Reading), vertical streams with pin/close, monospace command bar with lock-state icons, `Ctrl+K` fuzzy command palette with scopes (`>` commands, `#` tabs, `*` bookmarks, `@` history), Now/Next/Parked stream kanban (drag & drop), Home Deck (wallpaper, clock, intention, tiles, reading queue), Library, Timeline, Downloads (real on-device file generation), Settings (dark/light/midnight themes, 4 accents, factory reset, JSON export), insight panel (scheme badge, est. reading time, simulated tracker counter, per-site notes), find bar, zoom, full keyboard map, `g`-sequences. Persists to localStorage. Documented real-vs-simulated behavior in `frontend/README.md`.
- Native M1 shell now loads the Deck as its initial surface via `file://` (search order: `$NIKBROWSE_FRONTEND_DIR` → exe-relative → cwd-relative), falling back to the built-in start page when the deck cannot be located. Passing a URL argument overrides as before.

## [0.2.0] - 2026-12-06

### Added

- Optional private-tab proxy routing through a trusted HTTPS endpoint or an existing local SOCKS5 service. Private web requests fail if the configured proxy is unavailable.

### Fixed

- The Linux window advertises NikBrowse's app icon and desktop identity to docks and task switchers.
- Closing a website tab and Memory Saver unloading use a single native view teardown path.

## [0.1.9] - 2026-12-06

### Added

- Glass and Solid browser surfaces, a system theme option, and support for the OS reduced-transparency preference.
- A new tab page with quick links, bookmarks, and recent sites.

### Changed

- Labeled browser navigation and workspace tabs with compact drawers for narrow windows.
- Improved keyboard focus and screen-reader labels across tabs, menus, search, and the command palette.

## [0.1.8] - 2026-11-19

### Fixed
- **Second launch no longer panics**: when another instance already owns the profile, Chromium forwards the URL to it and `cef::initialize` returns 0. This is now detected via `SingletonLock` and the process exits 0 with a message. Genuine initialization failures exit 1 with a clear error instead of an assertion panic.

### Changed
- **Start page**: launching without a URL now opens a built-in dark start page (a `data:` URL with a DuckDuckGo search form) instead of an empty `about:blank`.

## [0.1.7] - 2026-11-19

### Fixed
- **netfilter (critical)**: removed a guaranteed panic in the `should_block` fallback; it now returns `false` on an unparseable URL.
- **cef-updater (high)**: replaced the broken SHA1 verification with SHA256.
- **cef-updater (medium)**: fixed a shell injection in extraction by replacing `bash -c "tar ..."` with `Command::new("tar").args([...])`.
- Additional fixes in the `tabs` and `browser` crates.

### Added
- `scripts/update.sh` for easier version upgrades.

## [0.1.6] - 2026-11-18

### Fixed
- **Portable release binaries**: build with `x86-64-v2` instead of `target-cpu=native`. Native compiled for the CI runner's CPU and caused SIGILL on machines without the same instruction set.

## [0.1.5] - 2026-11-19

### Fixed
- **CEF Settings ABI Initialization**: Fixed CEF `Settings` initialization in `crates/browser/src/main.rs`. Using `std::mem::size_of::<Settings>()` passed the size of the Rust wrapper struct instead of the C ABI struct `_cef_settings_t`, causing CEF to terminate immediately upon launch. Inherit `size` from `Settings::default()` (`std::mem::size_of::<_cef_settings_t>()`).

## [0.1.1] - 2026-11-18

### Added
- **M8**: Downloads management - DownloadState enum, DownloadInfo struct, tab download state tracking
- **M9**: History functionality - HistoryEntry struct, History manager with add/get/len/clear
- **M10**: Bookmarks - Bookmark/Bookmarks structs with add/get/len/remove/clear
- **M11**: Keyboard shortcuts - Modifier/KeyCode/Shortcut enums, ShortcutManager with register/trigger/list
- **M12**: Polish - TabIndent enum, TabStyle struct, DEFAULT_TAB_STYLE constant
- **Session Restore**: SessionData, SessionConfig, SessionManager (save/restore/clear/auto-save)
- **Anthropic fonts**: Installed system-wide (AnthropicSansWebText, AnthropicSerifWebText, AnthropicMonoVariable)
- **CEF 156.6.0**: CI workflow updated with clearer setup instructions and fallback PATH

### Changed
- M7 certificate error handling: Documented limitation (ImplRequestHandler vs ImplClient macro scope); CEF default error page used

### Fixed
- N/A

## [0.1.0] - Initial Release

### Added
- M1-M6: Core browser framework with CEF Views window, tab state machine, netfilter, listupdater, CEF updater, benchmarks, packaging
- Sandbox setup on Ubuntu 24.04
- Initial project structure
