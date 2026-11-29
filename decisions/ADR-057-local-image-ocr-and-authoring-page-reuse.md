# ADR-057 — Local image OCR and authoring page reuse

**Status:** Accepted  
**Date:** November 2026

## Context

Script generation already had image primitives, but the generation guide did not
document them. The saved-file catalog only scanned the workspace root and did
not recognize image files, so a screenshot at
`screenshots/recordings/screenshot3.png` was invisible to the model. The model
therefore emitted `fail("image editing unsupported")`.

Word-level edits such as “blur the word politics” also need a text locator;
`image_blur` itself only accepts a rectangle. Sending the screenshot to a cloud
vision model by default would conflict with Keres' local-first/privacy model.

Separately, generation only used the editor's session/page ids. An open browser
for the profile was ignored when those ids were absent or stale, causing the
“AI needs to see the page” dead end even while the user had the page open.

## Decision

1. **Local OCR first.** Image word location uses the platform OCR engine. On
   Windows this is `Windows.Media.Ocr`, behind the existing `windows` crate.
   Other platforms return an explicit unsupported error; no screenshot is
   uploaded to a provider as a fallback.
2. **Image primitives are first-class in authoring.** `SCRIPT_GENERATION_GUIDE`
   documents `image_info`, `image_crop`, `image_resize`, `image_blur`,
   `image_redact`, `image_strip_metadata`, `image_text_boxes`,
   `image_find_text`, `image_blur_text`, and `image_redact_text`.
3. **Workspace inventory is bounded and recursive.** The saved-file catalog
   finds named files in subfolders, includes the exact relative path and image
   dimensions, and never includes image bytes in the prompt.
4. **Deterministic image fallback.** When every provider is unavailable,
   `local_image_edit_recipe` resolves the named image, extracts the requested
   word, and emits `image_blur_text`/`image_redact_text` source.
5. **Authoring page reuse is safe.** Generation attaches the visible drivable
   page of an already-running profile browser (including provisioning a session
   for a running runtime), then retries when the requested page is stale. It
   never launches a browser or navigates during authoring. Bare domains are
   normalized for evidence, and `www`/bare hosts compare equal.
6. **Redaction is preferred for privacy.** Blur is available because the user
   asked for it, but the guide recommends `image_redact_text` for sensitive
   text because blur can be reversed.

## Consequences

- Natural-language image edits work locally on Windows, including
  `screenshot3.png` in a nested screenshots folder.
- Image generation is honest on unsupported platforms rather than silently
  sending data to a cloud provider.
- A running browser page is used before public HTTP evidence, reducing the
  “page needed” failure without violating the no-silent-navigation rule.
- No cookie/header values enter generated source or prompts.

## Non-goals

- Cross-platform OCR (macOS/Linux) is intentionally unsupported for now.
- This ADR does not persist transport cookies. Browser transport sniffing still
  requires a live browser when a challenge/cookie refresh is needed.
