/* ═══════════════════════════════════════════════════════════════
   NikBrowse · app — shell orchestration
   Orbits · streams · command bar · insight · keyboard-first
   ═══════════════════════════════════════════════════════════════ */

window.NB = window.NB || {};

(() => {
  const $ = (sel, root = document) => root.querySelector(sel);
  const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];
  const esc = NB.pages.helpers.esc;
  const hashHue = NB.pages.helpers.hashHue;
  const domainOf = NB.pages.helpers.domainOf;
  const store = NB.store;
  const nativeBridge = window.NativeBridge;
  const native = nativeBridge.available;
  const invoke = (name, args) => nativeBridge.invoke(name, args);
  const nativeAction = (name, args) => invoke(name, args).catch(error => toast(error.message));

  /* ───────────────────────── rail views ───────────────────────── */
  const VIEWS = [
    { view: "home",      label: "Home Deck", tip: "Home Deck (g h)",        icon: '<path d="M4 11l8-7 8 7"/><path d="M6.5 9.5V20h11V9.5"/>' },
    { view: "board",     label: "Board",     tip: "The Board (g b)",        icon: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M9.5 5v14M15 5v14"/>' },
    { view: "library",   label: "Library",   tip: "Library (g l)",          icon: '<path d="M7 4h10a1 1 0 0 1 1 1v15l-6-4.2L6 20V5a1 1 0 0 1 1-1z"/>' },
    { view: "timeline",  label: "Timeline",  tip: "Timeline (g t)",         icon: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>' },
    { view: "downloads", label: "Downloads", tip: "Downloads (g d)",        icon: '<path d="M12 4v11"/><path d="M7.5 11.5L12 16l4.5-4.5"/><path d="M5 19h14"/>' },
    { view: "settings",  label: "Settings",  tip: "Settings (g s)",         icon: '<circle cx="12" cy="12" r="3.2"/><path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1 1.55V21a2 2 0 1 1-4 0v-.09a1.7 1.7 0 0 0-1-1.55 1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.7 1.7 0 0 0 .34-1.87 1.7 1.7 0 0 0-1.55-1H3a2 2 0 1 1 0-4h.09a1.7 1.7 0 0 0 1.55-1 1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.7 1.7 0 0 0 1.87.34h0a1.7 1.7 0 0 0 1-1.55V3a2 2 0 1 1 4 0v.09a1.7 1.7 0 0 0 1 1.55h0a1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.7 1.7 0 0 0-.34 1.87v0a1.7 1.7 0 0 0 1.55 1H21a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.51 1z"/>' },
  ];

  const RAIL_BOTTOM = [
    { id: "shortcuts", label: "Keyboard map", tip: "Keyboard map (Ctrl+/)", icon: '<rect x="2" y="6" width="20" height="12" rx="2"/><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M6 14h.01M18 14h.01M9 14h6"/>' },
    { id: "themeToggle", label: "Toggle theme", tip: "Toggle dark / light", icon: '<path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z"/>' },
  ];

  let zoom = 1;
  let currentSurface = "builtin";   /* 'builtin' | 'web' */
  let frameLoadTimer = 0;
  let findNoticeShown = false;
  let nativeBlocked = 0;
  let stageUpdate = 0;
  let requestPageFocus = false;
  let previousStage = "";
  let lastFind = "";
  let renderedTab = null;
  let renderedUrl = "";
  let gotNativeSnapshot = false;
  let recordRefresh = 0;
  const histNav = new Map();        /* tabId -> { stack: [], idx } */

  /* ───────────────────────── helpers ───────────────────────── */
  const toast = (msg) => {
    const host = $("#toasts");
    const node = document.createElement("div");
    node.className = "toast";
    node.innerHTML = `<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="var(--accent)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 13l4.5 4.5L19 8"/></svg><span>${esc(msg)}</span>`;
    host.appendChild(node);
    setTimeout(() => { node.classList.add("leaving"); setTimeout(() => node.remove(), 320); }, 3400);
  };

  const setStatus = (msg) => { $("#statusText").textContent = msg; };

  const builtins = window.NB_SEED.builtins;
  const isBuiltin = (url) => Object.prototype.hasOwnProperty.call(builtins, url);
  const viewOf = (url) => builtins[url]?.view;

  const tabStack = (tab) => {
    if (!histNav.has(tab.id)) histNav.set(tab.id, { stack: [tab.url], idx: 0 });
    return histNav.get(tab.id);
  };

  /* ───────────────────────── rail render ───────────────────────── */
  function renderRail(activeView) {
    const rail = $("#rail");
    rail.innerHTML =
      VIEWS.map(v => `
        <button class="rail-btn" data-view="${v.view}" aria-current="${activeView === v.view}" aria-label="${esc(v.label)}">
          <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">${v.icon}</svg>
          <span class="rail-tip">${esc(v.tip)}</span>
        </button>`).join("") +
      `<div class="rail-spacer"></div>` +
      RAIL_BOTTOM.map(v => `
        <button class="rail-btn" data-action="${v.id}" aria-label="${esc(v.label)}">
          <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">${v.icon}</svg>
          <span class="rail-tip">${esc(v.tip)}</span>
        </button>`).join("");

    $$(".rail-btn[data-view]", rail).forEach(btn =>
      btn.addEventListener("click", () => navigate(`nimrod://${btn.dataset.view}`)));
    $$(".rail-btn[data-action]", rail).forEach(btn =>
      btn.addEventListener("click", () => {
        if (btn.dataset.action === "shortcuts") toggleShortcutSheet(true);
        else if (btn.dataset.action === "themeToggle") quickToggleTheme();
      }));
  }

  /* ───────────────────────── orbits ───────────────────────── */
  function renderOrbits() {
    const s = store.state;
    $("#orbitSwitch").innerHTML = window.NB_SEED.orbits.map(o => {
      const n = store.state.tabs.filter(t => t.orbit === o.id).length;
      return `
        <button class="orbit-btn" data-orbit="${o.id}" role="tab" aria-selected="${s.orbit === o.id}"
                style="--orbit-color:${o.color}" title="${esc(o.label)} orbit — ${n} tab${n === 1 ? "" : "s"}">
          <span class="orbit-dot"></span><span>${esc(o.label)}</span><span class="orbit-count">${n}</span>
        </button>`;
    }).join("");
    $("#orbitName").textContent = window.NB_SEED.orbits.find(o => o.id === s.orbit)?.label || s.orbit;
    const n = store.orbitTabs().length;
    $("#orbitMeta").textContent = `${n} tab${n === 1 ? "" : "s"}`;
    $("#statusOrbit").textContent = `orbit: ${s.orbit}`;
    $$("#orbitSwitch .orbit-btn").forEach(btn => btn.addEventListener("click", () => switchOrbit(btn.dataset.orbit)));
  }

  function switchOrbit(id) {
    if (native) {
      const tabs = store.orbitTabs(id);
      if (tabs.some(t => t.id === store.state.activeTabId)) return;
      if (tabs.length) activateTab(tabs[0].id);
      else nativeAction("tab.new", { orbit: id });
      return;
    }
    const s = store.state;
    s.orbit = id;
    let tabs = store.orbitTabs();
    if (!tabs.length) {
      store.addTab({ url: "nimrod://home", title: "Home Deck", orbit: id, lane: "now" });
      tabs = store.orbitTabs();
      toast(`New stream in the ${id} orbit`);
    }
    if (!tabs.some(t => t.id === s.activeTabId)) s.activeTabId = tabs[0].id;
    store.save();
    store.setActiveTab(s.activeTabId);
    renderAll();
    restoreTab(store.activeTab());
  }

  /* ───────────────────────── streams (tabs) ───────────────────────── */
  function renderStreams() {
    const s = store.state;
    const list = store.orbitTabs();
    const active = store.activeTab();
    const host = $("#tabList");
    host.innerHTML = list.length ? list.map(t => `
      <div class="stream-item ${t.pinned ? "pinned" : ""}" role="tab" tabindex="0" data-id="${esc(t.id)}"
           aria-selected="${active?.id === t.id}" title="${esc(t.url)}">
        <span class="stream-lane ${esc(t.lane)}" title="Lane: ${esc(t.lane)}"></span>
        <span class="favicon" style="background:linear-gradient(140deg,hsl(${hashHue(domainOf(t.url))} 65% 52%),hsl(${(hashHue(domainOf(t.url)) + 48) % 360} 70% 38%))">${esc((t.title || "N").trim().charAt(0).toUpperCase())}</span>
        <span class="stream-meta">
          <span class="stream-title">${esc(t.title)}${t.private ? ' <span class="private-dot" title="Private tab">◆</span>' : ''}</span>
          <span class="stream-domain">${esc(domainOf(t.url))}</span>
        </span>
        <button class="stream-pin" data-pin="${esc(t.id)}" title="${t.pinned ? "Unpin" : "Pin"} stream" aria-label="Pin">
          <svg viewBox="0 0 24 24" width="12" height="12" fill="${t.pinned ? "currentColor" : "none"}" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 4h6l-1 7 3 3v2H7v-2l3-3-1-7z"/><path d="M12 16v5"/></svg>
        </button>
        <button class="stream-close" data-close="${esc(t.id)}" title="Close tab" aria-label="Close tab">
          <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M7 7l10 10M17 7L7 17"/></svg>
        </button>
      </div>`).join("")
      : `<div class="streams-empty">No tabs in this workspace.</div>`;

    /* pinned streams float to the top */
    $("#orbitMeta").textContent = `${list.length} tab${list.length === 1 ? "" : "s"}${list.some(t => t.pinned) ? " · pinned first" : ""}`;

    $$(".stream-item", host).forEach(node => {
      node.addEventListener("click", (e) => { if (!e.target.closest("[data-close],[data-pin]")) activateTab(node.dataset.id); });
      node.addEventListener("keydown", (e) => { if (e.target === node && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); activateTab(node.dataset.id); } });
    });
    $$("[data-close]", host).forEach(b => b.addEventListener("click", () => closeTab(b.dataset.close)));
    $$("[data-pin]", host).forEach(b => b.addEventListener("click", () => {
      const t = store.state.tabs.find(t => t.id === b.dataset.pin);
      if (t) updateTab(t.id, { pinned: !t.pinned });
    }));
  }

  /* ───────────────────────── navigation core ───────────────────────── */
  const pageHost = () => $("#pageHost");
  const webSurface = () => $("#webSurface");

  function api() {
    return {
      navigate,
      submitCommand,
      toast,
      activateTab,
      updateTab,
      native,
      invoke,
      refreshRecords,
      refocusAddress,
      onTabsChanged: () => { renderStreams(); renderOrbits(); },
      setTheme, setAccent,
      hardRefresh: () => { applySettings(); renderAll(); restoreTab(store.activeTab(), false); },
    };
  }

  function refocusAddress() {
    const input = $("#commandInput");
    input.focus();
    input.select();
  }

  function updateTab(id, patch) {
    if (native) return nativeAction("tab.update", { id: Number(id), ...patch });
    store.updateTab(id, patch);
    renderAll();
  }

  function applyBuiltin(view) {
    currentSurface = "builtin";
    $("#nativeSurface").hidden = true;
    $("#nativeMessage").hidden = true;
    webSurface().hidden = true;
    pageHost().hidden = false;
    $("#frameFallback").hidden = true;
    pageHost().innerHTML = "";
    const renderer = NB.pages[view];
    if (renderer) renderer(pageHost(), api());
    renderRail(view);
  }

  function applyExternal(url) {
    currentSurface = "web";
    pageHost().hidden = true;
    pageHost().innerHTML = "";
    renderRail(null);
    const frame = webSurface();
    $("#frameFallback").hidden = true;
    frame.hidden = false;
    window.clearTimeout(frameLoadTimer);
    frameLoadTimer = window.setTimeout(() => {
      if (currentSurface === "web" && frame.hidden === false) {
        /* cross-origin frames rarely fire reliable error events — offer the escape hatch */
        $("#frameFallback").hidden = false;
        $("#insEmbed").textContent = "refused / blocked";
        setStatus("Site may be refusing to frame — see options");
      }
    }, 9000);
    frame.src = url;
  }

  function navigate(url, { push = true, recordHistory = true } = {}) {
    const target = String(url).trim();
    if (!target) return;
    if (native) {
      const tab = store.activeTab();
      if (tab && isBuiltin(tab.url) && isBuiltin(target) && !tab.private && push) {
        const nav = tabStack(tab);
        if (nav.stack[nav.idx] !== target) {
          nav.stack = nav.stack.slice(0, nav.idx + 1).concat(target);
          nav.idx = nav.stack.length - 1;
        }
      }
      return nativeAction("tab.navigate", { url: target });
    }
    const tab = store.activeTab();
    if (!tab) return;

    /* per-tab history stacks (in-memory) */
    if (push) {
      const nav = tabStack(tab);
      nav.stack = nav.stack.slice(0, nav.idx + 1);
      if (nav.stack[nav.stack.length - 1] !== target) nav.stack.push(target);
      nav.idx = nav.stack.length - 1;
    }

    const builtin = isBuiltin(target);
    const title = builtin ? builtins[target].title : domainOf(target);
    store.updateTab(tab.id, { url: target, title });

    if (builtin) applyBuiltin(viewOf(target));
    else applyExternal(target);

    /* plausible tracker toll — simulated, honest label in UI */
    if (!builtin && store.state.settings.blockTrackers) {
      const n = 2 + Math.floor(Math.random() * 8);
      store.bumpBlocked(n, n);
      const tEl = $("#insTrackers"); if (tEl) tEl.textContent = String(tab.trackers ?? n);
    }

    if (recordHistory) store.pushHistory({ title, url: target });

    updateChrome(target, title);
    renderStreams();
    updatePulse();
    return target;
  }

  function restoreTab(tab, announce = true) {
    if (!tab) return;
    const builtin = isBuiltin(tab.url);
    if (builtin) applyBuiltin(viewOf(tab.url)); else applyExternal(tab.url);
    updateChrome(tab.url, tab.title);
    if (announce) setStatus(`Restored ${domainOf(tab.url)}`);
  }

  function activateTab(id) {
    if (native) return nativeAction("tab.activate", { id: Number(id) });
    const tab = store.state.tabs.find(t => t.id === id);
    if (!tab) return;
    store.setActiveTab(id);
    renderOrbits(); renderStreams();
    restoreTab(tab, false);
    setStatus(`Switched to “${tab.title.slice(0, 64)}”`);
  }

  function closeTab(id) {
    if (native) return nativeAction("tab.close", { id: Number(id) });
    const closing = store.state.tabs.find(t => t.id === id);
    store.closeTab(id);
    renderOrbits();
    const tab = store.activeTab();
    renderStreams();
    restoreTab(tab, false);
    updatePulse();
    if (closing) toast(`Closed “${closing.title.slice(0, 40)}”`);
  }

  const newTab = () => {
    if (native) return nativeAction("tab.new").then(refocusAddress);
    store.addTab({ url: "nimrod://home", title: "Home Deck", orbit: store.state.orbit, lane: "now" });
    renderOrbits();
    const tab = store.activeTab();
    renderStreams();
    restoreTab(tab, false);
    $("#commandInput").blur();
  };

  function updateChrome(url, title) {
    const builtin = isBuiltin(url);
    const tab = store.activeTab();
    const input = $("#commandInput");
    if (document.activeElement !== input || input.dataset.pageUrl !== url) {
      input.value = builtin && native ? "" : url;
    }
    input.dataset.pageUrl = url;
    const lock = $("#cmdLock");
    if (builtin) { lock.className = "cmd-lock internal"; lock.innerHTML = lockSvg("spark"); }
    else if (native ? tab?.secure : url.startsWith("https://")) { lock.className = "cmd-lock"; lock.innerHTML = lockSvg("lock"); }
    else { lock.className = "cmd-lock warn"; lock.innerHTML = lockSvg("warn"); }

    document.title = `${title} — NikBrowse`;
    $("#bookmarkBtn").classList.toggle("active", store.isBookmarked(url));
    $("#insOpenWeb").style.visibility = builtin ? "hidden" : "visible";
    $("#openWebBtn").style.visibility = builtin ? "hidden" : "visible";

    /* insight panel */
    const d = builtin ? "NikBrowse" : domainOf(url);
    $("#insDomain").textContent = d;
    const notes = $("#insNotes");
    if (notes.dataset.domain !== d || tab?.private) {
      notes.value = tab?.private ? "" : store.state.notes[d] || "";
    }
    notes.disabled = !!tab?.private;
    $("#readLater").disabled = builtin || !!tab?.private;
    notes.dataset.domain = d;
    $("#notesDomainTag").textContent = d;
    const badge = $("#insDomainBadge");
    badge.textContent = esc(d.replace(/^www\./, "").charAt(0).toUpperCase());
    const hue = hashHue(d);
    badge.style.background = `linear-gradient(140deg,hsl(${hue} 65% 55%),hsl(${(hue + 50) % 360} 70% 40%))`;
    const chip = $("#insScheme");
    if (builtin) { chip.textContent = "internal"; chip.className = "scheme-chip internal"; }
    else if (native ? tab?.secure : url.startsWith("https://")) { chip.textContent = "Secure connection"; chip.className = "scheme-chip secure"; }
    else { chip.textContent = tab?.error ? "Connection error" : "Connection not verified"; chip.className = "scheme-chip insecure"; }
    $("#insReadingTime").textContent = builtin ? "—" : `~${3 + (hashHue(d) % 11)} min (est.)`;
    const active = store.activeTab();
    $("#insTrackers").textContent = String(active?.trackers || 0);
    $("#insEmbed").textContent = builtin ? "Built-in" : native ? "Native page" : "Embedded preview";
    $("#siteControls").hidden = !native || tab.blocking == null;
    $("#siteBlocking").disabled = !tab.blockingGlobal || !!tab.private;
    $("#siteBlocking").textContent = tab.blocking ? "Pause blocking for this site" : "Enable blocking for this site";
    $("#moveWorkspace").value = tab.orbit;

    /* nav buttons */
    const nav = tabStack(tab);
    $("#backBtn").disabled = native && !builtin ? !tab.canBack : nav.idx <= 0;
    $("#fwdBtn").disabled = native && !builtin ? !tab.canForward : nav.idx >= nav.stack.length - 1;
    $("#reloadBtn").title = tab.loading ? "Stop loading" : "Reload (Ctrl+R)";
    $("#reloadBtn").setAttribute("aria-label", tab.loading ? "Stop loading" : "Reload");
    $("#reloadBtn").classList.toggle("loading", !!tab.loading);
    $("#bookmarkBtn").disabled = native && (builtin || !!tab.private || !/^https?:/i.test(url));
    $("#netChip").textContent = tab.private ? "Private tab" : builtin ? "Internal page"
      : url.startsWith("file:") ? "Local file" : tab.secure ? "Secure" : native ? "Unverified" : "Preview";
    if (native && !builtin) {
      zoom = tab.zoom || 1;
      $("#zoomChip").textContent = Math.round(zoom * 100) + "%";
    }
    setStatus(tab.loading ? "Loading…" : builtin ? title : tab.error ? "Page unavailable" : domainOf(url));
  }

  const lockSvg = (kind) => ({
    lock: '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/></svg>',
    warn: '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M12 9v4"/><path d="M12 17h.01"/><path d="M10.3 4.1L2.6 17a2 2 0 0 0 1.7 3h15.4a2 2 0 0 0 1.7-3L13.7 4.1a2 2 0 0 0-3.4 0z"/></svg>',
    spark: '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M13 2L4.5 13.5H11L9.5 22 18 10.5h-6.5L13 2z"/></svg>',
  }[kind]);

  function goBack() {
    const tab = store.activeTab(); if (!tab) return;
    if (native && !isBuiltin(tab.url)) return nativeAction("tab.back");
    const nav = tabStack(tab);
    if (nav.idx > 0) { nav.idx -= 1; navigate(nav.stack[nav.idx], { push: false }); }
  }
  function goForward() {
    const tab = store.activeTab(); if (!tab) return;
    if (native && !isBuiltin(tab.url)) return nativeAction("tab.forward");
    const nav = tabStack(tab);
    if (nav.idx < nav.stack.length - 1) { nav.idx += 1; navigate(nav.stack[nav.idx], { push: false }); }
  }
  function reload() {
    const tab = store.activeTab(); if (!tab) return;
    if (native && !isBuiltin(tab.url)) return nativeAction(tab.loading ? "tab.stop" : "tab.reload");
    if (isBuiltin(tab.url)) applyBuiltin(viewOf(tab.url));
    else { const f = webSurface(); if (f.src === tab.url) { f.src = tab.url; } else f.src = tab.url; $("#frameFallback").hidden = true; }
    setStatus("Reloaded");
  }

  /* ───────────────────────── command bar ───────────────────────── */
  const normalizeQuery = (raw) => {
    const query = raw.trim();
    if (!query || isBuiltin(query) || query === "chrome://sandbox") return query;
    try {
      const explicit = new URL(query);
      if (["https:", "http:"].includes(explicit.protocol) || (native && explicit.protocol === "file:")) return explicit.href;
    } catch { /* A bare host or search phrase can be resolved below. */ }
    const host = /^(localhost|(?:[a-z0-9-]+\.)+[a-z0-9-]+|\[[0-9a-f:]+\])(?::\d+)?(?:[/?#]\S*)?$/i;
    if (host.test(query)) {
      const local = /^(localhost|127\.0\.0\.1|\[::1\])(?:[:/?#]|$)/i.test(query);
      try { return new URL((local ? "http://" : "https://") + query).href; } catch { /* Use search. */ }
    }
    const providers = {
      duckduckgo: "https://duckduckgo.com/?q=",
      google: "https://www.google.com/search?q=",
      brave: "https://search.brave.com/search?q=",
    };
    return (providers[store.state.settings.searchProvider] || providers.duckduckgo) + encodeURIComponent(query);
  };

  function submitCommand(raw) {
    const target = normalizeQuery(raw);
    if (!target) return;
    if (native && !isBuiltin(target)) requestPageFocus = true;
    $("#commandInput").blur();
    const result = navigate(target);
    if (native && result?.then) {
      result.then(() => scheduleStage()).catch(() => { requestPageFocus = false; });
    }
  }

  /* ───────────────────────── insight panel ───────────────────────── */
  function updatePulse() {
    const stats = store.state.settings.trackerStats;
    const total = native ? nativeBlocked : store.state.settings.sessionBlocked;
    $("#tbBlockedCount").textContent = String(total);
    $("#pulseTotal").textContent = String(total);
    const rows = [
      ["Trackers", stats.trackers],
      ["Cookies", stats.cookies],
      ["Fingerprinting", stats.fingerprinting],
    ];
    const max = Math.max(...rows.map(r => r[1]), 1);
    $("#pulseBars").innerHTML = native ? "" : rows.map(([label, val]) => `
      <div class="pulse-row"><span>${label}</span>
        <div class="pulse-track"><div class="pulse-fill" style="width:${Math.round((val / max) * 100)}%"></div></div>
        <span>${val}</span>
      </div>`).join("");
    /* home deck big counter, if visible */
    $$('[data-stat="blocked"]').forEach(n => n.textContent = String(total));
  }

  const toggleInsight = () => {
    const panel = $("#insight");
    panel.classList.toggle("collapsed");
    $("#insightToggleBtn").classList.toggle("active", !panel.classList.contains("collapsed"));
  };

  /* ───────────────────────── theme / accent ───────────────────────── */
  function setTheme(theme) { store.state.settings.theme = theme; document.documentElement.dataset.theme = theme; store.save(); }
  function setAccent(accent) { store.state.settings.accent = accent; document.documentElement.dataset.accent = accent; store.save(); }
  function quickToggleTheme() {
    const order = ["dark", "light", "midnight"];
    const cur = store.state.settings.theme;
    setTheme(order[(order.indexOf(cur) + 1) % order.length]);
    toast(`Theme: ${store.state.settings.theme}`);
    refreshVisibleSettings();
  }
  const refreshVisibleSettings = () => {
    /* keep the settings view in sync if it is on screen */
    const view = viewOf(store.activeTab()?.url);
    if (view === "settings") NB.pages.settings(pageHost(), api());
  };
  const applySettings = () => {
    document.documentElement.dataset.theme = store.state.settings.theme;
    document.documentElement.dataset.accent = store.state.settings.accent;
    if (!native) $("#netChip").textContent = "Preview";
  };

  /* ───────────────────────── zoom ───────────────────────── */
  const setZoom = (z) => {
    zoom = Math.min(2, Math.max(0.5, Math.round(z * 100) / 100));
    if (native && currentSurface === "native") {
      nativeAction("tab.zoom", { factor: zoom });
      $("#zoomChip").textContent = Math.round(zoom * 100) + "%";
      return;
    }
    pageHost().style.zoom = String(zoom);
    webSurface().style.zoom = String(zoom);
    $("#zoomChip").textContent = Math.round(zoom * 100) + "%";
  };

  /* ───────────────────────── find in page ───────────────────────── */
  function openFind() {
    if (currentSurface === "native") {
      $("#findbar").hidden = false;
      $("#findInput").focus();
      $("#findInput").select();
      scheduleStage();
      return;
    }
    if (currentSurface === "web") {
      $("#findbar").hidden = false;
      $("#findInput").value = "";
      $("#findStatus").textContent = "built-ins only";
      $("#findInput").focus();
      if (!findNoticeShown) { toast("Find works on built-in pages — web surfaces are cross-origin"); findNoticeShown = true; }
      return;
    }
    $("#findbar").hidden = false;
    $("#findStatus").textContent = "";
    $("#findInput").focus();
    $("#findInput").select();
  }
  const closeFind = () => {
    $("#findbar").hidden = true;
    $("#findInput").value = "";
    $("#findStatus").textContent = "";
    lastFind = "";
    if (native && currentSurface === "native") nativeAction("tab.find", { text: "" });
    scheduleStage();
  };
  function runFind(backwards = false, repeat = false) {
    const q = $("#findInput").value;
    if (native && currentSurface === "native") {
      nativeAction("tab.find", { text: q, backwards, next: repeat && lastFind === q });
      if (!q) $("#findStatus").textContent = "";
      lastFind = q;
      return;
    }
    if (!q) { $("#findStatus").textContent = ""; return; }
    let ok = false;
    try { ok = window.find(q, false, backwards, true, false, false, false); } catch { ok = false; }
    $("#findStatus").textContent = ok ? "found" : "none";
  }

  /* ───────────────────────── shortcut sheet ───────────────────────── */
  const SHORTCUTS = [
    ["Command palette", ["Ctrl", "K"]],
    ["Focus command bar", ["Ctrl", "L"]],
    ["New stream", ["Ctrl", "T"]],
    ["Close stream", ["Ctrl", "W"]],
    ["Reopen palette with selection…", ["Ctrl", "K"]],
    ["Bookmark page", ["Ctrl", "D"]],
    ["Find in page", ["Ctrl", "F"]],
    ["Reload surface", ["Ctrl", "R"]],
    ["Back / Forward", ["Alt", "←/→"]],
    ["Home deck", ["Alt", "Home"]],
    ["Next / previous stream", ["Ctrl", "Tab"]],
    ["Jump to stream 1–9", ["Ctrl", "1…9"]],
    ["Home · g then", ["H"]],
    ["Board · g then", ["B"]],
    ["Library · g then", ["L"]],
    ["Timeline · g then", ["T"]],
    ["Downloads · g then", ["D"]],
    ["Settings · g then", ["S"]],
    ["Zoom in / out / reset", ["Ctrl", "+/−/0"]],
    ["Toggle insight panel", ["Ctrl", "."]],
    ["This sheet", ["Ctrl", "/"]],
  ];
  function toggleShortcutSheet(force) {
    const sheet = $("#shortcutSheet");
    const show = force ?? sheet.hidden;
    sheet.hidden = !show;
    if (show) $("#sheetGrid").innerHTML = SHORTCUTS.map(([label, keys]) => `
      <div class="shortcut-row"><b>${esc(label)}</b><span class="shortcut-keys">${keys.map(k => `<kbd>${esc(k)}</kbd>`).join("")}</span></div>`).join("");
  }

  /* ───────────────────────── palette content ───────────────────────── */
  const paletteIcon = (p) => p;
  function buildPaletteItems() {
    const s = store.state;
    const cmd = (label, run, keys, keywords = "") => ({ group: "Commands", label, run, keys, keywords });
    const items = [
      cmd("New stream", newTab, "Ctrl T", "open tab create"),
      cmd("Close current stream", () => closeTab(s.activeTabId), "Ctrl W", "tab"),
      cmd("Reload surface", reload, "Ctrl R", "refresh"),
      cmd("Go back", goBack, "Alt ←"), cmd("Go forward", goForward, "Alt →"),
      cmd("Home Deck", () => navigate("nimrod://home"), "g H", "new tab start"),
      cmd("The Board — tab kanban", () => navigate("nimrod://board"), "g B", "kanban lanes focus"),
      cmd("Library — bookmarks", () => navigate("nimrod://library"), "g L", "saved"),
      cmd("Timeline — history", () => navigate("nimrod://timeline"), "g T", "recent"),
      cmd("Downloads", () => navigate("nimrod://downloads"), "g D"),
      cmd("Settings", () => navigate("nimrod://settings"), "g S", "preferences theme"),
      cmd("About NikBrowse", () => navigate("nimrod://about"), "", "version milestone"),
      cmd("Bookmark this page", () => toggleBookmarkCurrent(), "Ctrl D", "save star"),
      cmd("Copy link address", copyCurrentLink, "", "clipboard url"),
      cmd("Open on the web ↗", openCurrentOnWeb, "", "external browser"),
      cmd("Find in page", openFind, "Ctrl F"),
      cmd("Zoom in", () => setZoom(zoom + 0.1), "Ctrl +"), cmd("Zoom out", () => setZoom(zoom - 0.1), "Ctrl −"), cmd("Reset zoom", () => setZoom(1), "Ctrl 0"),
      cmd("Toggle insight panel", toggleInsight, "Ctrl .", "privacy sidebar"),
      cmd("Toggle theme (dark / light / midnight)", quickToggleTheme, "", "appearance dark light oled"),
      ...(native ? [
        cmd("New private tab", () => nativeAction("tab.new", { private: true }).then(refocusAddress), "Ctrl Shift N", "incognito"),
        cmd("Reopen closed tab", () => nativeAction("tab.reopen"), "Ctrl Shift T", "undo"),
        cmd("Print page", () => nativeAction("tab.print"), "Ctrl P", "pdf paper"),
        cmd("Developer tools", () => nativeAction("tab.devtools"), "", "inspect console"),
        cmd("Export session", () => navigate("nimrod://settings"), "", "download backup"),
      ] : []),
      cmd("Keyboard shortcuts sheet", () => toggleShortcutSheet(true), "Ctrl /", "keys help"),
      ...(!native ? [cmd("Reset preview", () => { if (confirm("Reset this preview?")) { store.resetAll(); applySettings(); renderAll(); activateTab(store.state.tabs[0].id); } }, "", "wipe clean")] : []),
    ];
    for (const t of s.tabs) {
      items.push({ group: "Tabs", label: t.title, hint: `${t.orbit} · ${t.url}`, keywords: t.url, icon: paletteIcon('<path d="M4 7h16M4 12h16M4 17h10"/>'), run: () => activateTab(t.id), keys: "" });
    }
    for (const b of s.bookmarks) {
      items.push({ group: "Bookmarks", label: b.title, hint: b.url, keywords: b.url + " " + (b.tag || ""), icon: '<path d="M7 4h10a1 1 0 0 1 1 1v15l-6-4.2L6 20V5a1 1 0 0 1 1-1z"/>', run: () => navigate(b.url), keys: "" });
    }
    for (const h of s.history.slice(0, 60)) {
      items.push({ group: "History", label: h.title, hint: h.url, keywords: h.url, icon: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>', run: () => navigate(h.url), keys: "" });
    }
    return items;
  }

  function togglePalette(prefill) {
    if (NB.palette.open) { NB.palette.hide(); return; }
    NB.palette.register(buildPaletteItems());
    NB.palette.show(prefill || "");
  }

  function toggleBookmarkCurrent() {
    const tab = store.activeTab(); if (!tab) return;
    if (native) {
      if (tab.private || !/^https?:/i.test(tab.url)) return;
      return nativeAction("bookmark.toggle").then(result => {
        if (result) toast(result.bookmarked ? "Bookmark added" : "Bookmark removed");
      });
    }
    const added = store.toggleBookmark({ title: tab.title, url: tab.url });
    $("#bookmarkBtn").classList.toggle("active", added);
    toast(added ? "Bookmarked — see Library (g l)" : "Bookmark removed");
  }

  async function copyCurrentLink() {
    const tab = store.activeTab(); if (!tab) return;
    try { await navigator.clipboard.writeText(tab.url); toast("Link copied"); }
    catch {
      const ta = document.createElement("textarea");
      ta.value = tab.url; document.body.appendChild(ta); ta.select();
      try { document.execCommand("copy"); toast("Link copied"); } catch { toast("Copy failed — select the address bar text"); }
      ta.remove();
    }
  }

  function openCurrentOnWeb() {
    const tab = store.activeTab(); if (!tab || isBuiltin(tab.url)) { toast("Built-in pages live inside NikBrowse"); return; }
    if (native) return nativeAction("tab.new", { url: tab.url, private: !!tab.private });
    window.open(tab.url, "_blank", "noopener,noreferrer");
  }

  /* ───────────────────────── boot & wiring ───────────────────────── */
  function scheduleStage() {
    if (!native || stageUpdate) return;
    stageUpdate = requestAnimationFrame(() => {
      stageUpdate = 0;
      const tab = store.activeTab();
      if (!tab) return;
      const surface = $("#nativeSurface");
      const modal = NB.palette.open || !$("#shortcutSheet").hidden || !$("#nativeMessage").hidden || !$("#pageMenu").hidden;
      const show = currentSurface === "native" && !modal;
      const rect = surface.getBoundingClientRect();
      const findOffset = $("#findbar").hidden ? 0 : $("#findbar").offsetHeight + 14;
      const bounds = show ? {
        x: Math.ceil(rect.left), y: Math.ceil(rect.top) + findOffset,
        width: Math.floor(rect.width), height: Math.max(0, Math.floor(rect.height) - findOffset),
      } : { x: 0, y: 0, width: 0, height: 0 };
      const focus = show && bounds.height > 0 && requestPageFocus;
      const key = JSON.stringify([tab.id, bounds]);
      if (key === previousStage && !focus) return;
      previousStage = key;
      if (focus) requestPageFocus = false;
      invoke("stage.bounds", { id: Number(tab.id), ...bounds, focus }).catch(() => { previousStage = ""; });
    });
  }

  function renderNativeTab(snapshot) {
    if (!Array.isArray(snapshot.tabs)) return;
    const tabs = snapshot.tabs.map(tab => ({
      ...tab, id: String(tab.id),
      title: builtins[tab.url]?.title || tab.title || domainOf(tab.url) || "New tab",
    }));
    const current = store.activeTab();
    store.adoptTabs(tabs, String(snapshot.active));
    const tab = store.activeTab();
    if (!tab) return;
    const changed = renderedTab !== tab.id || renderedUrl !== tab.url;
    const sameStream = current?.id === tab.id;
    if (!sameStream) {
      $("#findbar").hidden = true;
      $("#findInput").value = "";
      $("#findStatus").textContent = "";
      lastFind = "";
    }
    renderedTab = tab.id;
    renderedUrl = tab.url;
    document.body.classList.toggle("private-tab", !!tab.private);
    if (isBuiltin(tab.url)) {
      if (changed || tab.url === "nimrod://board") applyBuiltin(viewOf(tab.url));
    } else {
      if (currentSurface !== "native") {
        currentSurface = "native";
        pageHost().hidden = true;
        webSurface().hidden = true;
        $("#nativeSurface").hidden = false;
        renderRail(null);
      }
    }
    const message = $("#nativeMessage");
    const prompt = tab.permission;
    message.hidden = !(prompt || tab.error);
    if (prompt) {
      $("#nativeMessageTitle").textContent = "Site permission";
      $("#nativeMessageText").textContent = `${prompt.origin} wants to ${prompt.description}.`;
      $("#nativeAllow").hidden = false;
      $("#nativeDeny").textContent = "Block";
      $("#nativeDeny").hidden = false;
    } else if (tab.error) {
      $("#nativeMessageTitle").textContent = "This page couldn’t open";
      $("#nativeMessageText").textContent = tab.error;
      $("#nativeAllow").hidden = true;
      $("#nativeDeny").textContent = "Try again";
      $("#nativeDeny").hidden = false;
    }
    $("#permissionId").value = prompt?.id ?? "";
    updateChrome(tab.url, tab.title);
    renderAll();
    scheduleStage();
  }

  async function refreshRecords(kind) {
    if (!native) return;
    const { records } = await invoke("records.list", { kind });
    const time = (row) => row.ts ? new Date(row.ts * 1000).toISOString() : new Date().toISOString();
    if (kind === "history") store.state.history = records.map(row => ({ ...row, title: row.title || domainOf(row.url), time: time(row) }));
    else if (kind === "bookmarks") store.state.bookmarks = records.map(row => ({ ...row, title: row.title || domainOf(row.url), added: time(row) }));
    else store.state.downloads = records.map(row => ({ ...row, time: time(row) }));
    const active = store.activeTab();
    if (active && kind === "bookmarks") $("#bookmarkBtn").classList.toggle("active", store.isBookmarked(active.url));
    window.dispatchEvent(new CustomEvent("deck:records", { detail: kind }));
  }

  function bindNative() {
    nativeBridge.onEvent((name, payload) => {
      if (name === "tabs") {
        gotNativeSnapshot = true;
        renderNativeTab(payload);
      } else if (name === "find" && !$("#findbar").hidden) {
        $("#findStatus").textContent = payload.count ? `${payload.active} / ${payload.count}` : "No matches";
      } else if (name === "records") {
        if (payload.kind === "downloads") {
          clearTimeout(recordRefresh);
          recordRefresh = setTimeout(() => refreshRecords("downloads").catch(() => {}), 100);
        } else {
          refreshRecords(payload.kind).catch(() => {});
        }
      } else if (name === "filter-refresh") {
        toast(payload.success ? "EasyList updated" : "EasyList refresh failed. Existing rules are still active.");
      } else if (name === "shortcut") {
        const commands = { address: refocusAddress, palette: togglePalette, find: openFind,
          back: goBack, forward: goForward, reload, zoomIn: () => setZoom(zoom + 0.1),
          zoomOut: () => setZoom(zoom - 0.1), zoomReset: () => setZoom(1),
          print: () => nativeAction("tab.print") };
        commands[payload.action]?.();
      }
    });
    invoke("tab.list").then(payload => { if (!gotNativeSnapshot) renderNativeTab(payload); }).catch(error => toast(error.message));
    const poll = () => invoke("stats").then(result => { nativeBlocked = result.blocked; updatePulse(); }).catch(() => {});
    poll();
    setInterval(poll, 5000);
    const resize = new ResizeObserver(scheduleStage);
    resize.observe($("#stage"));
    resize.observe($("#findbar"));
    const modal = new MutationObserver(scheduleStage);
    for (const element of [$("#palette"), $("#shortcutSheet"), $("#nativeMessage"), $("#pageMenu")]) {
      modal.observe(element, { attributes: true, attributeFilter: ["hidden"] });
    }
    window.addEventListener("resize", scheduleStage);
    ["history", "bookmarks", "downloads"].forEach(kind => refreshRecords(kind).catch(() => {}));
    $("#nativeAllow").addEventListener("click", () => nativeAction("permission.answer", { id: Number($("#permissionId").value), allow: true }));
    $("#nativeDeny").addEventListener("click", () => $("#permissionId").value
      ? nativeAction("permission.answer", { id: Number($("#permissionId").value), allow: false })
      : reload());
  }

  function renderAll() {
    renderOrbits();
    renderStreams();
    updatePulse();
  }

  function bindChrome() {
    $("#newTabBtn").addEventListener("click", newTab);
    $("#openPaletteBtn").addEventListener("click", () => togglePalette());
    $("#paletteBtn").addEventListener("click", () => togglePalette());
    $("#backBtn").addEventListener("click", goBack);
    $("#fwdBtn").addEventListener("click", goForward);
    $("#reloadBtn").addEventListener("click", reload);
    $("#homeBtn").addEventListener("click", () => navigate("nimrod://home"));
    $("#bookmarkBtn").addEventListener("click", toggleBookmarkCurrent);
    $("#openWebBtn").addEventListener("click", openCurrentOnWeb);
    $("#insightToggleBtn").addEventListener("click", toggleInsight);
    $("#insCopyLink").addEventListener("click", copyCurrentLink);
    $("#readLater").addEventListener("click", () => {
      const tab = store.activeTab();
      if (!tab || tab.private || !/^https?:/i.test(tab.url)) return;
      if (store.state.queue.some(item => item.url === tab.url)) {
        toast("Already on your reading list");
        return;
      }
      store.state.queue.unshift({
        id: crypto.randomUUID(), title: tab.title, url: tab.url, source: domainOf(tab.url), done: false,
      });
      store.save();
      toast("Added to your reading list");
    });
    $("#insBookmark").addEventListener("click", toggleBookmarkCurrent);
    $("#insOpenWeb").addEventListener("click", openCurrentOnWeb);
    $("#fallbackOpenWeb").addEventListener("click", openCurrentOnWeb);

    $("#commandForm").addEventListener("submit", (e) => { e.preventDefault(); submitCommand($("#commandInput").value); });
    $("#commandInput").addEventListener("focus", (e) => e.target.select());

    $("#privateTabBtn").addEventListener("click", () => nativeAction("tab.new", { private: true }).then(refocusAddress));
    $("#siteBlocking").addEventListener("click", () => nativeAction("site.blocking.toggle"));
    $("#resetPermissions").addEventListener("click", () => nativeAction("site.permissions.reset")
      .then(result => { if (result) toast("Site permissions reset"); }));
    $("#clearSiteData").addEventListener("click", () => {
      if (confirm("Clear this site’s stored data? You may be signed out.")) {
        nativeAction("site.data.clear").then(result => { if (result) toast("Clearing site data"); });
      }
    });
    const workspace = $("#moveWorkspace");
    workspace.replaceChildren(...NB_SEED.orbits.map(orbit => new Option(orbit.label, orbit.id)));
    workspace.addEventListener("change", () => {
      const tab = store.activeTab();
      if (tab) updateTab(tab.id, { orbit: workspace.value });
    });
    bindBrowserMenu();
    $("#insNotes").addEventListener("input", (e) => {
      const d = e.target.dataset.domain; if (!d) return;
      store.state.notes[d] = e.target.value;
      store.save();
    });

    webSurface().addEventListener("load", () => {
      window.clearTimeout(frameLoadTimer);
      if (currentSurface !== "web") return;
      $("#frameFallback").hidden = true;
      $("#insEmbed").textContent = "loaded";
      setStatus("Surface loaded");
    });

    if (window.NativeBridge && window.NativeBridge.available) {
      const nbInvoke = (cmd) => () => window.NativeBridge.invoke(cmd).catch(() => toast("Native bridge error"));
      $("#winMin").addEventListener("click", nbInvoke("window.minimize"));
      $("#winClose").addEventListener("click", nbInvoke("window.close"));
      $("#winMax").addEventListener("click", nbInvoke("window.toggle_maximize"));
    } else {
      $("#winMin").addEventListener("click", () => toast("Minimise lives in the native window frame — this preview stays put"));
      $("#winClose").addEventListener("click", () => toast("Close is handled by the native CEF window (try Alt+F4 in the real build)"));
      $("#winMax").addEventListener("click", async () => {
        try {
          if (document.fullscreenElement) await document.exitFullscreen();
          else await document.documentElement.requestFullscreen();
        } catch { toast("Fullscreen not available in this context"); }
      });
    }

    /* find bar */
    $("#findInput").addEventListener("input", () => runFind(false));
    $("#findInput").addEventListener("keydown", (e) => {
      if (e.key === "Enter") { e.preventDefault(); runFind(e.shiftKey, true); }
      else if (e.key === "Escape") { e.preventDefault(); closeFind(); }
    });
    $("#findNext").addEventListener("click", () => runFind(false, true));
    $("#findPrev").addEventListener("click", () => runFind(true, true));
    $("#findClose").addEventListener("click", closeFind);

    /* overlays */
    $("#shortcutSheet").addEventListener("click", (e) => { if (e.target.hasAttribute("data-close-sheet")) toggleShortcutSheet(false); });
    NB.palette.bind();
  }

  function bindBrowserMenu() {
    const menu = $("#pageMenu");
    const button = $("#pageMenuBtn");
    const items = () => $$("button:not(:disabled)", menu)
      .filter(item => native || !item.classList.contains("native-only"));
    const open = (visible, restoreFocus = false) => {
      menu.hidden = !visible;
      button.setAttribute("aria-expanded", String(visible));
      menu.querySelector('[data-browser-action="zoomReset"]').textContent = $("#zoomChip").textContent;
      if (visible) items()[0]?.focus();
      else if (restoreFocus) button.focus();
    };
    button.addEventListener("click", () => open(menu.hidden));
    document.addEventListener("pointerdown", (event) => {
      if (!menu.hidden && !menu.contains(event.target) && !button.contains(event.target)) open(false);
    });
    menu.addEventListener("keydown", (event) => {
      const list = items();
      const index = list.indexOf(document.activeElement);
      if (event.key === "Escape" || event.key === "Tab") {
        if (event.key === "Escape") event.preventDefault();
        open(false, true);
      } else if (["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) {
        event.preventDefault();
        const step = event.key === "ArrowDown" ? 1 : list.length - 1;
        const next = event.key === "Home" ? 0 : event.key === "End" ? list.length - 1 : (index + step) % list.length;
        list[next]?.focus();
      }
    });
    const actions = {
      new: newTab,
      openFile: () => nativeAction("file.open"),
      private: () => nativeAction("tab.new", { private: true }).then(refocusAddress),
      reopen: () => nativeAction("tab.reopen"),
      find: openFind,
      zoomOut: () => setZoom(zoom - 0.1),
      zoomReset: () => setZoom(1),
      zoomIn: () => setZoom(zoom + 0.1),
      print: () => nativeAction("tab.print"),
      fullscreen: () => nativeAction("window.fullscreen"),
      devtools: () => nativeAction("tab.devtools"),
      bookmarks: () => navigate("nimrod://library"),
      history: () => navigate("nimrod://timeline"),
      downloads: () => navigate("nimrod://downloads"),
      settings: () => navigate("nimrod://settings"),
    };
    items().forEach(item => item.addEventListener("click", () => {
      open(false, true);
      actions[item.dataset.browserAction]?.();
    }));
  }

  /* global keyboard map */
  let gPending = 0;
  const isTyping = (t) => t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT" || t.isContentEditable);

  window.addEventListener("keydown", (e) => {
    const mod = e.ctrlKey || e.metaKey;
    const key = e.key;

    /* let the palette consume its own keys */
    if (NB.palette.open) return;
    if (!$("#shortcutSheet").hidden) { if (key === "Escape") toggleShortcutSheet(false); return; }

    if (mod && key.toLowerCase() === "k") { e.preventDefault(); togglePalette(); return; }
    if (mod && key.toLowerCase() === "l") { e.preventDefault(); const i = $("#commandInput"); i.focus(); i.select(); return; }
    if (mod && key.toLowerCase() === "t") {
      e.preventDefault();
      if (native && e.shiftKey) nativeAction("tab.reopen"); else newTab();
      return;
    }
    if (native && mod && e.shiftKey && key.toLowerCase() === "n") {
      e.preventDefault(); nativeAction("tab.new", { private: true }).then(refocusAddress); return;
    }
    if (mod && key.toLowerCase() === "w") { e.preventDefault(); closeTab(store.state.activeTabId); return; }
    if (mod && key.toLowerCase() === "d") { e.preventDefault(); toggleBookmarkCurrent(); return; }
    if (mod && key.toLowerCase() === "f") { e.preventDefault(); openFind(); return; }
    if (native && mod && key.toLowerCase() === "o") { e.preventDefault(); nativeAction("file.open"); return; }
    if (native && mod && key.toLowerCase() === "p") { e.preventDefault(); nativeAction("tab.print"); return; }
    if (mod && key.toLowerCase() === "r") { e.preventDefault(); reload(); return; }
    if (mod && key === "/") { e.preventDefault(); toggleShortcutSheet(); return; }
    if (mod && key === ".") { e.preventDefault(); toggleInsight(); return; }
    if (mod && (key === "=" || key === "+")) { e.preventDefault(); setZoom(zoom + 0.1); return; }
    if (mod && key === "-") { e.preventDefault(); setZoom(zoom - 0.1); return; }
    if (mod && key === "0") { e.preventDefault(); setZoom(1); return; }

    /* Ctrl+1..9 jump streams in orbit */
    if (mod && /^[1-9]$/.test(key)) {
      const tabs = store.orbitTabs();
      const i = Number(key) - 1;
      if (tabs[i]) { e.preventDefault(); activateTab(tabs[i].id); }
      return;
    }

    /* Ctrl+Tab cycle */
    if (mod && key === "Tab") {
      e.preventDefault();
      const tabs = store.orbitTabs().slice().sort((a, b) => (b.pinned - a.pinned));
      if (tabs.length > 1) {
        const idx = tabs.findIndex(t => t.id === store.state.activeTabId);
        const next = tabs[(idx + (e.shiftKey ? -1 : 1) + tabs.length) % tabs.length];
        activateTab(next.id);
      }
      return;
    }

    if (e.altKey && key === "ArrowLeft") { e.preventDefault(); goBack(); return; }
    if (e.altKey && key === "ArrowRight") { e.preventDefault(); goForward(); return; }
    if (e.altKey && key === "Home") { e.preventDefault(); navigate("nimrod://home"); return; }

    /* g-sequences (only when not typing) */
    if (!isTyping(e.target)) {
      if (key.toLowerCase() === "g" && !mod && !e.altKey) { gPending = Date.now(); return; }
      if (gPending && Date.now() - gPending < 1100) {
        const map = { h: "nimrod://home", b: "nimrod://board", l: "nimrod://library", t: "nimrod://timeline", d: "nimrod://downloads", s: "nimrod://settings" };
        const dest = map[key.toLowerCase()];
        if (dest) { e.preventDefault(); gPending = 0; navigate(dest); return; }
      }
      gPending = 0;
    }

    if (key === "Escape") {
      if (!$("#findbar").hidden) { closeFind(); return; }
      if (document.activeElement === $("#commandInput")) $("#commandInput").blur();
    }
  });

  /* clock + date ticking */
  const tickClock = () => {
    const now = new Date();
    const t = now.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
    $("#clockChip").textContent = t;
    $$("[data-clock]").forEach(n => n.textContent = now.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", second: "2-digit" }));
    $$("[data-fulldate]").forEach(n => n.textContent = now.toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long", year: "numeric" }));
  };

  /* ───────────────────────── go ───────────────────────── */
  function boot() {
    $("#insight").classList.add("collapsed");
    $("#insightToggleBtn").setAttribute("aria-expanded", "false");
    if (native) store.useNative();
    applySettings();
    bindChrome();
    renderAll();
    setInterval(tickClock, 1000);
    tickClock();

    if (native) {
      bindNative();
      return;
    }

    /* startup policy */
    const startup = store.state.settings.startup;
    let active = store.activeTab();
    if (startup === "home") {
      const home = store.state.tabs.find(t => t.url === "nimrod://home" && t.orbit === store.state.orbit)
                || store.addTab({ url: "nimrod://home", title: "Home Deck", orbit: store.state.orbit, lane: "now" });
      store.setActiveTab(home.id);
      active = store.activeTab();
      renderAll();
    }
    restoreTab(active, false);
    setStatus("Ready — Ctrl+K for the palette");
    updatePulse();
  }

  /* expose minimal handle for debugging in the preview console */
  window.NikBrowse = { store, navigate, version: "0.1.7-deck" };

  boot();
})();
