# Changelog

All notable changes to RustBrowser will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/2.0.0.html).

## [Unreleased]

### Added
- **Frontend — "The Deck"** (`frontend/`): a complete, dependency-free HTML/CSS/JS browser frontend. Keyboard-first command deck instead of a traditional chrome: workspace orbits (Personal/Work/Research/Reading), vertical streams with pin/close, monospace command bar with lock-state icons, `Ctrl+K` fuzzy command palette with scopes (`>` commands, `#` tabs, `*` bookmarks, `@` history), Now/Next/Parked stream kanban (drag & drop), Home Deck (wallpaper, clock, intention, tiles, reading queue), Library, Timeline, Downloads (real on-device file generation), Settings (dark/light/midnight themes, 4 accents, factory reset, JSON export), insight panel (scheme badge, est. reading time, simulated tracker counter, per-site notes), find bar, zoom, full keyboard map, `g`-sequences. Persists to localStorage. Documented real-vs-simulated behavior in `frontend/README.md`.
- Native M1 shell now loads the Deck as its initial surface via `file://` (search order: `$NIKBROWSE_FRONTEND_DIR` → exe-relative → cwd-relative). Passing a URL argument overrides as before.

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
