/* ═══════════════════════════════════════════════════════════════
   NikBrowse · built-in pages — rendered into #pageHost.
   Each renderer gets (el, api) where api = { navigate, toast, ... }
   ═══════════════════════════════════════════════════════════════ */

window.NB = window.NB || {};

NB.pages = (() => {
  const seed = window.NB_SEED;
  const store = () => NB.store.state;

  const IC = {
    search: '<circle cx="11" cy="11" r="6.5"/><path d="M16 16l4 4"/>',
    map: '<path d="M3 6l6-2 6 2 6-2v14l-6 2-6-2-6 2zM9 4v14m6-12v14"/>',
    book: '<path d="M12 6c-3-2-6-2-9-1v14c3-1 6-1 9 1 3-2 6-2 9-1V5c-3-1-6-1-9 1v14"/>',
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
    `<svg viewBox="0 0 24 24" width="${size}" height="${size}" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${IC[name] || IC.globe}</svg>`;

  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const domainOf = (url) => {
    try {
      const parsed = new URL(url);
      if (parsed.protocol === "file:") return decodeURIComponent(parsed.pathname.split("/").pop()) || "Local file";
      return parsed.hostname.replace(/^www\./, "");
    } catch { return String(url); }
  };
  const favicon = (url, label) => {
    const letter = (label || domainOf(url) || "N").trim().charAt(0).toUpperCase();
    return `<span class="favicon" aria-hidden="true">${esc(letter)}</span>`;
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
    const isPrivate = !!NB.store.activeTab()?.private;
    const workspace = seed.orbits.find(item => item.id === s.orbit)?.label || "Personal";
    const shortcuts = [
      { title: "Wikipedia", url: "https://www.wikipedia.org/", icon: "book" },
      { title: "Internet Archive", url: "https://archive.org/", icon: "history" },
      { title: "OpenStreetMap", url: "https://www.openstreetmap.org/", icon: "map" },
    ];
    el.innerHTML = `<div class="page home-page" data-record-view="home">
      <section class="home-intro" aria-labelledby="homeTitle">
        <div class="workspace-label"><span aria-hidden="true"></span>${esc(isPrivate ? "Private browsing" : workspace)}</div>
        <h1 id="homeTitle">${isPrivate ? "Private tab" : "New tab"}</h1>
        ${isPrivate ? '<p class="page-sub">Visits from this tab are excluded from browsing history.</p>' : ""}
        <form id="homeForm" class="home-search" role="search">
          ${icon("search", 21)}
          <input id="homeSearch" type="text" placeholder="Search or enter an address" aria-label="Search or enter an address" enterkeyhint="go" spellcheck="false" autocomplete="off" />
          <button type="submit" class="home-go" aria-label="Go">${icon("arrowRight", 20)}</button>
        </form>
        ${isPrivate && api.native ? `<div class="private-route-row">
          <span id="privateRouteText"></span><button type="button" class="ghost-btn" id="privateProxySettings">Proxy settings</button>
        </div>` : ""}
      </section>
      ${isPrivate ? "" : '<div id="homeRecords" class="home-grid"></div>'}
    </div>`;
    el.querySelector("#homeForm").addEventListener("submit", event => {
      event.preventDefault();
      api.submitCommand(el.querySelector("#homeSearch").value);
    });
    el.querySelector("#privateProxySettings")?.addEventListener("click", () => api.navigate("nimrod://settings"));
    const records = el.querySelector("#homeRecords");
    if (!records) return;
    const route = (title, url, meta, glyph) => `<button type="button" class="home-link" data-url="${esc(url)}">
      ${glyph ? `<span class="favicon">${icon(glyph)}</span>` : favicon(url, title)}
      <span class="record-label"><b>${esc(title)}</b>${meta ? `<small>${esc(meta)}</small>` : ""}</span>
      <span class="link-arrow">${icon("arrowRight", 15)}</span>
    </button>`;
    const section = (title, glyph, destination, rows) => `<section class="home-section">
      <div class="home-section-head"><h2>${icon(glyph, 17)}${title}</h2>
        ${destination ? `<button type="button" class="text-btn" data-url="nimrod://${destination}" aria-label="View ${title.toLowerCase()}">View all ${icon("arrowRight", 14)}</button>` : ""}
      </div>${rows}</section>`;
    const render = () => {
      const bookmarked = s.bookmarks.slice(0, 4);
      const seen = new Set();
      const recent = s.history.filter(item => {
        if (!/^https?:/i.test(item.url) || seen.has(item.url)) return false;
        seen.add(item.url);
        return true;
      }).slice(0, 4);
      const focus = document.activeElement;
      const restore = records.contains(focus) ? [focus.dataset.url, focus.dataset.queueId, focus.dataset.queueAction] : null;
      const quickLinks = !bookmarked.length || !recent.length ? `<section class="home-section quick-links">
        <div class="home-section-head"><h2>${icon("globe", 17)}Quick links</h2></div>
        <div class="quick-items">${shortcuts.map(item => route(item.title, item.url, "", item.icon)).join("")}</div>
      </section>` : "";
      records.innerHTML = quickLinks +
        section("Bookmarks", "library", "library", bookmarked.length
          ? bookmarked.map(item => route(item.title, item.url, domainOf(item.url))).join("")
          : '<p class="home-empty">Bookmark a page with <kbd>Ctrl D</kbd> and it will appear here.</p>') +
        section("Recent sites", "history", "timeline", recent.length
          ? recent.map(item => route(item.title, item.url, domainOf(item.url))).join("")
          : '<p class="home-empty">Pages you visit will appear here.</p>') +
        (s.queue.length ? section("Reading list", "book", "", s.queue.map(item => `<div class="reading-row" data-done="${item.done}">
          ${item.url ? route(item.title, item.url, item.source) : `<span class="record-label"><b>${esc(item.title)}</b><small>${esc(item.source)}</small></span>`}
          <button type="button" class="icon-btn" data-queue-id="${esc(item.id)}" data-queue-action="mark" aria-label="Mark ${esc(item.title)} as read" aria-pressed="${item.done}" title="${item.done ? "Mark unread" : "Mark read"}">${icon("check")}</button>
          <button type="button" class="icon-btn" data-queue-id="${esc(item.id)}" data-queue-action="remove" aria-label="Remove ${esc(item.title)} from reading list" title="Remove from reading list">${icon("x")}</button>
        </div>`).join("")) : "");
      if (restore) {
        const buttons = [...records.querySelectorAll("button")];
        (buttons.find(button => button.dataset.url === restore[0] && button.dataset.queueId === restore[1] && button.dataset.queueAction === restore[2])
          || buttons.find(button => button.dataset.queueAction === "remove")
          || el.querySelector("#homeSearch")).focus();
      }
    };
    records.addEventListener("click", event => {
      const button = event.target.closest("button");
      if (!button) return;
      if (button.dataset.url) { api.navigate(button.dataset.url); return; }
      const item = s.queue.find(entry => entry.id === button.dataset.queueId);
      if (!item) return;
      if (button.dataset.queueAction === "mark") item.done = !item.done;
      else s.queue = s.queue.filter(entry => entry !== item);
      NB.store.save();
      render();
    });
    watchRecords(el, "home", render, ["bookmarks", "history", "queue"]);
    render();
  }

  function board(el, api) {
    const lanes = [
      { id: "now", label: "Now", hint: "Active focus" },
      { id: "next", label: "Next", hint: "Up after this" },
      { id: "parked", label: "Parked", hint: "Not now" },
    ];

    const render = () => {
      const tabs = NB.store.orbitTabs();
      const focusedCard = document.activeElement.closest(".board-card");
      const focusAction = document.activeElement.className;
      el.innerHTML = `
        <div class="page" data-record-view="tabs">
          <div class="page-header">
            <h1>Tab board</h1>
            <p class="page-sub">Move tabs by dragging them or choosing a lane.</p>
          </div>
          <div class="board-wrap">
            ${lanes.map(lane => {
              const laneTabs = tabs.filter(t => t.lane === lane.id);
              return `
                <div class="board-col" data-lane="${lane.id}">
                  <div class="board-col-head"><span>${lane.label}</span><span class="col-count">${laneTabs.length}</span></div>
                  <div class="board-list">
                    ${laneTabs.map(t => `
                      <div class="board-card" draggable="true" data-id="${esc(t.id)}">
                        <button type="button" class="board-card-top">
                          ${favicon(t.url, t.title)}
                          <span class="board-card-title">${esc(seed.builtins[t.url]?.title || t.title)}</span>
                        </button>
                        <div class="board-card-foot">
                          <select class="lane-select" aria-label="Move ${esc(t.title)} to lane">
                            ${lanes.map(l => `<option value="${l.id}" ${l.id === t.lane ? "selected" : ""}>${l.label}</option>`).join("")}
                          </select>
                        </div>
                      </div>`).join("")}
                  </div>
                </div>`;
            }).join("")}
          </div>
        </div>`;

      el.querySelectorAll(".board-card").forEach(card => {
        card.querySelector(".board-card-top").addEventListener("click", () => api.activateTab(card.dataset.id));
        card.addEventListener("dragstart", (e) => {
          card.classList.add("dragging");
          e.dataTransfer.setData("text/plain", card.dataset.id);
          e.dataTransfer.effectAllowed = "move";
        });
        card.addEventListener("dragend", () => card.classList.remove("dragging"));
        card.querySelector(".lane-select").addEventListener("change", (e) => {
          api.updateTab(card.dataset.id, { lane: e.target.value });
          if (!api.native) render();
        });
      });
      el.querySelectorAll(".board-col").forEach(col => {
        col.addEventListener("dragover", (e) => { e.preventDefault(); e.dataTransfer.dropEffect = "move"; col.classList.add("drag-over"); });
        col.addEventListener("dragleave", () => col.classList.remove("drag-over"));
        col.addEventListener("drop", (e) => {
          e.preventDefault(); col.classList.remove("drag-over");
          const id = e.dataTransfer.getData("text/plain");
          if (tabs.some(tab => tab.id === id)) { api.updateTab(id, { lane: col.dataset.lane }); if (!api.native) render(); }
        });
      });
      if (focusedCard) [...el.querySelectorAll(".board-card")].find(card => card.dataset.id === focusedCard.dataset.id)
        ?.querySelector(focusAction === "lane-select" ? ".lane-select" : ".board-card-top")?.focus();
    };
    watchRecords(el, "tabs", render);
    render();
  }

  /* ───────────────────────── LIBRARY ───────────────────────── */
  function library(el, api) {
    const s = store();
    let filter = "all", q = "";
    const matches = item => !q || (item.title + " " + item.url).toLowerCase().includes(q.trim().toLowerCase());

    const render = () => {
      const tags = ["all", ...new Set(s.bookmarks.map(bookmark => bookmark.tag).filter(Boolean))];
      if (!tags.includes(filter)) filter = "all";
      const list = s.bookmarks.filter(b => (filter === "all" || b.tag === filter) && matches(b));
      el.innerHTML = `
        <div class="page" data-record-view="bookmarks">
          <div class="page-header page-header-row">
            <div><h1>Bookmarks</h1><p class="page-sub">Press Ctrl+D while browsing to save a page.</p></div>
            ${api.native ? `<div class="settings-actions">
              <label class="ghost-btn bookmark-import">Import HTML <input id="bookmarkImport" type="file" accept=".html,.htm,text/html" /></label>
              <button type="button" class="ghost-btn" id="bookmarkExport">Export HTML</button>
            </div>` : ""}
          </div>
          <div class="search-row"><input class="search-input" id="libSearch" type="search" aria-label="Search bookmarks" placeholder="Search bookmarks…" value="${esc(q)}" autocomplete="off" spellcheck="false" /></div>
          ${tags.length > 1 ? `<div class="chip-row" role="group" aria-label="Bookmark tags">${tags.map(t => `<button class="chip" aria-pressed="${t === filter}" data-tag="${esc(t)}">${esc(t)}</button>`).join("")}</div>` : ""}
          ${list.length ? `<div class="bookmark-grid">${list.map(b => `
            <div class="bookmark-card">
              <button type="button" class="bookmark-link" data-url="${esc(b.url)}">${favicon(b.url, b.title)}
                <span class="record-label"><b>${esc(b.title)}</b><small>${esc(b.url)}</small></span>
              </button>
              <button type="button" class="icon-btn" data-remove="${esc(b.url)}" title="Remove bookmark" aria-label="Remove bookmark for ${esc(b.title)}">${icon("x", 14)}</button>
            </div>`).join("")}</div>`
          : `<div class="empty-state">${q || filter !== "all" ? "No matching bookmarks." : "Your bookmarks will appear here."}</div>`}
        </div>`;

      el.querySelector("#bookmarkImport")?.addEventListener("change", async event => {
        const file = event.currentTarget.files[0];
        if (!file) return;
        if (file.size > 4 * 1024 * 1024) {
          api.toast("Choose a bookmark file smaller than 4 MB.");
          return;
        }
        try {
          const document = new DOMParser().parseFromString(await file.text(), "text/html");
          const items = [...document.querySelectorAll("a[href]")].map(link => ({
            title: link.textContent.trim(), url: link.getAttribute("href"),
          }));
          const result = await api.invoke("bookmarks.import", { items });
          api.toast(`Imported ${result.count} bookmarks`);
        } catch (error) {
          api.toast(error.message);
        }
      });
      el.querySelector("#bookmarkExport")?.addEventListener("click", () => {
        const links = s.bookmarks.map(item => `<DT><A HREF="${esc(item.url)}">${esc(item.title)}</A>`).join("\n");
        const html = `<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<meta charset="utf-8">\n<title>Bookmarks</title>\n<DL><p>\n${links}\n</DL><p>`;
        triggerBlobDownload("nikbrowse-bookmarks.html", html, "text/html");
      });

      const input = el.querySelector("#libSearch");
      input.addEventListener("input", event => {
        if (event.isComposing) return;
        q = input.value;
        renderWithFocus(el, render);
      });
      el.querySelectorAll(".chip").forEach(c => c.addEventListener("click", () => { filter = c.dataset.tag; renderWithFocus(el, render); }));
      el.querySelectorAll(".bookmark-link").forEach(button => button.addEventListener("click", () => api.navigate(button.dataset.url)));
      el.querySelectorAll("[data-remove]").forEach(btn => btn.addEventListener("click", (e) => {
        e.preventDefault();
        if (api.native) {
          api.invoke("records.remove", { kind: "bookmarks", url: btn.dataset.remove })
            .then(() => api.refreshRecords("bookmarks")).catch(error => api.toast(error.message));
          return;
        }
        const i = s.bookmarks.findIndex(b => b.url === btn.dataset.remove);
        if (i >= 0) { const [gone] = s.bookmarks.splice(i, 1); NB.store.save(); api.toast(`Removed “${gone.title.slice(0, 48)}”`); renderWithFocus(el, render); }
      }));
    };
    watchRecords(el, "bookmarks", render);
    render();
  }

  /* ───────────────────────── TIMELINE ───────────────────────── */
  function timeline(el, api) {
    const s = store();
    let q = "";
    const render = () => {
      const list = s.history.filter(h => !q || (h.title + " " + h.url).toLowerCase().includes(q.trim().toLowerCase()));
      const groups = new Map();
      for (const h of list) {
        const day = fmtDay(h.time);
        if (!groups.has(day)) groups.set(day, []);
        groups.get(day).push(h);
      }
      el.innerHTML = `
        <div class="page" data-record-view="history">
          <div class="page-header page-header-row">
            <div>
              <h1>History</h1>
            </div>
            <button class="danger-link" id="clearHistory" ${s.history.length ? "" : "disabled"}>Clear history</button>
          </div>
          <div class="search-row timeline-search"><input class="search-input" id="histSearch" type="search" aria-label="Search history" placeholder="Search history…" value="${esc(q)}" autocomplete="off" spellcheck="false" /></div>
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
          : `<div class="empty-state">${q ? "No matching pages." : "Pages you visit will appear here."}</div>`}
        </div>`;

      const input = el.querySelector("#histSearch");
      input.addEventListener("input", event => {
        if (event.isComposing) return;
        q = input.value;
        renderWithFocus(el, render);
      });
      el.querySelector("#clearHistory").addEventListener("click", () => {
        if (!confirm("Clear browsing history on this device?")) return;
        if (api.native) {
          api.invoke("records.clear", { kind: "history" })
            .then(() => api.refreshRecords("history")).catch(error => api.toast(error.message));
        } else {
          s.history = []; NB.store.save(); renderWithFocus(el, render);
        }
      });
      el.querySelectorAll(".history-entry").forEach(b => b.addEventListener("click", () => api.navigate(b.dataset.url)));
    };
    watchRecords(el, "history", render);
    render();
  }

  function renderWithFocus(el, render) {
    const focus = document.activeElement;
    const inside = el.contains(focus);
    const dataset = Object.entries(focus.dataset);
    const selection = inside && focus.matches('input[type="search"]') ? [focus.selectionStart, focus.selectionEnd] : null;
    render();
    if (!inside) return;
    const target = focus.id ? document.getElementById(focus.id) : dataset.length
      ? [...el.querySelectorAll("button, select")].find(node => dataset.every(([key, value]) => node.dataset[key] === value))
      : null;
    const fallback = el.querySelector(".search-input, button:not(:disabled)") || el;
    const next = target && !target.disabled ? target : fallback;
    next.focus();
    if (selection && next === target) next.setSelectionRange(...selection);
  }

  let recordListener;
  function watchRecords(el, view, render, kinds = [view]) {
    if (recordListener) window.removeEventListener("deck:records", recordListener);
    recordListener = event => {
      if (!el.querySelector(`[data-record-view="${view}"]`)) {
        window.removeEventListener("deck:records", recordListener);
        recordListener = undefined;
        return;
      }
      if (!kinds.includes(event.detail)) return;
      if (view === "home" || view === "tabs") render();
      else renderWithFocus(el, render);
    };
    window.addEventListener("deck:records", recordListener);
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

  const bytes = (size) => {
    if (!Number.isFinite(size) || size < 0) return "Unknown size";
    const unit = Math.min(3, Math.floor(Math.log(Math.max(1, size)) / Math.log(1024)));
    return `${(size / 1024 ** unit).toLocaleString(undefined, { maximumFractionDigits: 1 })} ${["B", "KB", "MB", "GB"][unit]}`;
  };

  function downloads(el, api) {
    const s = store();
    const render = () => {
      el.innerHTML = `
        <div class="page" data-record-view="downloads">
          <div class="page-header page-header-row">
            <div><h1>Downloads</h1><p class="page-sub">Completed files are saved to your Downloads folder.</p></div>
            ${api.native && s.downloads.length ? '<button type="button" class="ghost-btn" id="clearDownloads">Clear list</button>' : ""}
          </div>
          ${!api.native ? `<div class="dl-actions">
            ${Object.keys(starterFiles).map(name => `<button class="ghost-btn" data-starter="${esc(name)}">${icon("file", 14)} ${esc(name)}</button>`).join("")}
          </div>` : ""}
          <div id="dlList">
            ${s.downloads.length ? s.downloads.map(d => {
              const active = d.state === "active" || d.state === "paused";
              const name = d.name || (d.file || "").split("/").pop() || "Download";
              const progress = d.total_bytes > 0 ? Math.min(100, Math.round((d.received_bytes || 0) / d.total_bytes * 100)) : null;
              const status = { active: "Downloading", paused: "Paused", complete: "Completed",
                done: "Completed", cancelled: "Cancelled", interrupted: "Interrupted" }[d.state] || "Pending";
              return `<article class="dl-item">
                <div class="dl-icon">${icon("file", 20)}</div>
                <div class="dl-meta">
                  <div class="dl-name" title="${esc(d.file || name)}">${esc(name)}</div>
                  <div class="dl-sub">${esc(active ? bytes(d.received_bytes) + " of " + bytes(d.total_bytes) : d.size || bytes(d.total_bytes))}</div>
                  ${active ? (progress === null ? '<progress aria-label="Download progress"></progress>' :
                    `<progress aria-label="Download progress" max="100" value="${progress}"></progress>`) : ""}
                </div>
                <span class="dl-state ${status === "Completed" ? "done" : ""}">${status}</span>
                ${d.controllable ? `<button type="button" class="ghost-btn small" data-download="${d.id}" data-control="${d.state === "paused" ? "resume" : "pause"}">${d.state === "paused" ? "Resume" : "Pause"}</button>
                <button type="button" class="ghost-btn small" data-download="${d.id}" data-control="cancel">Cancel</button>` : ""}
                ${d.state === "complete" && d.file ? `<button type="button" class="ghost-btn small" data-reveal="${esc(d.file)}">Show in folder</button>` : ""}
              </article>`;
            }).join("") : '<p class="empty-state">Your downloads will appear here.</p>'}
          </div>
        </div>`;
      el.querySelectorAll("[data-starter]").forEach(button => button.addEventListener("click", () => {
        const name = button.dataset.starter;
        const text = starterFiles[name]();
        triggerBlobDownload(name, text, name.endsWith(".md") ? "text/markdown" : "text/plain");
        s.downloads.unshift({ name, size: bytes(text.length), time: new Date().toISOString(), state: "done" });
        NB.store.save();
        render();
      }));
      el.querySelectorAll("[data-control]").forEach(button => button.addEventListener("click", () => {
        api.invoke("download.control", { id: Number(button.dataset.download), action: button.dataset.control })
          .catch(error => api.toast(error.message));
      }));
      el.querySelectorAll("[data-reveal]").forEach(button => button.addEventListener("click", () => {
        api.invoke("download.reveal", { file: button.dataset.reveal }).catch(error => api.toast(error.message));
      }));
      el.querySelector("#clearDownloads")?.addEventListener("click", () => {
        api.invoke("records.clear", { kind: "downloads" }).then(() => api.refreshRecords("downloads"))
          .catch(error => api.toast(error.message));
      });
    };
    watchRecords(el, "downloads", render);
    render();
    if (api.native) api.refreshRecords("downloads").catch(error => api.toast(error.message));
  }

  /* ───────────────────────── SETTINGS ───────────────────────── */
  function settings(el, api) {
    const set = store().settings;
    const accents = [["aurora", "Copper"], ["ember", "Ochre"], ["orchid", "Plum"], ["mint", "Teal"]];
    const stamp = {};
    const render = () => {
      el.innerHTML = `
        <div class="page" data-settings-page>
          <div class="page-header"><h1>Settings</h1></div>
          <div class="settings-grid">
            <section class="settings-card">
              <h2>Appearance</h2>
              <label class="setting-row" for="themeSelect"><b>Theme</b>
                <select id="themeSelect">${[["system", "System"], ["light", "Light"], ["dark", "Dark"], ["midnight", "Midnight"]].map(([value, name]) =>
                  `<option value="${value}" ${set.theme === value ? "selected" : ""}>${name}</option>`).join("")}</select>
              </label>
              <label class="setting-row" for="surfaceSelect"><span><b>Window surfaces</b><small>Glass follows your system’s reduced transparency setting.</small></span>
                <select id="surfaceSelect"><option value="glass" ${set.surface === "glass" ? "selected" : ""}>Glass</option><option value="solid" ${set.surface === "solid" ? "selected" : ""}>Solid</option></select>
              </label>
              <label class="setting-row" for="accentSelect"><b>Accent color</b>
                <select id="accentSelect">${accents.map(([value, name]) =>
                  `<option value="${value}" ${set.accent === value ? "selected" : ""}>${name}</option>`).join("")}</select>
              </label>
            </section>
            <section class="settings-card">
              <h2>Search</h2>
              <label class="setting-row"><div><b>Default search engine</b></div>
                <select id="searchProvider" aria-label="Default search engine">
                  ${[["duckduckgo", "DuckDuckGo"], ["google", "Google"], ["brave", "Brave Search"]].map(([key, name]) =>
                    `<option value="${key}" ${(set.searchProvider || "duckduckgo") === key ? "selected" : ""}>${name}</option>`).join("")}
                </select>
              </label>
            </section>
            <section class="settings-card">
              <h2>On startup</h2>
              <div class="setting-row">
                <div><b>Open on launch</b></div>
                <div class="segmented">
                  <button data-startup-opt="home" class="${set.startup === "home" ? "active" : ""}">Home</button>
                  <button data-startup-opt="restore" class="${set.startup === "restore" ? "active" : ""}">Previous tabs</button>
                </div>
              </div>
              ${api.native ? `<label class="setting-row">
                <div><b>Memory saver</b><small>Inactive tabs may reload when you switch back.</small></div>
                <span class="switch"><input id="memorySaver" type="checkbox" ${set.memorySaver ? "checked" : ""} />
                  <span class="switch-track"></span><span class="switch-thumb"></span></span>
              </label>` : ""}
            </section>
            ${api.native ? `
              <section class="settings-card">
                <h2>Privacy</h2>
                <label class="setting-row"><div><b>Block ads and trackers</b><small>Uses EasyList, refreshed daily.</small></div>
                  <span class="switch"><input id="blockingSetting" type="checkbox" ${set.blockTrackers ? "checked" : ""} />
                    <span class="switch-track"></span><span class="switch-thumb"></span></span>
                </label>
                <div class="settings-actions">
                  <button class="ghost-btn" id="updateFilters">Refresh EasyList</button>
                  <button class="ghost-btn" id="clearCookies">Clear cookies and cache…</button>
                </div>
              </section>
              <section class="settings-card" aria-labelledby="proxyHeading">
                <h2 id="proxyHeading">Private proxy</h2>
                <p id="privateProxyHelp">Use a trusted HTTPS proxy or a local SOCKS5 service. Close all private tabs before changing the route.</p>
                <form id="privateProxyForm" aria-describedby="privateProxyHelp">
                  <fieldset disabled>
                    <label class="setting-row" for="privateProxyEnabled"><b>Use a proxy in private tabs</b>
                      <span class="switch"><input type="checkbox" id="privateProxyEnabled" /></span>
                    </label>
                    <label class="proxy-address" for="privateProxyEndpoint">Proxy address
                      <input type="url" id="privateProxyEndpoint" class="search-input" placeholder="socks5://127.0.0.1:9050" spellcheck="false" autocomplete="off" />
                    </label>
                    <button type="submit" class="ghost-btn">Apply proxy settings</button>
                  </fieldset>
                  <p class="page-sub" id="privateProxyStatus" role="status"></p>
                </form>
              </section>` : ""}
            <section class="settings-card">
              <h2>Browser data</h2>
              <div class="settings-actions">
                <button class="ghost-btn" id="exportSession">${icon("download", 14)} Export session</button>
                ${api.native ? '<button class="ghost-btn" id="gotoAbout">About NikBrowse</button>' :
                  '<button class="danger-link" id="resetDeck">Reset preview</button>'}
              </div>
            </section>
          </div>
        </div>`;
      const refresh = async (operation, button) => {
        const buttonText = button?.textContent;
        if (button) button.disabled = true;
        try { await operation(); } catch (error) { api.toast(error.message); }
        finally { if (button?.isConnected) { button.disabled = false; button.textContent = buttonText; } }
      };
      el.querySelector("#themeSelect").addEventListener("change", event => api.setTheme(event.target.value));
      el.querySelector("#surfaceSelect").addEventListener("change", event => api.setWindowSurface(event.target.value));
      el.querySelector("#accentSelect").addEventListener("change", event => api.setAccent(event.target.value));
      el.querySelector("#searchProvider").addEventListener("change", event => {
        set.searchProvider = event.currentTarget.value;
        NB.store.save();
      });
      el.querySelectorAll("[data-startup-opt]").forEach(button => button.addEventListener("click", () => refresh(async () => {
        const choice = button.dataset.startupOpt;
        if (api.native) await api.invoke("preferences.update", { restore_session: choice === "restore" });
        set.startup = choice;
        NB.store.save(); renderWithFocus(el, render);
      }, button)));
      el.querySelector("#memorySaver")?.addEventListener("change", event => {
        const input = event.currentTarget;
        api.invoke("preferences.update", { memory_saver: input.checked }).then(() => { set.memorySaver = input.checked; })
          .catch(error => { input.checked = !!set.memorySaver; api.toast(error.message); });
      });
      el.querySelector("#blockingSetting")?.addEventListener("change", event => {
        const input = event.currentTarget;
        api.invoke("preferences.update", { blocking: input.checked }).then(() => { set.blockTrackers = input.checked; })
          .catch(error => { input.checked = set.blockTrackers; api.toast(error.message); });
      });
      el.querySelector("#updateFilters")?.addEventListener("click", event => refresh(async () => {
        await api.invoke("blocking.refresh");
        api.toast("EasyList refresh started");
      }, event.currentTarget));
      el.querySelector("#clearCookies")?.addEventListener("click", event => {
        if (confirm("Clear cookies and cached files? This may sign you out of websites.")) {
          refresh(async () => {
            await api.invoke("privacy.clear");
            api.toast("Clearing cookies and cache");
          }, event.currentTarget);
        }
      });
      const proxyForm = el.querySelector("#privateProxyForm");
      if (proxyForm) bindPrivateProxy(proxyForm, api);
      el.querySelector("#exportSession").addEventListener("click", event => refresh(async () => {
        const session = api.native ? await api.invoke("session.export") : NB.store.state;
        triggerBlobDownload("nikbrowse-session.json", JSON.stringify(session, null, 2), "application/json");
        api.toast("Session exported");
      }, event.currentTarget));
      el.querySelector("#resetDeck")?.addEventListener("click", () => {
        if (confirm("Reset the preview preferences and data?")) { NB.store.resetAll(); api.hardRefresh(); }
      });
      el.querySelector("#gotoAbout")?.addEventListener("click", () => api.navigate("nimrod://about"));
      el.querySelector("[data-settings-page]").settingsStamp = stamp;
    };
    render();
    if (api.native) api.invoke("preferences.get").then(prefs => {
      const choice = prefs.restore_session ? "restore" : "home";
      if (set.startup === choice && set.blockTrackers === prefs.blocking && !!set.memorySaver === !!prefs.memory_saver) return;
      set.startup = choice;
      set.blockTrackers = prefs.blocking;
      set.memorySaver = !!prefs.memory_saver;
      if (el.querySelector("[data-settings-page]")?.settingsStamp === stamp) renderWithFocus(el, render);
    }).catch(error => api.toast(error.message));
  }

  function bindPrivateProxy(form, api) {
    const controls = form.querySelector("fieldset");
    const enabled = form.querySelector("#privateProxyEnabled");
    const endpoint = form.querySelector("#privateProxyEndpoint");
    const status = form.querySelector("#privateProxyStatus");
    const showSettings = settings => {
      enabled.checked = settings.enabled;
      endpoint.value = settings.endpoint;
      status.textContent = settings.error || (settings.enabled ? "Proxy on for private tabs." : "Proxy off for private tabs.");
    };
    api.invoke("private_proxy.get").then(settings => {
      showSettings(settings);
      controls.disabled = false;
    }).catch(error => { status.textContent = error.message; });
    form.addEventListener("submit", async event => {
      event.preventDefault();
      controls.disabled = true;
      try {
        showSettings(await api.invoke("private_proxy.set", { enabled: enabled.checked, endpoint: endpoint.value }));
      } catch (error) {
        status.textContent = error.message;
      } finally {
        controls.disabled = false;
        if (form.isConnected && document.activeElement === document.body) form.querySelector("button").focus();
      }
    });
  }

  function about(el, api) {
    el.innerHTML = `
      <div class="page">
        <div class="page-header"><h1>About NikBrowse</h1></div>
        <section class="settings-card">
          <h2>NikBrowse <span id="browserVersion"></span></h2>
          <p>A desktop browser for Ubuntu powered by Chromium Embedded Framework and Rust.</p>
          <div class="settings-actions">
            <button class="ghost-btn" data-about-url="https://github.com/NKS01X/rustbrowser/releases">Release notes</button>
            <button class="ghost-btn" data-about-url="https://github.com/NKS01X/rustbrowser/issues">Report an issue</button>
          </div>
        </section>
      </div>`;
    el.querySelectorAll("[data-about-url]").forEach(button =>
      button.addEventListener("click", () => api.navigate(button.dataset.aboutUrl)));
    if (api.native) api.invoke("ping").then(({ version }) => {
      const label = el.querySelector("#browserVersion");
      if (label) label.textContent = version;
    }).catch(() => {});
  }

  return {
    home, board, library, timeline, downloads, settings, about,
    helpers: { esc, domainOf },
  };
})();
