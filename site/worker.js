// Keres marketing site worker: static assets with deterministic routing.
// The `_redirects` file is a Pages-only mechanism — on Workers Static
// Assets the routing lives here so `/developer` (clean URL) always serves
// the developer page, with or without a trailing slash.
export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const path = url.pathname.replace(/\/+$/, "") || "/";
    if (path === "/developer") {
      url.pathname = "/developer.html";
      return env.ASSETS.fetch(new Request(url.toString(), request));
    }
    return env.ASSETS.fetch(request);
  },
};
