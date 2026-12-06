-- Workspace identity for cloud control-plane rows (Stage 32B).
--
-- Every cloud resource belongs to exactly one workspace. Existing rows are
-- backfilled to the account's personal workspace, preserving current
-- behavior while enabling agency/client isolation for new resources.

alter table public.keres_cloud_machines
  add column if not exists org_id text not null default '',
  add column if not exists workspace_id text not null default '';
alter table public.keres_cloud_schedules
  add column if not exists org_id text not null default '',
  add column if not exists workspace_id text not null default '';
alter table public.keres_cloud_jobs
  add column if not exists org_id text not null default '',
  add column if not exists workspace_id text not null default '';
alter table public.keres_cloud_usage
  add column if not exists org_id text not null default '',
  add column if not exists workspace_id text not null default '';
alter table public.keres_cloud_bundles
  add column if not exists org_id text not null default '',
  add column if not exists workspace_id text not null default '';
alter table public.keres_cloud_sessions
  add column if not exists org_id text not null default '',
  add column if not exists workspace_id text not null default '';
alter table public.keres_cloud_profile_catalog
  add column if not exists org_id text not null default '',
  add column if not exists workspace_id text not null default '';
alter table public.keres_cloud_task_catalog
  add column if not exists org_id text not null default '',
  add column if not exists workspace_id text not null default '';

update public.keres_cloud_machines
  set org_id = 'org_personal_' || replace(account_id::text, '-', ''),
      workspace_id = 'ws_personal_' || replace(account_id::text, '-', '')
  where workspace_id = '';

update public.keres_cloud_schedules
  set org_id = 'org_personal_' || replace(account_id::text, '-', ''),
      workspace_id = 'ws_personal_' || replace(account_id::text, '-', '')
  where workspace_id = '';

update public.keres_cloud_jobs
  set org_id = 'org_personal_' || replace(account_id::text, '-', ''),
      workspace_id = 'ws_personal_' || replace(account_id::text, '-', '')
  where workspace_id = '';

update public.keres_cloud_usage
  set org_id = 'org_personal_' || replace(account_id::text, '-', ''),
      workspace_id = 'ws_personal_' || replace(account_id::text, '-', '')
  where workspace_id = '';

update public.keres_cloud_bundles
  set org_id = 'org_personal_' || replace(account_id::text, '-', ''),
      workspace_id = 'ws_personal_' || replace(account_id::text, '-', '')
  where workspace_id = '';

update public.keres_cloud_sessions
  set org_id = 'org_personal_' || replace(account_id::text, '-', ''),
      workspace_id = 'ws_personal_' || replace(account_id::text, '-', '')
  where workspace_id = '';

update public.keres_cloud_profile_catalog
  set org_id = 'org_personal_' || replace(account_id::text, '-', ''),
      workspace_id = 'ws_personal_' || replace(account_id::text, '-', '')
  where workspace_id = '';

update public.keres_cloud_task_catalog
  set org_id = 'org_personal_' || replace(account_id::text, '-', ''),
      workspace_id = 'ws_personal_' || replace(account_id::text, '-', '')
  where workspace_id = '';

create index if not exists keres_cloud_machines_workspace_idx
  on public.keres_cloud_machines (workspace_id, state);
create index if not exists keres_cloud_schedules_workspace_idx
  on public.keres_cloud_schedules (workspace_id, state, wake_at);
create index if not exists keres_cloud_jobs_workspace_idx
  on public.keres_cloud_jobs (workspace_id, state, created_at);
create index if not exists keres_cloud_usage_workspace_idx
  on public.keres_cloud_usage (workspace_id, started_at);
create index if not exists keres_cloud_bundles_workspace_idx
  on public.keres_cloud_bundles (workspace_id, profile_group_id);
create index if not exists keres_cloud_sessions_workspace_idx
  on public.keres_cloud_sessions (workspace_id, state);

create unique index if not exists keres_cloud_machines_workspace_group_uidx
  on public.keres_cloud_machines (workspace_id, profile_group_id)
  where workspace_id <> '';
create unique index if not exists keres_cloud_jobs_workspace_occurrence_uidx
  on public.keres_cloud_jobs (workspace_id, occurrence_id)
  where workspace_id <> '';
