-- Always-On Watchers add-on and workspace runner flag (Stage 33).
--
-- A watch task cannot run on an ephemeral per-run machine. The workspace
-- runner may be kept awake by the monthly add-on (managed Fly) or by the
-- user's own VPS (BYO, included with Pro).

alter table public.keres_entitlements
  add column if not exists addon_always_on_active boolean not null default false,
  add column if not exists addon_always_on_period_end_ms bigint not null default 0;

alter table public.keres_cloud_machines
  add column if not exists always_on boolean not null default false;

create index if not exists keres_cloud_machines_always_on_idx
  on public.keres_cloud_machines (account_id, workspace_id, always_on)
  where always_on = true;
