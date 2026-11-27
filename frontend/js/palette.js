/* ═══════════════════════════════════════════════════════════════
   NikBrowse · command palette — Ctrl+K
   Scopes: (none)=all  > commands  # tabs  * bookmarks  @ history
   ═══════════════════════════════════════════════════════════════ */

window.NB = window.NB || {};

NB.palette = (() => {
  let items = [];        // all registered entries {group, label, hint, keys, icon, run, keywords}
  let results = [];
  let selected = 0;
  let activeScope = "";

  const el = () => ({
    root: document.getElementById("palette"),
    input: document.getElementById("paletteInput"),
    list: document.getElementById("paletteResults"),
    scopes: document.getElementById("paletteScopes"),
  });

  function register(list) { items = list; }

  /* subsequence fuzzy match with score; returns -1 on no match */
  function fuzzy(needle, hay) {
    needle = needle.toLowerCase(); hay = hay.toLowerCase();
    let hi = 0, score = 0, streak = 0, first = -1;
    for (let i = 0; i < needle.length; i++) {
      const ch = needle[i];
      let found = -1;
      for (let j = hi; j < hay.length; j++) { if (hay[j] === ch) { found = j; break; } }
      if (found === -1) return -1;
      const gap = found - hi;
      streak = gap === 0 ? streak + 1 : 0;
      score += 8 + streak * 4 - Math.min(gap, 6) * 1.5;
      if (first === -1) first = found;
      hi = found + 1;
    }
    score += (hay.length - needle.length) * 0.05;
    if (first === 0) score += 6;
    return score;
  }

  const scopeOf = (q) => ([">", "#", "*", "@"].includes(q[0]) ? q[0] : "");

  function compute(query) {
    const scoped = scopeOf(query);
    const bare = scoped ? query.slice(1).trim() : query.trim();
    const wanted = scoped || activeScope;
    const pool = items.filter(it => {
      if (wanted === ">") return it.group === "Commands";
      if (wanted === "#") return it.group === "Tabs";
      if (wanted === "*") return it.group === "Bookmarks";
      if (wanted === "@") return it.group === "History";
      return true;
    });
    if (!bare) {
      /* default: commands first, then most recent tabs */
      return pool.slice().sort((a, b) => (a.group === b.group ? 0 : a.group === "Commands" ? -1 : b.group === "Commands" ? 1 : 0)).slice(0, 14)
        .map(it => ({ it, score: 0 }));
    }
    const scored = [];
    for (const it of pool) {
      const hay = it.label + " " + (it.keywords || "") + " " + (it.hint || "");
      const s = fuzzy(bare, hay);
      if (s >= 0) scored.push({ it, score: s });
    }
    return scored.sort((a, b) => b.score - a.score).slice(0, 14);
  }

  const groupIcon = (g) => ({ Commands: '<path d="M13 2L4.5 13.5H11L9.5 22 18 10.5h-6.5L13 2z"/>', Tabs: '<path d="M4 7h16M4 12h16M4 17h10"/>', Bookmarks: '<path d="M7 4h10a1 1 0 0 1 1 1v15l-6-4.2L6 20V5a1 1 0 0 1 1-1z"/>', History: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>' }[g] || '<circle cx="12" cy="12" r="8"/>');

  function render() {
    const { list } = el();
    if (!results.length) {
      list.innerHTML = `<div class="palette-empty">No matches. Try <b>&gt;</b> for commands or <b>@</b> for history.</div>`;
      return;
    }
    let html = "", lastGroup = null;
    results.forEach(({ it }, i) => {
      if (it.group !== lastGroup) { html += `<div class="palette-group-label">${it.group}</div>`; lastGroup = it.group; }
      html += `
        <button class="palette-item" role="option" data-i="${i}" aria-selected="${i === selected}">
          <span class="pi-icon"><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${it.icon || groupIcon(it.group)}</svg></span>
          <span><b>${escapeHtml(it.label)}</b>${it.hint ? `<small>${escapeHtml(it.hint)}</small>` : ""}</span>
          ${it.keys ? `<kbd>${escapeHtml(it.keys)}</kbd>` : ""}
        </button>`;
    });
    list.innerHTML = html;
    list.querySelectorAll(".palette-item").forEach(node => {
      node.addEventListener("click", () => { selected = Number(node.dataset.i); runSelected(); });
      node.addEventListener("mousemove", () => { if (selected !== Number(node.dataset.i)) { selected = Number(node.dataset.i); markSelected(); } });
    });
  }

  const escapeHtml = s => String(s ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

  function markSelected() {
    const { list } = el();
    list.querySelectorAll(".palette-item").forEach(n => n.setAttribute("aria-selected", String(Number(n.dataset.i) === selected)));
  }

  function refresh() {
    const { input } = el();
    results = compute(input.value);
    selected = Math.min(selected, Math.max(0, results.length - 1));
    render();
  }

  function runSelected() {
    const pick = results[selected];
    if (!pick) return;
    hide();
    try { pick.it.run(); } catch (e) { console.error("[nb] palette action failed", e); }
  }

  function show(prefill = "") {
    const { root, input, scopes } = el();
    root.hidden = false;
    input.value = prefill;
    selected = 0;
    scopes.querySelectorAll("span").forEach(s => s.classList.toggle("active-scope", s.dataset.scope === activeScope));
    refresh();
    input.focus();
    input.setSelectionRange(input.value.length, input.value.length);
  }

  function hide() {
    el().root.hidden = true;
    activeScope = "";
  }

  function bind() {
    const { root, input, list, scopes } = el();
    input.addEventListener("input", () => { selected = 0; refresh(); });
    input.addEventListener("keydown", (e) => {
      if (e.key === "ArrowDown") { e.preventDefault(); selected = Math.min(results.length - 1, selected + 1); markSelected(); }
      else if (e.key === "ArrowUp") { e.preventDefault(); selected = Math.max(0, selected - 1); markSelected(); }
      else if (e.key === "Enter") { e.preventDefault(); runSelected(); }
      else if (e.key === "Escape") { e.preventDefault(); hide(); }
      else if (e.key === "Tab") {
        e.preventDefault();
        const order = ["", ">", "#", "*", "@"];
        activeScope = order[(order.indexOf(activeScope) + 1) % order.length];
        input.value = activeScope;
        refresh();
      }
    });
    list.addEventListener("keydown", e => e.preventDefault());
    root.addEventListener("click", e => { if (e.target.hasAttribute("data-close-palette")) hide(); });
    scopes.addEventListener("click", e => {
      const t = e.target.closest("[data-scope]");
      if (!t) return;
      activeScope = t.dataset.scope;
      input.value = activeScope;
      refresh();
      input.focus();
    });
  }

  return { register, bind, show, hide, refresh,
    get open() { return !el().root.hidden; } };
})();
