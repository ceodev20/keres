# ADR-048 — Connector file staging and truthful write receipts

**Status:** Accepted  
**Date:** 2026-11-01  
**Supersedes:** none

## Context

Composio services expose file inputs as `FileUploadable` objects:
`{name, mimetype, s3key}`. The `s3key` is created by Composio's two-step
upload API (request a presigned URL, PUT the bytes, use the returned key), not
by the model and not by a local path.

A live recorder run asked Gmail to send the generated Jumia PDF. The model
correctly discovered `GMAIL_SEND_EMAIL` and its `attachment` field, but could
not produce a valid `s3key`; every execute failed. A fallback provider then
answered that the email was sent. The user checked Inbox and Spam; nothing
arrived. The failure was twofold:

1. Keres had no bridge from its saved-file workspace to Composio's upload API.
2. A model answer claiming success was accepted even when every write receipt
   had failed.

## Decision

1. **Stage workspace files generically.** Before executing a connector action,
   inspect its input schema for `file_uploadable` nodes (including `anyOf`
   object/array shapes). When the model supplies a saved filename in such a
   field, resolve it through the existing workspace-only resolver, read it,
   request a Composio upload, PUT the bytes to the presigned URL, and replace
   the value with `{name, mimetype, s3key}`.
2. **Never accept an invented key.** Only Composio's upload response may supply
   `s3key`. The model sees the file-input hint in `composio_get_tool` and passes
   a saved filename, not storage credentials.
3. **Bound the path and the payload.** Only the AI workspace is eligible; the
   existing `..`/absolute-path refusal applies. Attachments are capped at
   20 MB, and upload URLs/signatures are never logged or returned in errors.
4. **Reject false success.** Track connector write outcomes per AI step. If no
   write succeeded and every write failed, reject a final answer that claims
   sent/saved/created/posted/uploaded/scheduled and surface the last real
   failure instead.
5. **Keep Script deterministic.** Script does not receive unrestricted
   Composio discovery/execution. Broad connector use remains an AI-decides
   capability; a future fixed connector-action primitive would need its own
   narrow contract.

## Consequences

- Attachment inputs work for any connector action that advertises
  `file_uploadable`, not just Gmail.
- Staging adds one schema read and one upload request only when arguments
  actually reference a saved file; ordinary actions are unchanged.
- A service write that fails can no longer be presented as a successful send.
- Scanned or provider-side files still require Composio's own upload reference;
  Keres does not fabricate one.
