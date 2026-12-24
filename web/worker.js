// app.keresruntime.com Ã¢â‚¬â€ Keres Remote + developer portal.
// Static assets stay on Cloudflare; /api/* is a same-origin proxy to the
// backend so the PWA can keep its opaque session in an HttpOnly cookie.

const API_ORIGIN = "https://api.keresruntime.com";
const LEGACY_DOCS = {
  "/cli": "/developer/cli",
  "/sdk": "/developer/sdk",
  "/playwright": "/developer/playwright",
  "/mcp": "/developer/mcp",
};
const ALLOWED_API = [
  "/v1/pwa/",
  "/v1/cloud/",
  "/v1/auth/",
  "/v1/entitlements",
  "/v1/notifications",
  "/v1/devices",
  "/v1/billing/",
  "/v1/orgs",
  "/v1/orgs/",
  "/v1/client/",
  "/v1/announcements",
  "/v1/llm/chat",
  "/v1/llm/",
  "/v1/admin/",
];

function securityHeaders(response) {
  const headers = new Headers(response.headers);
  headers.set("strict-transport-security", "max-age=31536000; includeSubDomains");
  headers.set("x-content-type-options", "nosniff");
  headers.set("referrer-policy", "strict-origin-when-cross-origin");
  headers.set(
    "permissions-policy",
    "clipboard-read=(self), clipboard-write=(self), fullscreen=(self), camera=(), microphone=()",
  );
  headers.set("x-frame-options", "DENY");
  headers.set(
    "content-security-policy",
    "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; " +
      "img-src 'self' data: blob:; font-src 'self'; connect-src 'self' https://api.keresruntime.com wss://api.keresruntime.com; " +
      "frame-src https://api.keresruntime.com; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'",
  );
  return headers;
}

async function proxyApi(request, env, url) {
  const path = url.pathname.slice(4);
  if (!ALLOWED_API.some((prefix) => path === prefix || path.startsWith(prefix))) {
    return new Response(JSON.stringify({ code: "NOT_FOUND", message: "Unknown app endpoint." }), {
      status: 404,
      headers: { "content-type": "application/json" },
    });
  }
  const upstream = new URL(API_ORIGIN);
  upstream.pathname = path;
  upstream.search = url.search;
  const headers = new Headers(request.headers);
  headers.delete("host");
  headers.set("x-forwarded-host", url.host);

  const response = await fetch(upstream.toString(), {
    method: request.method,
    headers,
    body: request.method === "GET" || request.method === "HEAD" ? undefined : request.body,
    redirect: "manual",
  });
  const out = new Response(response.body, {
    status: response.status,
    headers: response.headers,
  });
  out.headers.set("cache-control", "no-store");
  return out;
}

async function serveStatic(request, env, url) {
  let response = await env.ASSETS.fetch(request);
  if (response.status === 404) {
    const isPage = !url.pathname.includes(".") && !url.pathname.startsWith("/api/");
    if (isPage) {
      const fallback = new URL(url.toString());
      fallback.pathname = "/";
      response = await env.ASSETS.fetch(new Request(fallback.toString(), request));
    }
  }
  const headers = securityHeaders(response);
  if (url.pathname === "/mobile/sw.js") {
    headers.set("service-worker-allowed", "/mobile/");
    headers.set("cache-control", "no-cache");
  }
  if (
    url.pathname === "/" ||
    url.pathname === "/index.html" ||
    (url.pathname.startsWith("/mobile") && !url.pathname.includes("."))
  ) {
    // Navigation shells must always fetch the latest hashed bundle so an
    // installed PWA cannot keep running an older cached frontend.
    headers.set("cache-control", "no-store");
  }
  if (url.pathname === "/mobile/manifest.webmanifest") {
    headers.set("content-type", "application/manifest+json");
  }
  return new Response(response.body, { status: response.status, headers });
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const normalized = url.pathname.replace(/\/+$/, "") || "/";
    if (normalized === "/operator") {
      return Response.redirect(`${url.origin}/admin`, 308);
    }
    if (
      url.hostname === "app.keresruntime.com" &&
      request.headers.get("x-keres-docs-proxy") !== "1"
    ) {
      if (LEGACY_DOCS[normalized]) {
        return Response.redirect(`https://keresruntime.com${LEGACY_DOCS[normalized]}`, 308);
      }
      if (normalized === "/desktop" || normalized.startsWith("/developer")) {
        return Response.redirect(`https://keresruntime.com${normalized}`, 308);
      }
    }
    if (request.method === "OPTIONS") {
      return new Response(null, {
        status: 204,
        headers: {
          "access-control-allow-origin": url.origin,
          "access-control-allow-credentials": "true",
          "access-control-allow-headers": "content-type,x-keres-pwa,authorization",
          "access-control-allow-methods": "GET,POST,PUT,PATCH,DELETE,OPTIONS",
        },
      });
    }
    if (url.pathname.startsWith("/api/")) return proxyApi(request, env, url);
    return serveStatic(request, env, url);
  },
};
