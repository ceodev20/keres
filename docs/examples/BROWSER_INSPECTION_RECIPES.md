# HTTP-First Recipe Examples

These are the shapes proven by the live smoke tests. Scripts run with zero
model calls at replay. The browser is only a transport sniffer/fallback.

## Nairaland topics — HTTP first, browser sniff fallback

```rhai
let url = "https://www.nairaland.com/";
let first = http_get(url);
let html = first.body;

let expected = parse_html(html, "table").len() > 0;
if (first.status >= 400 || is_challenge_page(html) || !expected) {
    browser_refresh_sniff(url);       // reload/navigate only to capture context
    let sniffed = http_get_sniffed(url); // raw HTTP with cookies+headers
    html = sniffed.body;
}

if (is_challenge_page(html) || !looks_like_html(html)) {
    let fallback = browser_fetch(url);  // approved final fallback
    html = fallback.body;
}

let rows = [];
for link in content_links(html) {
    let name = text_trim(link.text);
    let href = extract_attribute(link, "href");
    let absolute = join_url(url, href);
    let shape = url_shape(absolute);
    if name.len() > 2 && (shape.starts_with("/:id/") || shape == "/:id") {
        rows.push(#{"title": name, "url": absolute});
    }
}

rows
```

The source contains no cookie or header values. Topic detection is structural
(`/:id/:slug`), not a Nairaland class name.

## Refreshing stale transport context

```rhai
let url = "https://www.nairaland.com/";
browser_refresh_sniff(url);      // reload current tab (or navigate to url)
let response = http_get_sniffed(url);
response.body
```

`browser_refresh_sniff` returns header/cookie NAMES and counts only,
`valuesIncluded: false`. Call it again whenever the page stops returning the
expected HTML.

## Google AI Mode — page + network payload

```rhai
let page = browser_visit("https://www.google.com/search?udm=50&q=what+is+automation&hl=en");
let info = browser_inspect();
let response = browser_network_json("/async/", "GET", 2097152);
let payload = parse_json(response.body);

#{
    "url": page.url,
    "title": page.title,
    "html_len": page.html.len(),
    "network": info.network.len(),
    "cookies": info.cookies.len(),
    "status": response.status,
    "bytes": response.body.len(),
    "json": stringify_json(payload)
}
```

`browser_network_json` chooses the newest observed JSON response and validates
it, so it does not return Google's JS async module by mistake. `info.cookies`
contains metadata only; values are never exposed.

## Authenticated API without exporting cookies

```rhai
let response = browser_fetch("https://example.com/api/items", "GET");
let data = parse_json(response.body);
data.items
```

`browser_fetch` runs in the page with `credentials: "include"`. Use
`browser_reload` and re-discover when an endpoint changes.
