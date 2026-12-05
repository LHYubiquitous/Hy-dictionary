/**
 * Content script scaffold (EXT-02).
 * Full closed Shadow DOM selection popover & lookup card will be implemented in EXT-03.
 */
(() => {
  const ext = globalThis.browser ?? globalThis.chrome;
  if (!ext?.runtime?.onMessage) return;

  ext.runtime.onMessage.addListener((message, _sender, sendResponse) => {
    if (message?.type === "HY_SHOW_LOOKUP") {
      sendResponse({ ok: true, pendingExt03: true, query: String(message.query || "") });
      return false;
    }
    return false;
  });
})();
