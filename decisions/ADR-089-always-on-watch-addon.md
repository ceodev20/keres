# ADR-089: Always-On Watchers as a Separate Monthly Add-On

## Status

Accepted

## Context

Live watchers need a browser process that stays alive. Managed Cloud is
ephemeral-only in production so idle machines do not burn credits. Forcing
watchers into the main Pro plan would raise the price for every user and hide
a continuous infrastructure cost. Users may also want to supply their own VPS.

## Decision

- Managed Always-On is an optional monthly add-on (`addon_always_on`), one
  workspace runner shared by that workspace's watcher tasks.
- BYO Always-On is included with Pro because the user pays the VPS provider.
- A task with watches never runs on an ephemeral cloud machine. Moving it to
  Cloud requires an Always-On runner and disarms the local watch.
- The runner uses persistent storage, restart-always, and `KERES_MODE=always_on`.
- The add-on covers runner uptime; watch-triggered task runs continue to use
  normal cloud credits.
- Keres does not purchase infrastructure during development or tests. Managed
  tests use the memory provider; the BYO path is verified against the user's
  own server.

## Consequences

- Pro users have two choices: buy the managed runner or connect their server.
- Always-On state must be explicit in entitlements, machine metadata, and the
  control-plane API.
- Watch ownership must be one instance at a time: Cloud-owned tasks cannot be
  re-armed locally.
