-- Explicit profile-state save lifecycle for interactive cloud sessions.
-- The runner now acknowledges saved or failed state exports before an
-- ephemeral machine is retired, so the UI can show honest save progress.
alter table public.keres_cloud_sessions
  add column if not exists state_status text not null default 'none';

alter table public.keres_cloud_sessions
  add column if not exists state_error text not null default '';

alter table public.keres_cloud_sessions
  add column if not exists state_saved_at timestamptz;
