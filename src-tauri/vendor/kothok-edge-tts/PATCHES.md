# kothok-edge-tts local patch

This directory contains `kothok-edge-tts 0.2.10` (MIT, Nayeem Bin Ahsan),
copied from the crates.io release and patched locally for Keres.

## Why

Upstream 0.2.10 (July 2026) targets
`wss://speech.platform.bing.com/consumer/speech/synthesize/readaloud/edge/v1`.
Since October 2026 Microsoft's Edge Read Aloud synthesis endpoint rejects that
host with HTTP 403. Edge 155 synthesizes through
`wss://api.msedgeservices.com/tts/cognitiveservices/websocket/v1`, which also
accepts the legacy trusted client token supplied as
`Ocp-Apim-Subscription-Key` with the legacy `Sec-MS-GEC` query parameters.

## Change

- `src/connection.rs`: switched the synthesis WebSocket host/path to
  `api.msedgeservices.com/tts/cognitiveservices/websocket/v1` and changed the
  token query parameter from `TrustedClientToken` to
  `Ocp-Apim-Subscription-Key`.
- `src/edge_tts.rs` and `src/protocol.rs`: removed debug/warn log excerpts of
  message bodies so utterance text and word metadata cannot enter Keres logs;
  only the path and body length are logged.
- Everything else is unchanged from the crates.io release.

The license (`LICENSE`) is preserved verbatim. When upstream publishes a
release that supports the new endpoint / `Sec-MS-GEC` v2 token, remove this
patch and bump the pinned dependency in `src-tauri/Cargo.toml`.
