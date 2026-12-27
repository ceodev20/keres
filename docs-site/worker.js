// Keres Docs static assets worker (docs.keresruntime.com).
export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const path = url.pathname.replace(/\/+$/, "") || "/";
    if (path === "/mcp" || path === "/webhooks" || path === "/guide") {
      const target = new URL(url.toString());
      target.pathname = "/";
      target.hash = path.slice(1);
      return Response.redirect(target.toString(), 302);
    }
    return env.ASSETS.fetch(request);
  },
};
