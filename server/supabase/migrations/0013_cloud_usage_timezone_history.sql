-- Cloud usage visibility, timezone schedules, and human-readable history.
-- Additive service-data columns only; no workspace data and no secrets.

alter table public.keres_entitlements
  add column if not exists addon_storage_quantity integer not null default 0
    check (addon_storage_quantity >= 0),
  add column if not exists cloud_period_start_ms bigint not null default 0;

alter table public.keres_cloud_schedules
  add column if not exists task_name text not null default '',
  add column if not exists schedule_label text not null default '',
  add column if not exists schedule_json jsonb,
  add column if not exists last_fired_at timestamptz,
  add column if not exists last_error text not null default '',
  add column if not exists missed_count integer not null default 0;

alter table public.keres_cloud_jobs
  add column if not exists task_name text not null default '',
  add column if not exists schedule_label text not null default '',
  add column if not exists not_before timestamptz,
  add column if not exists reserved_minutes integer not null default 0;

create index if not exists keres_cloud_jobs_stale_queued_idx
  on public.keres_cloud_jobs (state, not_before);

create index if not exists keres_cloud_sessions_expired_idx
  on public.keres_cloud_sessions (state, expires_at);

update public.keres_cloud_jobs
  set not_before = created_at
  where not_before is null;
