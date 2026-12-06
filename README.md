# NikBrowse

NikBrowse is a desktop browser for Ubuntu 24.04 built in Rust on Chromium Embedded Framework. The Deck is its browser chrome. It keeps the address bar, workspaces, tabs, and page actions visible while websites run in native Chromium views.

The Ubuntu build includes tab recovery, history, bookmarks, downloads, private tabs, ad blocking, and site permission prompts. See the [release plan](PRODUCTION_READINESS.md) for compatibility checks and the work toward mainstream browser parity.

## Install on Ubuntu 24.04

Download the amd64 package and checksum from an available [GitHub release](https://github.com/NKS01X/rustbrowser/releases) or the current build's GitHub Actions artifacts. For a package from this branch, verify the checksum before installing:

```sh
sha256sum --ignore-missing --check SHA256SUMS.txt
sudo apt install ./rustbrowser_*_amd64.deb
rustbrowser
```

To open a link from another application, choose NikBrowse as the default browser in Ubuntu's settings. The launcher accepts HTTP and HTTPS URLs as well as local file URLs. Use **Open file** in the browser menu to open a document from disk. The package loads the AppArmor profile required by Ubuntu's Chromium user-namespace sandbox.

The versioned update script downloads and checks the GitHub release package before asking APT to install it. For this private repository, sign in with GitHub CLI before using `scripts/update.sh`.

## Use the browser

- Use the address bar to visit a site or search. The toolbar provides back, forward, reload, bookmarks, and the browser menu.
- Open, pin, or close tabs in the sidebar. Switch workspaces in the title bar or manage tab lanes from the Board.
- Open bookmarks, history, downloads, and settings from the sidebar or the browser menu. The menu also exposes find, zoom, printing, developer tools, and private tabs.
- Use **Settings → Appearance** to choose Glass or Solid window surfaces and switch between the system, light, dark, and midnight themes.
- Use **Ctrl+L** for the address bar, **Ctrl+T** for a new tab, **Ctrl+Shift+T** to reopen the last closed tab, and **Ctrl+K** for the command palette.

The default profile is `${XDG_DATA_HOME:-$HOME/.local/share}/rustbrowser/profile`. Private tabs use a separate in-memory Chromium context and are excluded from browsing history and session restore. Files you download in a private tab still go to your Downloads folder.

**Settings → Private proxy** lets you route private web requests through a trusted HTTPS proxy or an existing local SOCKS5 service. For a local Tor service, enter `socks5://127.0.0.1:9050`. Close all private tabs before applying a route change. Private web requests fail when the configured proxy is unavailable. The proxy operator and the sites you visit can still log activity.

## Build and test

Install Rust, the system dependencies listed in [CI](.github/workflows/rustbrowser.yml), and the pinned CEF runtime:

```sh
cargo install export-cef-dir --version '=156.6.0' --locked
export CEF_PATH="$HOME/.local/share/cef/156.6.0"
export-cef-dir --force "$CEF_PATH"
export LD_LIBRARY_PATH="$CEF_PATH${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
cargo test --locked --workspace --exclude bench
cargo build --locked -p browser
```

Ubuntu 24.04 needs a local AppArmor profile attached to the binary's actual path when launching a development build. Prefer building and installing the package for an end-to-end test. To exercise the installed package, run `xvfb-run -a /usr/bin/python3 scripts/smoke-linux.py` with Xvfb and Python's `websocket-client` available. Publishing and smoke testing use the same [packaging script](scripts/package-linux.sh).

For a browser-only UI preview, serve `frontend/` as static files. The preview uses sample data and embedded sites. The desktop build uses native views and embeds the trusted Deck assets directly in its binary.

```sh
python3 -m http.server 3000 --directory frontend
```
