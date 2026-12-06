-- Operator-managed runtime configuration (Stage 34).
--
-- Secrets are encrypted in the Worker with KERES_VAULT_KEY and stored as
-- ciphertext. The vault never stores bootstrap credentials the Worker needs to
-- reach Supabase or authenticate the operator (SUPABASE_*, ADMIN_API_KEY,
-- KERES_VAULT_KEY, PWA_SESSION_KEY, CLOUD_ESCROW_KEY).

create table if not exists public.keres_runtime_settings (
  setting_key text primary key,
  value jsonb not null default '{}'::jsonb,
  updated_at_ms bigint not null default 0,
  updated_by text not null default 'operator'
);

create table if not exists public.keres_secret_vault (
  key_id text primary key,
  environment text not null default 'production'
    check (environment in ('staging', 'production')),
  provider text not null default '',
  label text not null default '',
  ciphertext text not null,
  iv text not null,
  tag text not null,
  version integer not null default 1,
  hint text not null default '',
  status text not null default 'active' check (status in ('active', 'disabled')),
  last_rotated_ms bigint not null default 0,
  last_tested_ms bigint not null default 0,
  last_test_status text not null default '',
  expires_at_ms bigint not null default 0,
  updated_by text not null default 'operator'
);
create index if not exists keres_secret_vault_env_idx
  on public.keres_secret_vault (environment, provider, status);

create table if not exists public.keres_ai_providers (
  provider_id text primary key,
  label text not null,
  kind text not null default 'openai_compatible',
  base_url text not null,
  model text not null default '',
  api_key_ref text not null default '',
  enabled boolean not null default true,
  priority integer not null default 100,
  supports_zdr boolean not null default false,
  timeout_ms integer not null default 60000,
  extra jsonb not null default '{}'::jsonb,
  last_test_ms bigint not null default 0,
  last_test_status text not null default '',
  updated_at_ms bigint not null default 0
);
create index if not exists keres_ai_providers_order_idx
  on public.keres_ai_providers (enabled, priority);

create table if not exists public.keres_admin_audit (
  event_id text primary key,
  account_id text not null default '',
  org_id text not null default '',
  workspace_id text not null default '',
  actor text not null default 'operator',
  action text not null,
  target text not null default '',
  detail jsonb not null default '{}'::jsonb,
  at_ms bigint not null
);
create index if not exists keres_admin_audit_time_idx
  on public.keres_admin_audit (at_ms desc);
create index if not exists keres_admin_audit_action_idx
  on public.keres_admin_audit (action, at_ms desc);

alter table public.keres_runtime_settings enable row level security;
alter table public.keres_secret_vault enable row level security;
alter table public.keres_ai_providers enable row level security;
alter table public.keres_admin_audit enable row level security;
-- Worker service role only.

insert into public.keres_ai_providers
  (provider_id, label, kind, base_url, model, api_key_ref, enabled, priority, supports_zdr)
values
  ('deepseek', 'Official DeepSeek', 'openai_compatible', 'https://api.deepseek.com',
   'deepseek-v4.1-flash', 'DEEPSEEK_API_KEY', true, 10, false),
  ('openrouter', 'OpenRouter', 'openai_compatible', 'https://openrouter.ai/api/v1',
   'deepseek/deepseek-chat', 'OPENROUTER_API_KEY', true, 20, true)
on conflict (provider_id) do nothing;
