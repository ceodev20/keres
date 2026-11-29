# ADR-078: Agent Runtime Fixes for OpenCode Go and User Files

**Status:** Accepted, implemented  
**Date:** November 2026  
**Related:** ADR-019 (providers), ADR-022 (agent permissions), ADR-077
(default provider), ADR-076 (authoring)

## Context

A real OpenCode Go subscription was connected through the Custom endpoint
(`https://opencode.ai/inference/go/v1`). Agent runs failed with:

> Request is missing x-opencode-session and cannot be routed efficiently.

A second run reached the provider but the agent could not see
`nairaland_topics.csv`, even though the file existed in the user's Files
workspace. Element-read tools (`get_text`, `get_html`, `get_attribute`) were
also denied under `browse_and_interact` because the permission classifier did
not list them.

## Decisions

1. **OpenCode Go session identity.**
   - Requests to `opencode.ai` send:
     - `x-opencode-session: keres-<process>-<nanos>` (stable for the process)
     - `x-opencode-client: keres`
   - The session id is opaque and contains no user data.
   - A stable process id satisfies routing/cache affinity for now; per-agent
     ids are a future refinement.

2. **Agent file tools use the user Files workspace.**
   - `workspace_root` resolves to `<data>/ai_files`, not a hidden
     per-agent copy.
   - Agent `read_file`, `read_table`, `write_file`, `write_table`, uploads and
     `rhai_step` therefore see and produce the same files the Files page shows.
   - Memory remains per-agent.

3. **Every catalog tool is classified.**
   - `get_text`, `get_attribute`, `get_html` are Observe/Low.
   - Hover/right-click/double-click/drag/select/focus/blur/scroll-into-view/
     dialog are Interact/Medium.
   - Cookie tools and script/Rhai are Script/High.
   - Upload is File/Medium.
   - No catalog tool may fall through to an implicit policy denial.

## Consequences

- OpenCode Go works for both agent and Smart authoring requests.
- “Read nairaland_topics.csv … save topic1.json” completes in the real CLI
  agent against the live provider.
- Agents can read user files without a hidden copy step; their outputs appear
  in Files.
- File isolation is now at the user workspace boundary, not per agent.

## Non-goals

- Giving agents arbitrary filesystem access.
- Sharing per-agent memory.
- Sending user data in session headers.
