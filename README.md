<p align="center">
  <img src="assets/banner.webp" alt="NikBrowse — Browse Fast. Browse Smart." width="100%">
</p>

<p align="center">
  <img src="assets/icon.png" alt="NikBrowse icon" width="96">
</p>

# NikBrowse

**Browse Fast. Browse Smart.**

A personal-use native desktop browser for Ubuntu 24.04, written entirely in Rust on top of prebuilt CEF (via `cef` 156.6.0 from cef-rs). Chromium is not forked or compiled.

Status: **early alpha.** The window opens a single page (the built-in start page, or the URL you pass). There is no address bar, tab strip or toolbar yet: the tab manager, history, bookmarks and downloads exist as libraries but are not wired into the window. The UI is being built in stages; see `CHANGELOG.md`.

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

Run (pass a URL as the only argument; with none, the built-in start page opens):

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
