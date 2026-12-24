-- Interactive save progress and retry bookkeeping.
alter table public.keres_cloud_sessions
  add column if not exists save_progress text not null default '';

alter table public.keres_cloud_sessions
  add column if not exists save_progress_at timestamptz;

alter table public.keres_cloud_sessions
  add column if not exists save_retry_requested_at timestamptz;
