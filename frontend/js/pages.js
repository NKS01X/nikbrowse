/* ═══════════════════════════════════════════════════════════════
   NikBrowse · built-in pages — rendered into #pageHost.
   Each renderer gets (el, api) where api = { navigate, toast, ... }
   ═══════════════════════════════════════════════════════════════ */

window.NB = window.NB || {};

NB.pages = (() => {
  const seed = window.NB_SEED;
  const store = () => NB.store.state;

  const IC = {
    home: '<path d="M4 11l8-7 8 7"/><path d="M6.5 9.5V20h11V9.5"/>',
    board: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M9.5 5v14M15 5v14"/>',
    library: '<path d="M7 4h10a1 1 0 0 1 1 1v15l-6-4.2L6 20V5a1 1 0 0 1 1-1z"/>',
    history: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
    download: '<path d="M12 4v11"/><path d="M7.5 11.5L12 16l4.5-4.5"/><path d="M5 19h14"/>',
    gear: '<circle cx="12" cy="12" r="3.2"/><path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1 1.55V21a2 2 0 1 1-4 0v-.09a1.7 1.7 0 0 0-1-1.55 1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.7 1.7 0 0 0 .34-1.87 1.7 1.7 0 0 0-1.55-1H3a2 2 0 1 1 0-4h.09a1.7 1.7 0 0 0 1.55-1 1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.7 1.7 0 0 0 1.87.34h0a1.7 1.7 0 0 0 1-1.55V3a2 2 0 1 1 4 0v.09a1.7 1.7 0 0 0 1 1.55h0a1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.7 1.7 0 0 0-.34 1.87v0a1.7 1.7 0 0 0 1.55 1H21a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.51 1z"/>',
    globe: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18"/><path d="M12 3a15 15 0 0 1 0 18a15 15 0 0 1 0-18z"/>',
    x: '<path d="M7 7l10 10M17 7L7 17"/>',
    external: '<path d="M14 5h5v5"/><path d="M19 5l-8 8"/><path d="M11 7H6a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2v-5"/>',
    file: '<path d="M7 3h7l5 5v13a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z"/><path d="M14 3v5h5"/>',
    shield: '<path d="M12 22s8-3.6 8-10V5l-8-3-8 3v7c0 6.4 8 10 8 10z"/><path d="M9.5 12l2 2 3.5-4"/>',
    bolt: '<path d="M13 2L4.5 13.5H11L9.5 22 18 10.5h-6.5L13 2z"/>',
    check: '<path d="M5 13l4.5 4.5L19 8"/>',
    trash: '<path d="M4 7h16"/><path d="M9 7V4h6v3"/><path d="M6.5 7l1.2 13a2 2 0 0 0 2 1.8h4.6a2 2 0 0 0 2-1.8L17.5 7"/>',
    arrowRight: '<path d="M5 12h14"/><path d="M13 6l6 6-6 6"/>',
  };
  const icon = (name, size = 16) =>
    `<svg viewBox="0 0 24 24" width="${size}" height="${size}" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${IC[name] || IC.globe}</svg>`;

  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const hashHue = (str) => { let h = 0; for (let i = 0; i < str.length; i++) h = (h * 31 + str.charCodeAt(i)) >>> 0; return h % 360; };
  const domainOf = (url) => { try { return new URL(url).hostname.replace(/^www\./, ""); } catch { return String(url); } };
  const favicon = (url, label) => {
    const d = domainOf(url);
    const letter = esc((label || d || "N").trim().charAt(0).toUpperCase());
    const h = hashHue(d);
    return `<span class="favicon" style="background:linear-gradient(140deg,hsl(${h} 65% 52%),hsl(${(h + 48) % 360} 70% 38%))">${letter}</span>`;
  };
  const fmtDay = (iso) => {
    const d = new Date(iso), now = new Date();
    const day = new Date(d.getFullYear(), d.getMonth(), d.getDate());
    const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
    const diff = Math.round((today - day) / 86400000);
    if (diff === 0) return "Today";
    if (diff === 1) return "Yesterday";
    return d.toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "long" });
  };
  const fmtTime = (iso) => new Date(iso).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });

  /* ───────────────────────── HOME DECK ───────────────────────── */
  function home(el, api) {
    const s = store();
    const hour = new Date().getHours();
    const greeting = hour < 5 ? "Night owl mode" : hour < 12 ? "Good morning" : hour < 18 ? "Good afternoon" : "Good evening";

    el.innerHTML = `
      <div class="page home-page">
        <div class="home-inner">
          <div class="home-top">
            <div>
              <p class="home-greeting">${greeting} · Nik</p>
              <div class="home-clock" data-clock>--:--</div>
              <div class="home-date" data-fulldate></div>
            </div>
            <div class="intention-box">
              <label for="intentionInput">Today’s intention</label>
              <input id="intentionInput" class="intention-input" type="text" maxlength="90"
                     placeholder="One sentence for today…" autocomplete="off" />
            </div>
          </div>

          <div class="home-grid">
            <div class="home-panel">
              <h3>Flight deck <a href="nimrod://settings" data-nav>Configure →</a></h3>
              <div class="tile-grid">
                ${seed.tiles.map(t => `
                  <button class="tile" data-url="${esc(t.url)}" title="${esc(t.url)}">
                    <span class="tile-icon" style="background:${esc(t.tint)}">${icon(t.icon, 20)}</span>
                    <span class="tile-name">${esc(t.name)}</span>
                    ${t.badge ? `<span class="tile-badge">${esc(t.badge)}</span>` : ""}
                  </button>`).join("")}
              </div>
              <div class="home-stats">
                <div class="hstat"><b data-stat="blocked">0</b><span>blocked</span></div>
                <div class="hstat"><b>${s.tabs.length}</b><span>streams</span></div>
                <div class="hstat"><b>${s.bookmarks.length}</b><span>bookmarks</span></div>
                <div class="hstat"><b>118,204</b><span>rules loaded</span></div>
              </div>
            </div>

            <div class="home-panel">
              <h3>Reading queue <a href="nimrod://library" data-nav>Library →</a></h3>
              <div class="queue-list">
                ${s.queue.map(q => `
                  <label class="queue-item ${q.done ? "done" : ""}" data-qid="${esc(q.id)}">
                    <input type="checkbox" ${q.done ? "checked" : ""} />
                    <span class="queue-title">${esc(q.title)}</span>
                    <span class="queue-source">${esc(q.source)}</span>
                  </label>`).join("")}
              </div>
            </div>
          </div>
        </div>
      </div>`;

    /* bindings */
    el.querySelectorAll("[data-url]").forEach(b => b.addEventListener("click", () => api.navigate(b.dataset.url)));
    el.querySelectorAll("[data-nav]").forEach(a => a.addEventListener("click", (e) => { e.preventDefault(); api.navigate(a.getAttribute("href")); }));

    const intention = el.querySelector("#intentionInput");
    intention.value = s.settings.intention || "";
    intention.addEventListener("input", () => { s.settings.intention = intention.value; NB.store.save(); });

    el.querySelectorAll(".queue-item").forEach(item => {
      item.querySelector("input").addEventListener("change", (e) => {
        const q = s.queue.find(q => q.id === item.dataset.qid);
        if (q) { q.done = e.target.checked; NB.store.save(); item.classList.toggle("done", q.done); }
      });
    });
  }

  /* ───────────────────────── THE BOARD ───────────────────────── */
  function board(el, api) {
    const s = store();
    const lanes = [
      { id: "now", label: "Now", hint: "Active focus" },
      { id: "next", label: "Next", hint: "Up after this" },
      { id: "parked", label: "Parked", hint: "Not now" },
    ];

    const render = () => {
      const tabs = NB.store.orbitTabs();
      el.innerHTML = `
        <div class="page">
          <div class="page-header">
            <div class="page-kicker">Stream board · ${esc(s.orbit)} orbit</div>
            <h1>Where your attention goes</h1>
            <p class="page-sub">${tabs.length} stream${tabs.length === 1 ? "" : "s"} in this orbit. Drag cards between lanes — the first Now card is your focus.</p>
          </div>
          <div class="board-wrap">
            ${lanes.map(lane => {
              const laneTabs = tabs.filter(t => t.lane === lane.id);
              return `
                <div class="board-col" data-lane="${lane.id}">
                  <div class="board-col-head"><span>${lane.label}</span><span class="col-count">${laneTabs.length}</span></div>
                  <div class="board-list">
                    ${laneTabs.map((t, i) => `
                      <div class="board-card" draggable="true" data-id="${esc(t.id)}">
                        <div class="board-card-top">
                          ${favicon(t.url, t.title)}
                          <div class="board-card-title">${esc(t.title)}</div>
                        </div>
                        <div class="board-card-domain">${esc(domainOf(t.url))}</div>
                        <div class="board-card-foot">
                          <select class="lane-select" aria-label="Move card">
                            ${lanes.map(l => `<option value="${l.id}" ${l.id === t.lane ? "selected" : ""}>${l.label}</option>`).join("")}
                          </select>
                          ${lane.id === "now" && i === 0 ? '<span class="focus-chip">Focus</span>' : ""}
                        </div>
                      </div>`).join("")}
                  </div>
                </div>`;
            }).join("")}
          </div>
          <p class="board-hint">tip — boards are per orbit: switch orbits from the title strip to board Work or Research streams.</p>
        </div>`;

      el.querySelectorAll(".board-card").forEach(card => {
        card.addEventListener("click", (e) => {
          if (e.target.closest("select")) return;
          api.activateTab(card.dataset.id);
        });
        card.addEventListener("dragstart", (e) => {
          card.classList.add("dragging");
          e.dataTransfer.setData("text/plain", card.dataset.id);
          e.dataTransfer.effectAllowed = "move";
        });
        card.addEventListener("dragend", () => card.classList.remove("dragging"));
        card.querySelector(".lane-select").addEventListener("change", (e) => {
          NB.store.updateTab(card.dataset.id, { lane: e.target.value });
          api.onTabsChanged();
          render();
        });
      });
      el.querySelectorAll(".board-col").forEach(col => {
        col.addEventListener("dragover", (e) => { e.preventDefault(); e.dataTransfer.dropEffect = "move"; col.classList.add("drag-over"); });
        col.addEventListener("dragleave", () => col.classList.remove("drag-over"));
        col.addEventListener("drop", (e) => {
          e.preventDefault(); col.classList.remove("drag-over");
          const id = e.dataTransfer.getData("text/plain");
          if (id) { NB.store.updateTab(id, { lane: col.dataset.lane }); api.onTabsChanged(); render(); }
        });
      });
    };
    render();
  }

  /* ───────────────────────── LIBRARY ───────────────────────── */
  function library(el, api) {
    const s = store();
    let filter = "all", q = "";
    const tags = ["all", ...new Set(s.bookmarks.map(b => b.tag || "personal"))];

    const render = () => {
      const list = s.bookmarks.filter(b =>
        (filter === "all" || b.tag === filter) &&
        (!q || (b.title + " " + b.url).toLowerCase().includes(q)));
      el.innerHTML = `
        <div class="page">
          <div class="page-header">
            <div class="page-kicker">Library · ${s.bookmarks.length} saved</div>
            <h1>Everything worth keeping</h1>
            <p class="page-sub">One bookmark per truth. Search, filter by orbit, or press Ctrl+D on any page.</p>
          </div>
          <div class="search-row"><input class="search-input" id="libSearch" type="text" placeholder="Search bookmarks…" value="${esc(q)}" autocomplete="off" spellcheck="false" /></div>
          <div class="chip-row">${tags.map(t => `<button class="chip ${t === filter ? "active" : ""}" data-tag="${esc(t)}">${esc(t)}</button>`).join("")}</div>
          ${list.length ? `<div class="bookmark-grid">${list.map(b => `
            <a class="bookmark-card" href="${esc(b.url)}" data-url="${esc(b.url)}">
              <button class="bm-remove" data-remove="${esc(b.url)}" title="Remove bookmark" aria-label="Remove">${icon("x", 14)}</button>
              <span class="bm-tag">${esc(b.tag || "personal")}</span>
              <b>${esc(b.title)}</b>
              <span>${esc(b.url)}</span>
            </a>`).join("")}</div>`
          : `<div class="empty-state"><b>Nothing matches</b>Try a different search or tag filter.</div>`}
        </div>`;

      const input = el.querySelector("#libSearch");
      input.addEventListener("input", () => { q = input.value.trim().toLowerCase(); render(); input.focus(); input.setSelectionRange(q.length, q.length); });
      el.querySelectorAll(".chip").forEach(c => c.addEventListener("click", () => { filter = c.dataset.tag; render(); }));
      el.querySelectorAll(".bookmark-card").forEach(a => a.addEventListener("click", (e) => {
        if (e.target.closest(".bm-remove")) return;
        e.preventDefault(); api.navigate(a.dataset.url);
      }));
      el.querySelectorAll("[data-remove]").forEach(btn => btn.addEventListener("click", (e) => {
        e.preventDefault();
        const i = s.bookmarks.findIndex(b => b.url === btn.dataset.remove);
        if (i >= 0) { const [gone] = s.bookmarks.splice(i, 1); NB.store.save(); api.toast(`Removed “${gone.title.slice(0, 48)}”`); render(); }
      }));
    };
    render();
  }

  /* ───────────────────────── TIMELINE ───────────────────────── */
  function timeline(el, api) {
    const s = store();
    let q = "";
    const render = () => {
      const list = s.history.filter(h => !q || (h.title + " " + h.url).toLowerCase().includes(q));
      const groups = new Map();
      for (const h of list) {
        const day = fmtDay(h.time);
        if (!groups.has(day)) groups.set(day, []);
        groups.get(day).push(h);
      }
      el.innerHTML = `
        <div class="page">
          <div class="page-header" style="display:flex;justify-content:space-between;align-items:flex-end;gap:16px;flex-wrap:wrap">
            <div>
              <div class="page-kicker">Timeline · ${s.history.length} entries</div>
              <h1>Where you’ve been</h1>
              <p class="page-sub">Local-only history. Nothing leaves this device.</p>
            </div>
            <button class="danger-link" id="clearHistory">Clear timeline</button>
          </div>
          <div class="search-row timeline-search"><input class="search-input" id="histSearch" type="text" placeholder="Search history…" value="${esc(q)}" autocomplete="off" spellcheck="false" /></div>
          ${groups.size ? [...groups.entries()].map(([day, items]) => `
            <div class="history-day">
              <div class="history-day-head">${esc(day)} · ${items.length}</div>
              ${items.map(h => `
                <button class="history-entry" data-url="${esc(h.url)}">
                  ${favicon(h.url, h.title)}
                  <span><span class="history-entry-title">${esc(h.title)}</span><br><span class="history-entry-url">${esc(h.url)}</span></span>
                  <span class="history-time">${esc(fmtTime(h.time))}</span>
                </button>`).join("")}
            </div>`).join("")
          : `<div class="empty-state"><b>Timeline is quiet</b>Pages you visit will appear here.</div>`}
        </div>`;

      const input = el.querySelector("#histSearch");
      input.addEventListener("input", () => { q = input.value.trim().toLowerCase(); render(); input.focus(); input.setSelectionRange(q.length, q.length); });
      el.querySelector("#clearHistory").addEventListener("click", () => {
        if (confirm("Clear all timeline history on this device?")) { s.history = []; NB.store.save(); api.toast("Timeline cleared"); render(); }
      });
      el.querySelectorAll(".history-entry").forEach(b => b.addEventListener("click", () => api.navigate(b.dataset.url)));
    };
    render();
  }

  /* ───────────────────────── DOWNLOADS ───────────────────────── */
  function triggerBlobDownload(name, text, mime = "text/plain") {
    const blob = new Blob([text], { type: mime });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url; a.download = name; document.body.appendChild(a); a.click(); a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 4000);
  }

  const starterFiles = {
    "nikbrowse-welcome.txt": () => [
      "Welcome to NikBrowse!",
      "",
      "Browse Fast. Browse Smart.",
      "",
      "You are running the Deck preview frontend.",
      "The native build renders this same UI inside a borderless CEF window.",
      "",
      "First steps:",
      "  1. Press Ctrl+K and type '>' to see every command",
      "  2. Press g, then b to open The Board",
      "  3. Press Ctrl+/ for the full keyboard map",
    ].join("\n"),
    "nikbrowse-shortcuts.md": () => [
      "# NikBrowse — keyboard map",
      "",
      "| Keys | Action |",
      "|---|---|",
      "| Ctrl+K | Command palette |",
      "| Ctrl+L | Focus command bar |",
      "| Ctrl+T / Ctrl+W | New / close stream |",
      "| Ctrl+D | Bookmark this page |",
      "| Ctrl+F | Find in page |",
      "| Ctrl+/ | Shortcut sheet |",
      "| g then h/b/l/t/d/s | Home / Board / Library / Timeline / Downloads / Settings |",
      "| Alt+← / Alt+→ | Back / Forward |",
    ].join("\n"),
    "nikbrowse-session-notes.md": () => [
      "# NikBrowse session notes",
      "",
      `Exported ${new Date().toISOString()}`,
      "",
      "Orbits: personal · work · research · reading",
      "Streams live in localStorage (preview) or the profile dir (native).",
    ].join("\n"),
  };

  function downloads(el, api) {
    const s = store();
    const render = () => {
      el.innerHTML = `
        <div class="page">
          <div class="page-header">
            <div class="page-kicker">Downloads</div>
            <h1>Things that landed</h1>
            <p class="page-sub">Starter kit files are generated on-device — real files, no network round-trip.</p>
          </div>
          <div class="dl-actions">
            ${Object.keys(starterFiles).map(name => `<button class="ghost-btn" data-starter="${esc(name)}">${icon("file", 14)} ${esc(name)}</button>`).join("")}
            <button class="ghost-btn" id="simulateBig">${icon("download", 14)} Simulate large download</button>
          </div>
          <div id="dlList">
            ${s.downloads.map((d, i) => `
              <div class="dl-item" data-idx="${i}">
                <div class="dl-icon">${icon("file", 20)}</div>
                <div class="dl-meta">
                  <div class="dl-name">${esc(d.name)}</div>
                  <div class="dl-sub">${esc(d.size)} · ${esc(fmtDay(d.time))} ${esc(fmtTime(d.time))}</div>
                </div>
                <span class="dl-state done">Done</span>
              </div>`).join("")}
          </div>
        </div>`;

      el.querySelectorAll("[data-starter]").forEach(btn => btn.addEventListener("click", () => {
        const name = btn.dataset.starter;
        triggerBlobDownload(name, starterFiles[name](), name.endsWith(".md") ? "text/markdown" : "text/plain");
        recordDownload(name, `${(starterFiles[name]().length / 1024).toFixed(1)} KB`);
        api.toast(`Saved ${name}`);
      }));

      el.querySelector("#simulateBig").addEventListener("click", () => {
        const name = `nikbrowse-cef-symbols-${Date.now().toString(36)}.zip`;
        const item = document.createElement("div");
        item.className = "dl-item";
        item.innerHTML = `
          <div class="dl-icon">${icon("download", 20)}</div>
          <div class="dl-meta">
            <div class="dl-name">${esc(name)}</div>
            <div class="dl-sub">84.2 MB · just now</div>
            <div class="dl-progress"><div class="dl-fill"></div></div>
          </div>
          <span class="dl-state">0%</span>`;
        el.querySelector("#dlList").prepend(item);
        const fill = item.querySelector(".dl-fill");
        const stateChip = item.querySelector(".dl-state");
        let pct = 0;
        const tick = setInterval(() => {
          pct = Math.min(100, pct + 3 + Math.random() * 9);
          fill.style.width = pct + "%";
          stateChip.textContent = pct >= 100 ? "Done" : Math.floor(pct) + "%";
          if (pct >= 100) {
            clearInterval(tick);
            stateChip.classList.add("done");
            recordDownload(name, "84.2 MB");
            triggerBlobDownload(name.replace(/\.zip$/, ".txt"), "This stand-in file proves the download pipeline works end to end.\nGet the real CEF symbols from the CEF distribution.\n");
            api.toast("Download complete");
          }
        }, 90);
      });
    };

    const recordDownload = (name, size) => {
      s.downloads.unshift({ name, size, state: "done", time: new Date().toISOString() });
      NB.store.save();
    };

    render();
  }

  /* ───────────────────────── SETTINGS ───────────────────────── */
  function settings(el, api) {
    const s = store();
    const set = s.settings;
    const render = () => {
      el.innerHTML = `
        <div class="page">
          <div class="page-header">
            <div class="page-kicker">Settings · stored on this device</div>
            <h1>Make NikBrowse yours</h1>
            <p class="page-sub">Every control below is live — wired to the same store the native build will use.</p>
          </div>
          <div class="settings-grid">

            <div class="settings-card">
              <h3>Appearance</h3>
              <p>Theme and accent for the whole deck. Midnight is pure-black for OLED panels.</p>
              <div class="setting-row"><div><b>Theme</b></div>
                <div class="segmented" id="themeSeg">
                  ${["dark", "light", "midnight"].map(t => `<button data-theme-opt="${t}" class="${set.theme === t ? "active" : ""}">${t[0].toUpperCase() + t.slice(1)}</button>`).join("")}
                </div>
              </div>
              <div class="setting-row"><div><b>Accent</b><small>Aurora · Ember · Orchid · Mint</small></div>
                <div class="swatch-row" id="accentSwatches">
                  ${[["aurora","linear-gradient(135deg,#35e0c5,#8b5cf6)"],["ember","linear-gradient(135deg,#ffb020,#ff5470)"],["orchid","linear-gradient(135deg,#e879f9,#818cf8)"],["mint","linear-gradient(135deg,#34d399,#22d3ee)"]]
                    .map(([id, bg]) => `<button class="swatch ${set.accent === id ? "active" : ""}" data-accent-opt="${id}" style="background:${bg}" aria-label="${id}"></button>`).join("")}
                </div>
              </div>
            </div>

            <div class="settings-card">
              <h3>Startup</h3>
              <p>What a fresh window shows. Session restore reopens your streams.</p>
              <div class="setting-row"><div><b>Open on launch</b></div>
                <div class="segmented" id="startupSeg">
                  <button data-startup-opt="home" class="${set.startup === "home" ? "active" : ""}">Home Deck</button>
                  <button data-startup-opt="restore" class="${set.startup === "restore" ? "active" : ""}">Restore session</button>
                </div>
              </div>
            </div>

            <div class="settings-card">
              <h3>Shield <span class="card-tag" style="margin-left:6px">M2 · M4</span></h3>
              <p>Filtering simulated here; enforced by netfilter + listupdater in the native build.</p>
              ${[
                ["blockTrackers", "Block trackers & ads", "EasyList + EasyPrivacy via adblock-rust"],
                ["blockThirdPartyCookies", "Block third-party cookies", "Cookie isolation per site instance"],
                ["httpsOnly", "HTTPS-only mode", "Auto-upgrade, warn on plain HTTP"],
                ["clearOnExit", "Clear data on exit", "Cookies, cache and site data wiped on quit"],
              ].map(([key, label, desc]) => `
                <div class="setting-row"><div><b>${label}</b><small>${desc}</small></div>
                  <label class="switch"><input type="checkbox" data-setting="${key}" ${set[key] ? "checked" : ""} /><span class="switch-track"></span><span class="switch-thumb"></span></label>
                </div>`).join("")}
              <div class="settings-actions">
                <button class="ghost-btn" id="updateFilters">${icon("bolt", 14)} Update filter lists</button>
              </div>
            </div>

            <div class="settings-card">
              <h3>Data</h3>
              <p>Export everything as JSON, or return the deck to factory state.</p>
              <div class="settings-actions">
                <button class="ghost-btn" id="exportSession">${icon("download", 14)} Export session JSON</button>
                <button class="danger-link" id="resetDeck">Reset NikBrowse…</button>
              </div>
            </div>

            <div class="settings-card">
              <h3>About</h3>
              <div class="about-logo">
                <svg viewBox="0 0 64 64" width="46" height="46"><circle cx="32" cy="32" r="29" fill="none" stroke="var(--accent)" stroke-width="4"/><circle cx="32" cy="32" r="8.5" fill="var(--accent)"/><circle cx="32" cy="32" r="19" fill="none" stroke="var(--accent-2)" stroke-width="3" stroke-dasharray="5 9" stroke-linecap="round"/></svg>
                <div><b>NikBrowse</b><span>v0.1.7 · “the deck”</span></div>
              </div>
              <div class="about-facts">
                <div><span>Shell</span><span>Rust · CEF 156.6.0</span></div>
                <div><span>UI toolkit</span><span>CEF Views + this deck</span></div>
                <div><span>Filter engine</span><span>adblock-rust (M2)</span></div>
                <div><span>Profile</span><span>~/.config/nikbrowse (0700)</span></div>
              </div>
              <div class="settings-actions" style="margin-top:14px">
                <button class="ghost-btn" id="gotoAbout">Full about page ${icon("arrowRight", 13)}</button>
              </div>
            </div>

          </div>
        </div>`;

      el.querySelectorAll("[data-theme-opt]").forEach(b => b.addEventListener("click", () => api.setTheme(b.dataset.themeOpt)));
      el.querySelectorAll("[data-accent-opt]").forEach(b => b.addEventListener("click", () => api.setAccent(b.dataset.accentOpt)));
      el.querySelectorAll("[data-startup-opt]").forEach(b => b.addEventListener("click", () => { s.settings.startup = b.dataset.startupOpt; NB.store.save(); render(); }));
      el.querySelectorAll("[data-setting]").forEach(t => t.addEventListener("change", () => { s.settings[t.dataset.setting] = t.checked; NB.store.save(); api.toast(t.checked ? "Enabled" : "Disabled"); }));
      el.querySelector("#updateFilters").addEventListener("click", () => {
        api.toast("Refreshing EasyList + EasyPrivacy…");
        setTimeout(() => api.toast("Filter lists updated — 118,204 rules (simulated)"), 1100);
      });
      el.querySelector("#exportSession").addEventListener("click", () => {
        triggerBlobDownload("nikbrowse-session.json", JSON.stringify({ exportedAt: new Date().toISOString(), ...NB.store.state }, null, 2), "application/json");
        api.toast("Session exported as JSON");
      });
      el.querySelector("#resetDeck").addEventListener("click", () => {
        if (confirm("Reset NikBrowse to factory state? Tabs, bookmarks, notes and settings will be lost.")) {
          NB.store.resetAll(); api.toast("Deck reset — welcome back"); api.hardRefresh();
        }
      });
      el.querySelector("#gotoAbout").addEventListener("click", () => api.navigate("nimrod://about"));
    };
    render();
  }

  /* ───────────────────────── ABOUT ───────────────────────── */
  function about(el, api) {
    const milestones = [
      ["M1", "CEF window, sandbox ON", "in progress"],
      ["M2", "adblock request filtering — wired into the native shell", "wired"],
      ["M3", "TabManager drives native BrowserViews", "wired"],
      ["M4", "Daily filter-list refresh + cache", "wired"],
      ["M5", "Benchmark harness", "planned"],
      ["M6", "CEF updater binary", "planned"],
    ];
    el.innerHTML = `
      <div class="page" style="max-width:860px">
        <div class="page-kicker">About</div>
        <h1 style="font-size:44px">NikBrowse</h1>
        <p class="page-sub" style="font-size:13px;margin-top:8px">Browse Fast. Browse Smart. — a personal-use native browser for Ubuntu 24.04,<br>written in Rust on prebuilt CEF. No Chromium fork, no telemetry you didn’t ask for.</p>
        <div class="settings-card" style="margin-top:26px">
          <h3>Milestones</h3>
          <p>Where the native build stands. The deck you’re using previews all of it.</p>
          ${milestones.map(([m, desc, state]) => `
            <div class="setting-row"><div><b>${m} — ${desc}</b></div>
              <span class="status-chip" style="${state === "in progress" ? "color:var(--warn);border-color:var(--warn)" : ""}">${state}</span>
            </div>`).join("")}
        </div>
        <div class="settings-actions" style="margin-top:18px">
          <button class="ghost-btn" id="aboutBoard">Open The Board ${icon("arrowRight", 13)}</button>
          <button class="ghost-btn" id="aboutSettings">Settings ${icon("arrowRight", 13)}</button>
        </div>
      </div>`;
    el.querySelector("#aboutBoard").addEventListener("click", () => api.navigate("nimrod://board"));
    el.querySelector("#aboutSettings").addEventListener("click", () => api.navigate("nimrod://settings"));
  }

  return {
    home, board, library, timeline, downloads, settings, about,
    helpers: { esc, domainOf, favicon, icon, hashHue },
  };
})();
