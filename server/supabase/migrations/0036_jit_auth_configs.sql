-- JIT Composio auth-config cache.
--
-- Auth configs are project-level. The first connect for a toolkit may create
-- one; later connects must reuse it instead of racing a duplicate create.
-- No credentials, tokens, or provider secrets live in this table.

create table if not exists public.keres_connector_auth_configs (
  id text primary key,
  environment text not null default 'production',
  toolkit text not null,
  auth_scheme text not null default '',
  provider text not null default 'composio',
  composio_auth_config_id text not null,
  name text not null default '',
  managed boolean not null default true,
  status text not null default 'ENABLED',
  created_at timestamptz not null default now(),
  last_used_at timestamptz not null default now(),
  unique (environment, toolkit, auth_scheme)
);

create index if not exists keres_connector_auth_configs_toolkit_idx
  on public.keres_connector_auth_configs (environment, toolkit, last_used_at desc);

alter table public.keres_connector_auth_configs enable row level security;
-- Worker service role only.
