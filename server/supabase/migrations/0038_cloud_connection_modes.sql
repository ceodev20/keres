-- Per-workspace connection choice and network billing.
-- Automatic uses the shared dynamic runner app. Fixed uses a per-workspace
-- Fly app with an app-scoped static egress pair.

alter table public.keres_cloud_machines
  add column if not exists connection_mode text not null default 'automatic',
  add column if not exists fixed_ip text not null default '',
  add column if not exists workspace_app_name text not null default '',
  add column if not exists network_billed_at_ms bigint not null default 0;

alter table public.keres_cloud_machines
  drop constraint if exists keres_cloud_machines_connection_mode_check;
alter table public.keres_cloud_machines
  add constraint keres_cloud_machines_connection_mode_check
  check (connection_mode in ('automatic', 'fixed'));

create index if not exists keres_cloud_machines_connection_idx
  on public.keres_cloud_machines (account_id, workspace_id, connection_mode);

create table if not exists public.keres_cloud_network_usage (
  id text primary key,
  account_id text not null,
  org_id text not null default '',
  workspace_id text not null default '',
  app_name text not null,
  region text not null,
  kind text not null check (kind in ('fixed_ip', 'data')),
  bytes bigint not null default 0,
  hours numeric not null default 0,
  provider_cost_micros bigint not null default 0,
  credits integer not null default 0,
  period_start timestamptz not null,
  period_end timestamptz not null,
  created_at timestamptz not null default now()
);

create index if not exists keres_cloud_network_usage_app_idx
  on public.keres_cloud_network_usage (account_id, app_name, kind, created_at desc);
