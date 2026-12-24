-- Self-hosted (BYO) cloud browser streaming state.
--
-- BYO runners keep their browser stream on the user's own HTTPS endpoint
-- instead of a Fly app. The launch configuration is non-secret: the escrow
-- bundle key is unwrapped on demand when the runner claims the session and is
-- never persisted in the database.

alter table public.keres_cloud_machines
  add column if not exists public_base_url text not null default '';

alter table public.keres_cloud_sessions
  add column if not exists launch_config jsonb;

alter table public.keres_cloud_sessions
  add column if not exists runner_claimed_at timestamptz;

create index if not exists keres_cloud_sessions_pending_runner_idx
  on public.keres_cloud_sessions (machine_id, created_at)
  where state = 'pending';
