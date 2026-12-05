# NikBrowse release plan

Ubuntu 24.04 amd64 is the first supported desktop. The Deck keeps the address bar, workspace tabs, and browser menu visible around native Chromium pages.

| Milestone | Implemented in the desktop browser | Acceptance |
| --- | --- | --- |
| Core browsing | Persistent toolbar and tabs, workspaces and lanes, address and search input, back/forward, reload/stop, find, zoom, fullscreen, local files, default search choice, closed tab recovery, native page views, and user-initiated new tabs and popups | Control the browser with the visible UI and optional keyboard shortcuts. A site that forbids embedding loads as a top-level page. |
| Browser data | Bookmark and history views, searchable records, bookmark import/export, downloadable session export, resumable download controls where CEF supports them, and restart/crash restore | Browse, bookmark, download, restart, and see the same tabs and records. |
| Privacy | Isolated embedded Deck, browser-side bridge authorization, sandbox enabled, private browsing context, media and site permission prompts, ad/tracker blocking, and cookie/cache clearing | A website has no browser-command bridge. A private tab has no regular profile cookies, history entry, or restored session entry. |
| Ubuntu package | CEF runtime and embedded Deck, desktop launcher and URL handlers, AppArmor profile, and checksum-verified update script | Install the package on clean Ubuntu 24.04 and run the automated sandbox and browsing smoke test. |

## Release gates still to verify

- Run the installed-package smoke test on Ubuntu 24.04. Verify the renderer runs in an isolated namespace with seccomp active.
- Test default-browser desktop link handoff, file pickers, OAuth popups, PDF viewing/printing, camera/microphone permission, and video calls against representative services.
- Exercise multiple tabs under memory pressure and verify keyboard navigation, screen readers, high-DPI scaling, and both X11 and Wayland.
- Test upgrade and rollback with a copied existing profile. Confirm supported CEF updates keep the same artifact and ABI checks.

## Mainstream browser parity

- **Browsing** — independent windows and profiles, split view, tab search across windows, full session navigation history, and richer per-site settings.
- **Security and privacy** — profile-wide data management and a permission review dashboard, download reputation, safe-browsing checks, and authenticated automatic updates.
- **User data** — a password manager and autofill backed by the OS keyring, passkey integration testing, profile import, and encrypted sync.
- **Web platform and integrations** — supported extension APIs and an installation flow, PWAs, accessibility verification, media codec and DRM coverage, developer tooling, and OS integration across the supported platforms.
- **Distribution** — Windows, macOS, and additional Linux builds, along with a documented support and Chromium security-update schedule.
