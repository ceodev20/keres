-- Durable cloud job progress. The runner sends progress phases with its
-- heartbeat; store the latest phase so reopening the UI still shows what a
-- long-running job is doing (instead of only the generic running state).
alter table public.keres_cloud_jobs
  add column if not exists progress_phase text not null default '';

alter table public.keres_cloud_jobs
  add column if not exists progress_updated_at timestamptz;
