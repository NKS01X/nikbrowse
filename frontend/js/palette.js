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
  let trigger;

  const el = () => ({
    root: document.getElementById("palette"),
    input: document.getElementById("paletteInput"),
    list: document.getElementById("paletteResults"),
    scopes: document.getElementById("paletteScopes"),
    empty: document.getElementById("paletteEmpty"),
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
    const { list, scopes, input, empty } = el();
    empty.hidden = results.length > 0;
    list.hidden = !results.length;
    input.setAttribute("aria-expanded", String(results.length > 0));
    const scope = scopeOf(input.value) || activeScope;
    scopes.querySelectorAll("button").forEach(button => button.setAttribute("aria-pressed", String(button.dataset.scope === scope)));
    list.innerHTML = results.map(({ it }, i) => `
      <button type="button" class="palette-item" id="palette-option-${i}" role="option" tabindex="-1" data-i="${i}" aria-selected="false">
        <span class="pi-icon"><svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${it.icon || groupIcon(it.group)}</svg></span>
        <span><b>${escapeHtml(it.label)}</b>${it.hint ? `<small>${escapeHtml(it.hint)}</small>` : ""}</span>
        ${it.keys ? `<kbd>${escapeHtml(it.keys)}</kbd>` : ""}
      </button>`).join("");
    markSelected();
  }

  const escapeHtml = s => String(s ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

  function markSelected(scroll = false) {
    const { list, input } = el();
    const active = list.children[selected];
    for (const node of list.children) node.setAttribute("aria-selected", String(node === active));
    if (active) input.setAttribute("aria-activedescendant", active.id);
    else input.removeAttribute("aria-activedescendant");
    if (scroll && active) active.scrollIntoView({ block: "nearest" });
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
    const { root, input } = el();
    trigger = document.activeElement;
    root.hidden = false;
    document.getElementById("app").inert = true;
    input.value = prefill;
    selected = 0;
    refresh();
    input.focus();
    input.setSelectionRange(input.value.length, input.value.length);
  }

  function hide() {
    const { root, input } = el();
    root.hidden = true;
    document.getElementById("app").inert = false;
    input.setAttribute("aria-expanded", "false");
    input.removeAttribute("aria-activedescendant");
    activeScope = "";
    if (trigger?.isConnected && trigger !== document.body) trigger.focus();
    if (!trigger || document.activeElement === document.body) document.getElementById("commandInput").focus();
  }

  function bind() {
    const { root, input, list, scopes } = el();
    input.addEventListener("input", () => { selected = 0; refresh(); });
    input.addEventListener("keydown", event => {
      if (event.isComposing) return;
      if (["ArrowDown", "ArrowUp"].includes(event.key) && results.length) {
        event.preventDefault();
        selected = (selected + results.length + (event.key === "ArrowDown" ? 1 : -1)) % results.length;
        markSelected(true);
      } else if (event.key === "Enter") { event.preventDefault(); runSelected(); }
    });
    root.addEventListener("keydown", event => {
      if (event.key === "Escape") { event.preventDefault(); hide(); }
      if (event.key !== "Tab") return;
      const stops = [input, root.querySelector("button[data-close-palette]"), ...scopes.querySelectorAll("button")];
      const index = stops.indexOf(document.activeElement);
      if (event.shiftKey && index <= 0 || !event.shiftKey && index === stops.length - 1) {
        event.preventDefault();
        stops[event.shiftKey ? stops.length - 1 : 0].focus();
      }
    });
    list.addEventListener("click", event => {
      const option = event.target.closest("[data-i]");
      if (option) { selected = Number(option.dataset.i); runSelected(); }
    });
    root.addEventListener("click", event => { if (event.target.closest("[data-close-palette]")) hide(); });
    scopes.addEventListener("click", event => {
      const button = event.target.closest("[data-scope]");
      if (!button) return;
      if (scopeOf(input.value)) input.value = input.value.slice(1).trimStart();
      activeScope = button.dataset.scope;
      selected = 0;
      refresh();
      input.focus();
    });
  }

  return { register, bind, show, hide, refresh,
    get open() { return !el().root.hidden; } };
})();
