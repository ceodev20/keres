-- Durable close/finalization lifecycle for interactive cloud sessions.
-- Close no longer relies on a long Cloudflare waitUntil task: the close
-- timestamp lets the cron/heartbeat finalizer wait for the runner's saved
-- bundle acknowledgement, surface timeout failures, and retire machines.
alter table public.keres_cloud_sessions
  add column if not exists closed_at timestamptz;
