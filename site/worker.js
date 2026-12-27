// Keres marketing site worker: static assets + developer docs routing.
// The docs app lives on the app Worker; the main domain proxies it under
// /developer so the brand and URL hierarchy stay coherent.

const LEGACY_DOCS = {
  "/cli": "/developer/cli",
  "/sdk": "/developer/sdk",
  "/playwright": "/developer/playwright",
  "/mcp": "/developer/mcp",
};
const API_ORIGIN = "https://api.keresruntime.com";

async function proxyBuildRequest(request) {
  if (request.method !== "POST") {
    return new Response(JSON.stringify({ code: "METHOD_NOT_ALLOWED" }), {
      status: 405,
      headers: { "content-type": "application/json; charset=utf-8", allow: "POST" },
    });
  }
  const target = `${API_ORIGIN}/v1/leads`;
  const response = await fetch(target, {
    method: "POST",
    headers: {
      "content-type": "application/json; charset=utf-8",
      "x-forwarded-host": new URL(request.url).host,
    },
    body: request.body,
  });
  const headers = new Headers(response.headers);
  headers.set("cache-control", "no-store");
  return new Response(response.body, { status: response.status, headers });
}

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

    if (path === "/api/build-request") {
      return proxyBuildRequest(request);
    }

    if (path === "/for-developers") {
      const target = new URL(url.toString());
      target.pathname = "/for-developers.html";
      return env.ASSETS.fetch(new Request(target.toString(), request));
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
