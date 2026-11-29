# Image and Network Capture Architecture

**Status:** Implemented (November 2026)
**Related ADRs:** ADR-051, ADR-052, ADR-053

## Image pipeline

```text
Screenshot step / console
        |
        v
ScreenshotData (base64 at IPC only)
        |
        v
saved-files workspace (png/jpg)
        |
        +--> Script image primitives (crop, resize, blur, redact, strip)
        |
        +--> Files "Save a copy..." (OS dialog)
```

The workspace is the single source of truth. Export is a copy to a user-selected
absolute destination. Script image operations only accept workspace-relative
paths and are side-effect free during verification.

## Network capture pipeline

```text
Page request (fetch/XHR/navigation)
        |
        v
CDP Network domain (request/response metadata)
        |
        v
WaitForResponse (URL pattern + method, bounded timeout)
        |
        +--> Network.getResponseBody (opt-in, capped)
        |
        v
NetworkCaptureData (in memory)
        |
        +--> Extract step variable
        +--> Rhai parse_json (XSSI prefix tolerated)
        +--> optional save via the files workspace
```

No page monkey-patching, extension bridge, or persisted cookies. Expired tokens
are refreshed by replaying the UI/reload flow, then capturing the new response.

## Permissions

| Layer | Metadata | Body |
| --- | --- | --- |
| Chromium | `AutomationNetworkObserve` | `AutomationNetworkBody` |
| Gecko/Camoufox | unsupported | unsupported |
| Programmatic owners | observe only | denied by default |

## Logging

Never log request/response bodies, cookies, authorization headers, or base64
screenshots. Log only operation, URL (if not sensitive), status, byte count, and
truncation.

## Local OCR and word redaction (ADR-057)

`screenshot3.png`-style artifacts are found recursively in the saved-files
workspace and catalogued with their exact relative path, dimensions and format.
No image bytes are sent as prompt evidence.

Image primitives include `image_text_boxes`, `image_find_text`,
`image_blur_text` and `image_redact_text`. Word location is local OCR:
Windows uses `Windows.Media.Ocr`; other platforms return an explicit
unsupported error. The OCR result is bounded to word text and pixel boxes.
`image_redact_text` is the privacy-safe option; blur is retained for explicit
visual-blur requests because it is reversible.

The deterministic local image recipe handles "blur/redact the word X" when no
AI provider is available: it resolves the actual workspace path, OCRs the word,
writes a new image, and proves the operation without a network call.
