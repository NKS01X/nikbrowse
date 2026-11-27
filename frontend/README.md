# NikBrowse — The Deck (frontend)

A complete, self-contained browser frontend for NikBrowse. Not a Chrome-style chrome:
a **command deck** — keyboard-first, orbit-based, built around one question:

> where is my attention right now?

Everything lives in this folder. No build step, no dependencies, no framework.
Open it in any modern browser, or let the native CEF shell load it (see below).

## Run it

```bash
# from the repo root — any static file server works
python3 -m http.server 8080 --directory frontend
# → http://localhost:8080

# or
npx serve frontend
```

## The concept

| Idea | Chrome world | The Deck |
|---|---|---|
| Workspaces | none (window chaos) | **Orbits** — Personal · Work · Research · Reading, one title-strip switch away |
| Tabs | a horizontal strip | **Streams** — vertical list, filterable by orbit, pinnable, lane-tagged |
| URL bar | the centerpiece | **Command bar** — minimal, monospace, lock-state aware; `Ctrl+L` |
| Tabs you forgot about | invisible | **The Board** — streams as cards in *Now / Next / Parked* lanes, drag & drop |
| Page context | none | **Insight panel** — scheme badge, est. reading time, trackers blocked, per-site notes |
| Commands | menus | **Palette** — `Ctrl+K`, fuzzy, scoped: `>` commands · `#` tabs · `*` bookmarks · `@` history |
| New tab page | doodle + shortcuts | **Home Deck** — clock, intention, quick-launch tiles, reading queue, privacy stats |

## What's inside

- **Home Deck** — wallpaper, live clock, "today's intention", quick-launch tiles
  (built-in pages + frame-friendly sites), reading queue with checkboxes,
  privacy stats (blocked counter, rules loaded).
- **The Board** — kanban of your streams (Now / Next / Parked). HTML5 drag & drop,
  lane dropdown fallback, per-orbit, persisted. First *Now* card gets the Focus chip.
- **Library** — bookmarks with search + orbit tag filter, one-click remove, `Ctrl+D` to add.
- **Timeline** — history grouped by day, searchable, clearable. Local-only.
- **Downloads** — real on-device file generation (starter kit `.md`/`.txt` files)
  plus a simulated large-download animation.
- **Settings** — theme (dark / light / midnight-OLED), four accents (aurora / ember /
  orchid / mint), startup policy, shield toggles (M2/M4 preview), filter-list refresh
  simulation, **Export session JSON**, factory reset.
- **About** — milestone status table (M1–M6), exactly what the native build is missing.
- **Command palette** — fuzzy subsequence matching, `Tab` cycles scopes, arrows + Enter.
- **Find in page** (`Ctrl+F`) — works on built-in pages; the web surface is cross-origin,
  and the UI tells you so instead of pretending.
- **Zoom** (`Ctrl +/−/0`), **insight panel** (`Ctrl+.`), **keyboard sheet** (`Ctrl+/`),
  window controls (maximise = real fullscreen), toast system, `g`-sequences
  (`g h/b/l/t/d/s`), `Ctrl+1…9` stream jump, `Ctrl+Tab` cycling.
- **Persistence** — tabs, orbits, pins, lanes, bookmarks, history, downloads, queue,
  notes, theme and counters all persist in `localStorage` (`nikbrowse.deck.v1`).

## Honesty ledger (what is real vs. simulated)

This preview simulates what only the native build can truly do. It says so in the UI:

| Feature | Status |
|---|---|
| All views, palette, Board DnD, persistence, exports, downloads, zoom, themes | **Real** — fully functional |
| Tracker/ad blocking counter & "Privacy pulse" bars | **Simulated** — enforced by `crates/netfilter` (M2) in the native build |
| "Update filter lists" button | **Simulated** — will call `crates/listupdater` (M4) |
| Est. reading time | **Heuristic** — `3–13 min` derived from the domain hash |
| Web surface (iframe) | Real, but **embedding is best-effort**: sites sending `X-Frame-Options`/`CSP frame-ancestors` will refuse. The fallback overlay offers "open on the web". Sites known to frame cleanly are pre-tiled on the Home Deck (example.com, neverssl.com); searches go to DuckDuckGo's HTML endpoint |
| `Ctrl+W` / `Ctrl+T` | Bound here, but Chromium reserves some shortcuts — the native shell owns them for real |
| Window min/close buttons | Toasts in the preview; the native CEF window owns them |
| `nimrod://` pages | The Deck's internal scheme — in the native build these become registered CEF scheme-handler pages |

## File map

```
frontend/
  index.html          shell — title strip (orbits), rail, streams, command bar, stage, insight panel
  css/styles.css      all styling — themes via CSS custom properties (data-theme / data-accent)
  js/seed.js          first-run seed data (tiles, bookmarks, history, reference to offsetH helper)
  js/store.js         state + localStorage persistence, tab/orbit/bookmark/history operations
  js/pages.js         built-in pages: home, board, library, timeline, downloads, settings, about
  js/palette.js       command palette — fuzzy match, scoped prefixes (> # * @)
  js/app.js           orchestration — navigation, per-tab history stacks, keyboard map, boot
  assets/wallpaper.jpg  Home Deck backdrop (generated aurora matte-painting)
```

## Native wiring (Rust / CEF)

`crates/browser/src/main.rs` loads this deck as the window's initial surface:
when no URL is passed on the command line, it resolves `frontend/index.html`
(search order: `$NIKBROWSE_FRONTEND_DIR` → `<exe>/frontend` → `<cwd>/frontend` →
`<cwd>/../frontend`) and hands CEF a `file://` URL. Set `NIKBROWSE_FRONTEND_DIR`
to point the installed binary at a packaged copy, e.g. `/usr/share/nikbrowse/frontend`.

Already wired in the native shell:

1. **per-tab `BrowserView`s** — the `tabs::TabManager` state machine owns one
   BrowserView per tab; shell accelerators (`Ctrl+T/W/Tab/1…9/D`) drive them;
   idle and memory-pressure discards destroy and rebuild views from snapshots.
   Note: these are *native* tabs, independent of the Deck's preview "streams".
2. **real request blocking** — a `ResourceRequestHandler` runs every load
   through the adblock engine (cached EasyList, refreshed daily by
   `listupdater`); the Deck's counters are still simulated (needs IPC).
3. **real records** — history/bookmarks/downloads persist as JSONL in the
   profile dir; downloads write real files to the Downloads folder.

Still follow-ups (not yet implemented, by design):

1. a registered `nimrod://` scheme handler serving these pages from memory/embedded assets,
2. more of the IPC bridge (`js/native.js` ↔ `window.nikbrowse` exists for
   stats, tab and window commands, and `tabs` push events keep a live
   `NativeBridge.nativeTabs` mirror): persistent stream ↔ native-tab mapping
   so Deck streams == native tabs, and live per-page blocking stats,
3. packaging the deck into `.deb` under `/usr/share/nikbrowse/frontend`,
4. per-stream BrowserViews driven *by the Deck* once tab events exist (today the
   Deck's own web surface is still a sandboxed iframe with the X-Frame-Options
   caveat).

## Keyboard map

| Keys | Action | | Keys | Action |
|---|---|---|---|---|
| `Ctrl K` | palette | | `g h` | Home |
| `Ctrl L` | focus command bar | | `g b` | Board |
| `Ctrl T` / `Ctrl W` | new / close stream | | `g l` | Library |
| `Ctrl D` | bookmark page | | `g t` | Timeline |
| `Ctrl F` | find in page | | `g d` | Downloads |
| `Ctrl R` | reload | | `g s` | Settings |
| `Ctrl 1…9` | jump stream | | `Ctrl .` | insight panel |
| `Ctrl Tab` | cycle stream | | `Ctrl /` | shortcut sheet |
| `Alt ←/→` | back / forward | | `Ctrl +/−/0` | zoom |

## Development notes

Verified with `node --check` on all scripts and jsdom-driven smoke tests
(boot → all seven built-in routes → external navigation → palette scoping →
keyboard map → persistence round-trip), zero console errors. The web surface
was not exercised against live third-party sites in the sandbox.
