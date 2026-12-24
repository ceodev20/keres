-- A failed interactive attempt must not reserve a self-hosted machine. Keep
-- one live browser, but allow a fresh session after the runner reported a
-- failed boot.
drop index if exists public.keres_cloud_sessions_one_active_per_machine_uidx;

create unique index if not exists keres_cloud_sessions_one_active_per_machine_uidx
  on public.keres_cloud_sessions (machine_id)
  where state in ('pending', 'active')
    and machine_id is not null
    and phase <> 'failed';
