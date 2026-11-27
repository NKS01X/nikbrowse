/* ═══════════════════════════════════════════════════════════════
   NikBrowse · seed data (first run only — user data lives in
   localStorage afterwards). Everything here is honest demo data.
   ═══════════════════════════════════════════════════════════════ */

window.NB_SEED = {
  orbits: [
    { id: "personal", label: "Personal", color: "#35e0c5" },
    { id: "work",     label: "Work",     color: "#fbbf24" },
    { id: "research", label: "Research", color: "#a78bfa" },
    { id: "reading",  label: "Reading",  color: "#fb7185" },
  ],

  /* quick-launch tiles on the Home Deck */
  tiles: [
    { name: "Home Deck",   url: "nimrod://home",      icon: "home",    tint: "linear-gradient(135deg,#0ea5e9,#35e0c5)", builtin: true },
    { name: "The Board",   url: "nimrod://board",     icon: "board",   tint: "linear-gradient(135deg,#8b5cf6,#c084fc)", builtin: true },
    { name: "Library",     url: "nimrod://library",   icon: "library", tint: "linear-gradient(135deg,#f59e0b,#fb7185)", builtin: true },
    { name: "Timeline",    url: "nimrod://timeline",  icon: "history", tint: "linear-gradient(135deg,#34d399,#22d3ee)", builtin: true },
    { name: "Downloads",   url: "nimrod://downloads", icon: "download",tint: "linear-gradient(135deg,#f97316,#facc15)", builtin: true },
    { name: "Settings",    url: "nimrod://settings",  icon: "gear",    tint: "linear-gradient(135deg,#64748b,#94a3b8)", builtin: true },
    { name: "Example",     url: "https://example.com",icon: "globe",   tint: "linear-gradient(135deg,#22d3ee,#818cf8)", badge: "embeds" },
    { name: "NeverSSL",    url: "http://neverssl.com",icon: "globe",   tint: "linear-gradient(135deg,#fb7185,#f97316)", badge: "embeds" },
  ],

  /* built-in scheme pages exposed to the UI */
  builtins: {
    "nimrod://home":      { view: "home",      title: "Home Deck" },
    "nimrod://board":     { view: "board",     title: "The Board" },
    "nimrod://library":   { view: "library",   title: "Library" },
    "nimrod://timeline":  { view: "timeline",  title: "Timeline" },
    "nimrod://downloads": { view: "downloads", title: "Downloads" },
    "nimrod://settings":  { view: "settings",  title: "Settings" },
    "nimrod://about":     { view: "about",     title: "About NikBrowse" },
  },

  bookmarks: [
    { title: "MDN Web Docs", url: "https://developer.mozilla.org/", tag: "work",     added: "2026-11-02" },
    { title: "The Rust Programming Language", url: "https://doc.rust-lang.org/book/", tag: "work", added: "2026-10-28" },
    { title: "CEF project — cef-rs", url: "https://github.com/tauri-apps/cef-rs", tag: "research", added: "2026-11-12" },
    { title: "The Pragmatic Engineer", url: "https://blog.pragmaticengineer.com/", tag: "reading", added: "2026-11-18" },
    { title: "Adblock filter syntax — ABP", url: "https://adblockplus.org/features/filters", tag: "research", added: "2026-11-09" },
    { title: "xkcd", url: "https://xkcd.com/", tag: "personal", added: "2026-09-14" },
  ],

  history: [
    { title: "NikBrowse — project README", url: "nimrod://about", time: offsetH(2,  14) },
    { title: "MDN — Window: open() method", url: "https://developer.mozilla.org/Web/API/Window/open", time: offsetH(3, 9) },
    { title: "Example Domain", url: "https://example.com/", time: offsetH(6, 41) },
    { title: "cef-rs on crates.io", url: "https://crates.io/crates/cef", time: offsetH(26, 18) },
    { title: "memory-safety in Rust — r/rust", url: "https://www.reddit.com/r/rust/comments/1abc123/", time: offsetH(30, 52) },
    { title: "The Board — pinned: filter lists", url: "nimrod://board", time: offsetH(49, 33) },
  ],

  downloads: [
    { name: "cef-156.6.0-linux64.tar.bz2", size: "312 MB", state: "done", time: offsetH(52, 0) },
    { name: "nikbrowse-shortcuts.md",      size: "4 KB",   state: "done", time: offsetH(26, 0) },
  ],

  readingQueue: [
    { id: "q1", title: "CEF Views API — windows, panels and layout", source: "cef-rs docs", done: false },
    { id: "q2", title: "adblock rust crate — filter engine internals", source: "crates.io", done: false },
    { id: "q3", title: "Wayland vs X11 for embedded Chromium", source: "blog.lfedge.org", done: false },
    { id: "q4", title: "keep a changelog — conventions", source: "keepachangelog.com", done: true },
  ],

  defaults: {
    settings: {
      theme: "dark",            /* dark | light | midnight */
      accent: "aurora",         /* aurora | ember | orchid | mint */
      startup: "home",          /* home | restore */
      blockTrackers: true,
      blockThirdPartyCookies: true,
      httpsOnly: true,
      clearOnExit: false,
      trackerStats: { trackers: 61, cookies: 27, fingerprinting: 12 },
      sessionBlocked: 0,
    },
    notes: {},                  /* domain -> string */
    tabs: null,                 /* null => built at first boot */
  },
};

/* minutes-ago helper baked at load time so seed history looks fresh */
function offsetH(hours, minutes) {
  const d = new Date(Date.now() - hours * 3600_000 - minutes * 60_000);
  return d.toISOString();
}
