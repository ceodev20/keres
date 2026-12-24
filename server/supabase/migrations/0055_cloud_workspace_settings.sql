create table if not exists public.keres_cloud_workspace_settings (
  account_id uuid not null,
  workspace_id text not null,
  max_job_minutes integer not null default 5 check (max_job_minutes between 1 and 30),
  browser_session_minutes integer not null default 30 check (browser_session_minutes between 5 and 240),
  default_profile_id text not null default '',
  updated_at timestamptz not null default now(),
  primary key (account_id, workspace_id)
);

alter table public.keres_cloud_workspace_settings enable row level security;
