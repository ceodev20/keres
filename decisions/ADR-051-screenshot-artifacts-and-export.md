# ADR-051: Screenshot Artifacts and Export

**Status:** Accepted
**Date:** November 2026
**Related:** ADR-044 (one files sandbox), `src-tauri/src/human/playback.rs`, `src-tauri/src/commands/files.rs`, `src/pages/Files.tsx`

## Context

The recorder's Screenshot step was a no-op: playback returned `StepRecovery::Direct`
without taking or saving an image. Console screenshots returned base64 only. A user
who took a screenshot could not find it in the Files workspace or the OS explorer.

## Decision

1. **A screenshot is a file first.** Recorder screenshots are written to
   `ai_files/screenshots/<recording>/<name>.<png|jpg>` through the one workspace
   sandbox. A step variable (when set) receives the workspace-relative path, not
   base64.
2. **Base64 never becomes the artifact.** Base64 is accepted only at the IPC
   boundary and is decoded immediately. It is never logged or written into a
   recording.
3. **Screenshots support viewport, full page and picked element.** Element capture
   uses CDP `Page.captureScreenshot` with a clip; engines without native element
   capture report unsupported rather than silently capturing the whole page.
4. **Export is a copy, not a second workspace.** Files and the console can
   "Save a copy..." through the OS save dialog. The backend validates the source
   inside the workspace and writes only the chosen destination. The frontend
   remembers the last export folder; there is no second mutable workspace root.
5. **Size and path rules are structural.** New files are 25 MB-capped, path
   traversal is refused by the workspace resolver, and overwriting requires an
   explicit flag.

## Consequences

- A screenshot the user takes is visible in Saved files and can be exported or
  revealed in the OS file explorer.
- Agent/tool screenshots can target one element, reducing model tokens.
- The recording schema stays additive: screenshot options live in step `meta`,
  so old recordings replay unchanged.
