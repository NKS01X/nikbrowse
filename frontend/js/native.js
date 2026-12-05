/* A native transport is injected only into the dedicated Deck document. */
(() => {
  const send = window.__nikbrowseSend;
  const available = typeof send === "function";
  const handlers = new Set();
  const pending = new Map();
  let requestId = 0;

  if (available) {
    document.body.dataset.native = "1";
    window.__nikbrowseReply = (id, ok, payload) => {
      const request = pending.get(id);
      if (!request) return;
      pending.delete(id);
      clearTimeout(request.timeout);
      try {
        const result = JSON.parse(payload);
        if (ok) request.resolve(result);
        else request.reject(new Error(result.error || "Browser command failed."));
      } catch (error) {
        request.reject(error);
      }
    };
    window.__nikbrowseEvent = (name, payload) => {
      const result = JSON.parse(payload);
      for (const handler of handlers) handler(name, result);
    };
  }

  window.NativeBridge = {
    available,
    invoke(command, args = {}) {
      if (!available) return Promise.reject(new Error("Native browser controls are unavailable in this preview."));
      return new Promise((resolve, reject) => {
        const id = ++requestId;
        const timeout = setTimeout(() => {
          pending.delete(id);
          reject(new Error("The browser took too long to answer."));
        }, 15_000);
        pending.set(id, { resolve, reject, timeout });
        try {
          send(command, JSON.stringify(args), id);
        } catch (error) {
          pending.delete(id);
          clearTimeout(timeout);
          reject(error);
        }
      });
    },
    onEvent(callback) { if (available) handlers.add(callback); },
  };
})();
