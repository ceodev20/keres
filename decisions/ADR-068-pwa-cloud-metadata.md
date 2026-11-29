# ADR-068 — PWA Cloud Metadata and Task Catalog

**Status:** Accepted
**Date:** November 2026

## Decision

The PWA can create schedules for cloud profiles. To do that safely, Desktop
syncs a minimal task catalog:

```text
account_id, profile_group_id, task_id, task_name, updated_at
```

No prompts, instructions, outputs, page content, cookies, or credentials leave
the machine. The catalog is account-scoped and used only to offer tasks in the
PWA schedule picker. Desktop also sends alert policy with schedule sync when
available.

Local schedule events can reach Keres Remote through `POST /v1/pwa/events` with
task/schedule/run metadata and an error code. The endpoint never accepts task
content.

## Consequences

- Mobile schedule creation works without downloading workspace data.
- Task names are service metadata visible to the signed-in account; this is
  documented and can be opted out by not syncing the catalog.
- The cloud control plane remains a metadata plane, not a workspace replica.
