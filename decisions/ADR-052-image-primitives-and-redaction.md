# ADR-052: Sandboxed Image Primitives and Redaction

**Status:** Accepted
**Date:** November 2026
**Related:** ADR-043 (Rhai script steps), ADR-044 (files sandbox), `src-tauri/src/images/mod.rs`, `src-tauri/src/human/script.rs`

## Context

Scripts could read documents and write files but could not inspect, crop, resize,
blur, redact or strip metadata from images. The same gap blocked token-saving
element crops and privacy redaction before an image leaves the machine.

## Decision

1. **One image module, no script-specific codecs.** `src-tauri/src/images/mod.rs`
   owns `info`, `crop`, `resize`, `blur`, `redact` and `strip_metadata`.
2. **Add `image` directly.** The crate is already in the graph via `arboard`;
   only PNG/JPEG/WebP/GIF/BMP features are enabled. This is a small incremental
   build cost, not a new image stack.
3. **Paths stay in the workspace.** The Script engine resolves both source and
   destination with `resolve_sandboxed`; the image module itself never accepts an
   absolute path from a script.
4. **Bounds are checked before allocation.** 25 MB input, 40 MP decoded, 16,384 px
   per dimension. Crop rectangles are clamped; impossible regions fail loudly.
5. **Redaction is opaque.** `image_redact` fills solid black. `image_blur` exists
   for visual softening but is documented as reversible enough to be unsuitable
   for secrets. `image_strip_metadata` decodes and re-encodes, dropping EXIF/text
   chunks/ICC profiles.
6. **Verification is side-effect free.** Image writes respect `ScriptCtx::dry_run`,
   like every file primitive. A proof run cannot create or modify a file.

## Consequences

- `SCRIPT_PRIMITIVES_VERSION` moves 6 -> 7. The change is additive; older scripts
  keep their meaning.
- A script can crop an element screenshot, redact a region, strip metadata, and
  write only the small image for a model or a report.
- The image module has no network, shell, or arbitrary-path surface.
