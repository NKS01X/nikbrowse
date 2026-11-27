<p align="center">
  <img src="assets/banner.webp" alt="NikBrowse — Browse Fast. Browse Smart." width="100%">
</p>

<p align="center">
  <img src="assets/icon.png" alt="NikBrowse icon" width="96">
</p>

# NikBrowse

**Browse Fast. Browse Smart.**

A personal-use native desktop browser for Ubuntu 24.04, written entirely in Rust on top of prebuilt CEF (via `cef` 156.6.0 from cef-rs). Chromium is not forked or compiled.

Status: **early alpha.** The window opens the HTML "Deck" frontend from [`frontend/`](frontend/) as its default surface (or the URL you pass; a built-in start page is the fallback). Tabs are real native `BrowserView`s driven by the `tabs` state machine; requests are filtered by `netfilter` (EasyList, refreshed daily by `listupdater`); history/bookmarks/downloads persist as JSONL in the profile dir. The Deck UI is not yet wired to this native state (that is the IPC milestone); see `CHANGELOG.md`.

## UI toolkit choice

CEF Views. The window, the layout and the browser surface are all provided by CEF itself, so there is no GTK/Qt dependency, no extra toolkit to initialise at startup, and nothing to keep in sync with a second event loop. The tab strip and URL bar (later milestones) will be CEF Views components too.

## Layout

| Crate | Purpose | Milestone |
|---|---|---|
| `crates/browser` | UI shell, CEF integration | M1 |
| `crates/netfilter` | adblock-based request filtering | M2 |
| `crates/tabs` | TabManager state machine | M3 |
| `crates/listupdater` | daily filter-list refresh | M4 |
| `crates/bench` | benchmark harness | M5 |
| `crates/cef-updater` | CEF updater binary | M6 |
| `frontend/` | HTML/CSS/JS "Deck" frontend — the browser's whole face (orbits, streams, command bar, board, library, settings) | M1 |

## Frontend: The Deck (`frontend/`)

The browser's entire UI is a dependency-free HTML/CSS/JS app in [`frontend/`](frontend/) —
a keyboard-first "command deck" (workspace orbits, stream tabs, command bar, `Ctrl+K` palette,
kanban board of streams, library/timeline/downloads/settings as built-in pages, insight panel).

Preview it in any browser, no build step:

```bash
python3 -m http.server 8080 --directory frontend   # → http://localhost:8080
```

The native M1 shell loads the same deck as its initial surface: with no URL argument,
`crates/browser` resolves `frontend/index.html` (override with `NIKBROWSE_FRONTEND_DIR`)
and points CEF at it via `file://`. Pass a URL to override, e.g. `browser https://example.com`.
See [`frontend/README.md`](frontend/README.md) for the full tour and the
real-vs-simulated honesty ledger.

## Native wiring (what the shell does for real)

- **Tabs (M3)**: one `BrowserView` per tab, owned by the `tabs::TabManager`
  state machine. Switch = `set_visible` + `was_hidden`; background tabs are
  discarded after 10 min idle or under memory pressure (PSI/`MemAvailable`,
  checked every 60 s) and rebuilt from their snapshot on return.
  Shell-owned shortcuts: `Ctrl+T` new tab · `Ctrl+W` close tab ·
  `Ctrl(+Shift)+Tab` cycle · `Ctrl+1…9` jump · `Ctrl+D` bookmark (web pages).
- **Blocking (M2/M4)**: every resource load goes through a CEF
  `ResourceRequestHandler` backed by the `adblock` engine, with proper
  CEF→adblock request-type mapping. Boots from the cached list in
  `<profile>/filters/easylist.txt` (or a tiny built-in starter set) and
  refreshes it daily in the background — atomic swap, bad downloads never
  replace a good list. List URL override: `NIKBROWSE_FILTER_URL`.
  The blocked-request count is printed at exit.
- **Records (M8/M9)**: history, bookmarks and download state changes are
  appended as JSONL in the profile dir (`~/.local/share/rustbrowser/profile/`:
  `history.jsonl`, `bookmarks.jsonl`, `downloads.jsonl`). Downloads are real:
  files land in `$XDG_DOWNLOAD_DIR`/`~/Downloads` with sanitized,
  de-duplicated names.
- **Deck bridge (IPC)**: Deck frames get `window.nikbrowse.invoke(cmd, args)`
  (Promise-based), carried by CEF process messages to the shell. Commands
  v1: `ping`, `stats`, `tab.list`/`new`/`activate`/`close`, `bookmark.add`,
  `records.tail`, `window.minimize`/`toggle_maximize`/`close`. The Deck's
  blocked counter and title-bar window controls are real when running
  natively.

Not yet (by design): persistent Deck-stream ↔ native-tab mapping (streams
aren't the shell tabs yet — the palette lists shell tabs and the command bar
opens them natively), a `nimrod://` scheme handler (the Deck loads via
`file://`), popup/devtools windows, per-tab back/forward buttons in native
chrome.

## Build and run (Ubuntu 24.04, X11 or Wayland)

Prerequisites (one time):

```bash
sudo apt install build-essential pkg-config libx11-dev libnss3 libgbm1 libxkbcommon0 libasound2t64
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

CEF (about 300 MB) is downloaded and extracted by the `cef-dll-sys` build script on the first build. Pin its location so it is only downloaded once:

```bash
export CEF_PATH="$HOME/.local/share/cef/156.6.0"
cargo build -p browser           # first run downloads CEF
```

Ubuntu 24.04 blocks unprivileged user namespaces, which Chromium's sandbox needs. Install the AppArmor profile (grants `userns` only; otherwise unconfined):

```bash
sudo cp packaging/apparmor/rustbrowser /etc/apparmor.d/rustbrowser
sudo apparmor_parser -r /etc/apparmor.d/rustbrowser
```

Run (pass a URL as the only argument; with none, the Deck from `frontend/` opens — or the built-in start page when the deck is not found):

```bash
LD_LIBRARY_PATH="$CEF_PATH" ./target/debug/browser chrome://sandbox
```

Only one instance runs per profile (`~/.local/share/rustbrowser/profile`). Launching again hands the URL to the running window and exits.

The sandbox is never disabled: `no_sandbox` is 0, and `switches.rs` lists flags (`--no-sandbox` etc.) that must never be passed, covered by a unit test.

## Confirming the sandbox is active (M1)

With the browser open on a real page, in another terminal:

```bash
# 1. Child processes are seccomp-filtered and cannot gain privileges
for p in $(pgrep -f 'target/debug/browser.*--type=(renderer|gpu-process|utility)'); do
  echo "pid $p: $(grep -E '^(Seccomp|NoNewPrivs):' /proc/$p/status | tr '\n' ' ')"; done
# expect Seccomp: 2 and NoNewPrivs: 1 on the renderer

# 2. The renderer lives in its own user + pid + net namespaces
for p in $(pgrep -f 'target/debug/browser.*--type=renderer'); do
  echo "pid $p: $(readlink /proc/$p/ns/user) vs ours $(readlink /proc/$$/ns/user)"; done

# 3. No process was started with a sandbox-disabling flag
! pgrep -af 'no-sandbox|disable-setuid-sandbox|disable-seccomp-filter-sandbox'
```

Also read `chrome://sandbox` inside the window: it should report the user namespace sandbox and the seccomp-BPF sandbox as active.
