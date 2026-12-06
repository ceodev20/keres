-- PWA alerts are workspace-scoped. Existing alerts inherit the workspace of
-- their cloud schedule; anything without a schedule falls back to the
-- account's personal workspace.

alter table public.keres_pwa_alerts
  add column if not exists workspace_id text not null default '';

update public.keres_pwa_alerts a
  set workspace_id = s.workspace_id
  from public.keres_cloud_schedules s
  where a.schedule_id = s.schedule_id
    and a.workspace_id = '';

update public.keres_pwa_alerts a
  set workspace_id = 'ws_personal_' || replace(a.account_id::text, '-', '')
  where a.workspace_id = '';

create index if not exists keres_pwa_alerts_workspace_feed_idx
  on public.keres_pwa_alerts (account_id, workspace_id, state, created_at desc);
