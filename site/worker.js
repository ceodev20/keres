// Keres marketing site worker: static assets + developer docs routing.
// The docs app lives on the app Worker; the main domain proxies it under
// /developer so the brand and URL hierarchy stay coherent.

const LEGACY_DOCS = {
  "/cli": "/developer/cli",
  "/sdk": "/developer/sdk",
  "/playwright": "/developer/playwright",
  "/mcp": "/developer/mcp",
};

async function proxyDocs(request, url) {
  const target = new URL(url.toString());
  target.protocol = "https:";
  target.host = "app.keresruntime.com";
  target.port = "";
  const headers = new Headers(request.headers);
  headers.delete("host");
  headers.set("x-keres-docs-proxy", "1");
  const response = await fetch(target.toString(), {
    method: request.method,
    headers,
    body: request.method === "GET" || request.method === "HEAD" ? undefined : request.body,
    redirect: "manual",
  });
  return new Response(response.body, { status: response.status, headers: response.headers });
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const path = url.pathname.replace(/\/+$/, "") || "/";

    if (LEGACY_DOCS[path]) {
      return Response.redirect(`https://keresruntime.com${LEGACY_DOCS[path]}`, 308);
    }

    if (
      path === "/developer" ||
      path.startsWith("/developer/") ||
      path === "/desktop" ||
      url.pathname.startsWith("/assets/")
    ) {
      return proxyDocs(request, url);
    }

    return env.ASSETS.fetch(request);
  },
};
