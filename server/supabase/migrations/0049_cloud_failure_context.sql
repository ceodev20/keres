-- Failure recovery context for task remediation UI (screenshot/URL/profile).
alter table public.keres_cloud_jobs
  add column if not exists failure_context jsonb;
