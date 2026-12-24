-- Only one live interactive browser session per machine. Self-hosted runners
-- serve one browser at a time; managed ephemeral machines are unique per run.
create unique index if not exists keres_cloud_sessions_one_active_per_machine_uidx
  on public.keres_cloud_sessions (machine_id)
  where state in ('pending', 'active') and machine_id is not null;
