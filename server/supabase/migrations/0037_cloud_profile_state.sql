-- Cloud profile state propagation.
--
-- Bundles may originate from the desktop (local upload) or from a cloud run
-- (interactive browser / task). The source and base bundle let the control
-- plane reject stale uploads instead of silently discarding newer cookies.
alter table public.keres_cloud_bundles
  add column if not exists source text not null default 'desktop'
    check (source in ('desktop', 'cloud'));

alter table public.keres_cloud_bundles
  add column if not exists base_bundle_id text not null default '';

alter table public.keres_cloud_sessions
  add column if not exists state_bundle_id text not null default '';

alter table public.keres_cloud_sessions
  add column if not exists state_synced_at timestamptz;

create index if not exists keres_cloud_bundles_profile_latest_idx
  on public.keres_cloud_bundles (account_id, profile_group_id, workspace_id, created_at desc);
