/* ───────────────────────── native bridge ─────────────────────────
 * Talks to the CEF shell through window.nikbrowse (injected by the
 * renderer-process handler only when the Deck runs inside NikBrowse).
 * In any other context (plain browser tab, preview server) the bridge is
 * absent and the Deck keeps its simulated preview behavior.
 *
 * API:  NativeBridge.available           — true when running natively
 *       NativeBridge.invoke(cmd, args)   — Promise of the parsed payload
 *       NativeBridge.lastStats           — freshest {blocked, tabs, active}
 *
 * Stats are polled every 5 s; app.js repaints on "deck:native-stats".
 */
(function () {
  "use strict";

  const native = typeof window !== "undefined" &&
    typeof window.nikbrowse !== "undefined" &&
    window.nikbrowse.available === true;

  const NativeBridge = {
    available: !!native,
    lastStats: null,
    /** Live mirror of the shell's tabs: [{id,url,title,state,active}]. */
    nativeTabs: null,
    invoke(cmd, args) {
      if (!native) return Promise.reject(new Error("native bridge unavailable"));
      return window.nikbrowse.invoke(cmd, args || {});
    },
    /** Subscribe to shell push events: f(name, payload). */
    onEvent(f) {
      if (native) window.nikbrowse.onEvent(f);
    },
  };
  window.NativeBridge = NativeBridge;

  if (!native) return;

  const mark = () => {
    document.body.setAttribute("data-native", "1");
    const tb = document.getElementById("tbBlocked");
    if (tb) tb.title = "Trackers & ads blocked this session (native netfilter)";
  };
  if (document.body) mark();
  else document.addEventListener("DOMContentLoaded", mark);

  async function poll() {
    try {
      NativeBridge.lastStats = await NativeBridge.invoke("stats");
      window.dispatchEvent(new CustomEvent("deck:native-stats"));
    } catch (e) {
      /* shell busy or gone — keep last values */
    }
  }
  poll();
  setInterval(poll, 5000);

  /* Native tab mirror: full snapshot pushed on every tab change. */
  function adoptTabSnapshot(payload) {
    if (!payload || !Array.isArray(payload.tabs)) return;
    NativeBridge.nativeTabs = payload.tabs;
    window.dispatchEvent(new CustomEvent("deck:native-tabs"));
  }
  NativeBridge.onEvent((name, payload) => {
    if (name === "tabs") adoptTabSnapshot(payload);
  });
  NativeBridge.invoke("tab.list").then(adoptTabSnapshot).catch(() => {});
})();
