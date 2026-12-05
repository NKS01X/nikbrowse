/* ═══════════════════════════════════════════════════════════════
   NikBrowse · store — single source of truth + localStorage
   ═══════════════════════════════════════════════════════════════ */

window.NB = window.NB || {};

NB.store = (() => {
  const KEY = "nikbrowse.deck.v1";
  const seed = window.NB_SEED;

  function loadRaw() {
    try {
      const raw = localStorage.getItem(KEY);
      return raw ? JSON.parse(raw) : null;
    } catch (e) {
      console.warn("[nb] corrupt localStorage, reseeding", e);
      return null;
    }
  }

  function freshState() {
    const now = Date.now();
    const tab = (url, title, orbit, lane, minutesAgo) => ({
      id: "t" + Math.random().toString(36).slice(2, 9),
      url, title, orbit, lane,
      pinned: false,
      createdAt: now - minutesAgo * 60_000,
      trackers: 0,
    });
    return {
      orbit: "personal",
      tabs: [
        tab("nimrod://home", "Home Deck", "personal", "now", 4),
        tab("https://example.com/", "Example Domain", "personal", "now", 31),
        tab("nimrod://library", "Library — bookmarks", "work", "next", 12),
        tab("https://github.com/", "GitHub", "work", "now", 45),
        tab("nimrod://about", "About NikBrowse", "research", "parked", 190),
        tab("nimrod://timeline", "Timeline — history", "reading", "next", 75),
      ],
      activeTabId: null, // resolved on first paint
      bookmarks: structuredClone(seed.bookmarks),
      history: structuredClone(seed.history),
      downloads: structuredClone(seed.downloads),
      queue: structuredClone(seed.readingQueue),
      settings: structuredClone(seed.defaults.settings),
      notes: {},
    };
  }

  const saved = loadRaw();
  let state = saved || freshState();

  /* migration guard for older payloads */
  state.settings = Object.assign(structuredClone(seed.defaults.settings), state.settings || {});
  state.queue = state.queue || structuredClone(seed.readingQueue);
  state.notes = state.notes || {};

  let native = false;
  function useNative() {
    native = true;
    state.tabs = [];
    state.activeTabId = null;
    state.bookmarks = [];
    state.history = [];
    state.downloads = [];
    if (!saved) state.queue = [];
  }

  function adoptTabs(tabs, active) {
    state.tabs = tabs;
    state.activeTabId = active;
    const tab = tabs.find(tab => tab.id === active);
    if (tab) state.orbit = tab.orbit;
  }

  let saveTimer = 0;
  function save() {
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      try {
        const saved = native ? {
          orbit: state.orbit, queue: state.queue, notes: state.notes, settings: state.settings,
        } : state;
        localStorage.setItem(KEY, JSON.stringify(saved));
      }
      catch (e) { console.warn("[nb] save failed", e); }
    }, 120);
  }

  const orbitTabs = (orbit = state.orbit) => state.tabs.filter(t => t.orbit === orbit);
  const activeTab = () => state.tabs.find(t => t.id === state.activeTabId) || orbitTabs()[0] || state.tabs[0] || null;

  function setActiveTab(id) {
    state.activeTabId = id;
    const t = state.tabs.find(t => t.id === id);
    if (t) state.orbit = t.orbit;
    save();
  }

  function addTab({ url, title, orbit, lane }) {
    const t = {
      id: "t" + Math.random().toString(36).slice(2, 9),
      url, title: title || url, orbit: orbit || state.orbit,
      lane: lane || "now", pinned: false, createdAt: Date.now(), trackers: 0,
    };
    state.tabs.push(t);
    state.activeTabId = t.id;
    save();
    return t;
  }

  function closeTab(id) {
    const idx = state.tabs.findIndex(t => t.id === id);
    if (idx < 0) return null;
    const [removed] = state.tabs.splice(idx, 1);
    if (state.tabs.length === 0) {
      const t = addTab({ url: "nimrod://home", title: "Home Deck", orbit: state.orbit, lane: "now" });
      return removed;
    }
    if (state.activeTabId === id) {
      const siblings = orbitTabs();
      const next = siblings[Math.min(idx, siblings.length - 1)] || state.tabs[Math.min(idx, state.tabs.length - 1)];
      state.activeTabId = next.id;
      state.orbit = next.orbit;
    }
    save();
    return removed;
  }

  function updateTab(id, patch) {
    const t = state.tabs.find(t => t.id === id);
    if (!t) return null;
    Object.assign(t, patch);
    save();
    return t;
  }

  function pushHistory(entry) {
    state.history.unshift(Object.assign({ time: new Date().toISOString() }, entry));
    if (state.history.length > 400) state.history.length = 400;
    save();
  }

  function isBookmarked(url) { return state.bookmarks.some(b => b.url === url); }

  function toggleBookmark(entry) {
    const i = state.bookmarks.findIndex(b => b.url === entry.url);
    if (i >= 0) { state.bookmarks.splice(i, 1); save(); return false; }
    state.bookmarks.unshift(Object.assign({ tag: state.orbit, added: new Date().toISOString().slice(0, 10) }, entry));
    save();
    return true;
  }

  function bumpBlocked(n, perTab) {
    state.settings.sessionBlocked = (state.settings.sessionBlocked || 0) + n;
    const t = state.tabs.find(t => t.id === state.activeTabId);
    if (t) t.trackers = (t.trackers || 0) + (perTab ?? n);
    const s = state.settings.trackerStats;
    s.trackers += n; s.cookies += Math.round(n * 0.45); s.fingerprinting += Math.round(n * 0.2);
    save();
  }

  function resetAll() {
    localStorage.removeItem(KEY);
    state = freshState();
    save();
    return state;
  }

  return {
    get state() { return state; },
    save, useNative, adoptTabs, orbitTabs, activeTab, setActiveTab, addTab, closeTab, updateTab,
    pushHistory, isBookmarked, toggleBookmark, bumpBlocked, resetAll,
  };
})();
