# ADR-060 — Managed Cloud Execution and Wake-on-Schedule

**Status:** Accepted  
**Date:** November 2026  
**Supersedes boundary in:** ADR-032 (backend platform), CLOUD_ARCHITECTURE §2.2, STAGES §14  
**Related:** ADR-061 (profile key escrow), ADR-029 (scheduler), ADR-038 (pricing)

---

## 1. Context

Keres is local-first and currently has no cloud execution implementation. The
existing architecture documents state that Keres must not become a cloud
provider, must not resell infrastructure, and must not hold user workspace
data (`docs/cloud/CLOUD_ARCHITECTURE.md`, `stages/STAGES.md`).

The product requirement for 24/7 scheduled automation conflicts with that
boundary when the user's desktop is asleep. The practical options are:

1. Require the user to own and connect a cloud server.
2. Let Keres operate infrastructure on the user's behalf and include it in the
   Keres subscription.

Option 1 preserves the original boundary but adds 10–15 minutes of friction and
requires infrastructure knowledge. Option 2 is the only path that satisfies
"one toggle, no server knowledge" for non-technical users.

At the same time, provider abstraction, profile isolation, and the runtime
contracts must remain intact. Keres must not become a general-purpose
infrastructure orchestrator.

---

## 2. Decision

Keres supports **two execution models behind one runtime contract**:

### Model A — Keres Cloud (managed, default for Pro)

- Keres owns the infrastructure provider account and pays the provider.
- Keres provisions a dedicated machine and persistent volume per account.
- The machine sleeps at zero compute cost and is woken by a central scheduler.
- Keres bills the user through the existing Keres subscription/add-on, not as
  an itemized infrastructure reseller.
- Provider identity (e.g. Fly.io) is never shown in the default UI.

### Model B — Connect Your Server (BYO)

- The user owns the provider account and infrastructure billing.
- The user runs the published `keres-runner` container with an enrollment
  token.
- The same control plane, job contract, and runner binary are used.

The provider abstraction remains authoritative:

```text
Keres Cloud Control Plane
        │
        ├── ManagedProvider (Keres-operated)
        │     └── FlyProvider (first implementation)
        │
        └── EnrolledNodeProvider (user-operated)
```

Adding a provider must not change the profile, task, agent, scheduler, or
automation layers.

---

## 3. Execution model

```text
Desktop / CLI
   │  encrypted profile + task + schedule
   ▼
Control Plane (Cloudflare Worker + Supabase + R2)
   │  cron every minute
   │  wake_at = run_at - 60s
   ▼
Provider API (Fly Machines or enrolled node)
   │  start / stop / image update
   ▼
keres-runner (PID 1, pre-baked image)
   │  decrypt → Xvfb → browser → task → flush → exit(0)
   ▼
Persistent volume + encrypted object storage
```

Invariants:

1. **One logical machine per account group.** No cross-account disk or memory.
2. **Runner exits when work is done.** Exit is the sleep signal.
3. **No inbound management ports.** Runner talks outbound to the control plane.
4. **Central scheduler is the only wake authority.** A stopped machine cannot
   wake itself.
5. **Jobs are idempotent.** `occurrence_id` is unique per task occurrence.
6. **Overlap queues onto the running machine.** It never starts a second one.
7. **Watchdog is authoritative.** Server-side and runner-side timeouts both
   stop runaway work.
8. **Image updates are lazy.** A machine keeps its image until the next wake,
   then is updated if compatible. User data is never in the image.

---

## 4. Business boundary

Keres may resell compute **only** as an included part of the Keres managed
execution product. Specifically:

- Keres may include a fair-use cloud allowance in Pro or a Cloud Add-On.
- Keres may charge for Keres Cloud execution time.
- Keres must not offer arbitrary VM hosting, general infrastructure management,
  or provider-account resale.
- Provider accounts, provider contracts, and provider support remain between
  Keres and the provider for Model A, and between the user and the provider for
  Model B.

The earlier absolute prohibition is narrowed to:

> Keres must not become a general-purpose cloud provider or infrastructure
> marketplace. Managed execution compute is a Keres product feature with a
> documented fair-use boundary.

---

## 5. Data boundary

The control plane stores only service data:

- account and machine identifiers
- job metadata and timestamps
- usage ledger entries
- encrypted profile bundle references and key envelopes
- hashed one-time tokens

It never stores plaintext cookies, passwords, task outputs, agent memory, or
browser profile contents. Encrypted bundles live in object storage and are
opaque to the control plane. See ADR-061 for the key model.

---

## 6. Consequences

Positive:

- 24/7 automation without a user-managed server.
- Near-zero idle cost through exit-on-complete.
- One runtime and one job contract for managed and BYO execution.
- Existing scheduler semantics are reused.

Negative / risks:

- Keres now has an infrastructure cost line and an abuse surface.
- Provider outages become Keres-visible incidents.
- Key escrow introduces a privacy tradeoff (ADR-061).
- The control plane becomes a billable-path dependency for managed runs.

Mitigations:

- Per-task timeout, daily wake cap, monthly usage cap, budget alerts, kill
  switch.
- Provider adapter isolation and staging-first rollout.
- Explicit key-mode disclosure in onboarding.
- No plaintext workspace data at rest.

---

## 7. Acceptance criteria

- One managed account can schedule a task, wake a sleeping machine, complete
  the task, and return to sleep with no user action.
- Two schedules inside the same window run on one machine, never two.
- A forced runner kill is detected and the machine is stopped by the watchdog.
- A BYO node uses the same job contract and runner binary.
- No endpoint exposes a browser debugging port or an unauthenticated console.
- All cloud docs and `api/CLOUD_API.md` match the implementation.
