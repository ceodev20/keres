alter table public.keres_cloud_bundles
  add column if not exists bundle_scope text not null default 'workspace';

alter table public.keres_cloud_bundles
  drop constraint if exists keres_cloud_bundles_bundle_scope_check;

alter table public.keres_cloud_bundles
  add constraint keres_cloud_bundles_bundle_scope_check
  check (bundle_scope in ('workspace', 'profile'));

update public.keres_cloud_bundles
set bundle_scope = 'profile'
where source = 'cloud' and bundle_scope = 'workspace';

create index if not exists keres_cloud_bundles_scope_latest_idx
  on public.keres_cloud_bundles (
    account_id,
    profile_group_id,
    workspace_id,
    bundle_scope,
    created_at desc
  )
  where revoked_at is null;
