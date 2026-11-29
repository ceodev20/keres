-- Keres Remote (PWA) passkey sessions, run-scoped alerts, Web Push, and
-- mobile schedule metadata. Service data only: no profile contents, cookies,
-- task prompts, outputs, or credentials.

alter table public.keres_cloud_schedules
  add column if not exists alert_policy jsonb not null
    default '{"events":["failed","missed","needs_login","recovered"],"destinations":["keres_remote"],"auto_archive":"next_run"}'::jsonb;

create table if not exists public.keres_pwa_passkeys (
  account_id uuid primary key references public.keres_accounts (id) on delete cascade,
  version integer not null default 1,
  salt_b64 text not null,
  hash_b64 text not null,
  iterations integer not null default 600000,
  failed_attempts integer not null default 0,
  locked_until timestamptz,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  last_used_at timestamptz
);

create table if not exists public.keres_pwa_sessions (
  session_id text primary key,
  session_hash text not null unique,
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  device_id text not null default '',
  device_name text not null default '',
  platform text not null default '',
  browser text not null default '',
  country text not null default '',
  passkey_version integer not null default 1,
  created_at timestamptz not null default now(),
  last_seen_at timestamptz not null default now(),
  expires_at timestamptz not null,
  absolute_expires_at timestamptz not null,
  revoked_at timestamptz
);
create index if not exists keres_pwa_sessions_account_idx
  on public.keres_pwa_sessions (account_id, last_seen_at desc);
create index if not exists keres_pwa_sessions_expiry_idx
  on public.keres_pwa_sessions (expires_at, revoked_at);

create table if not exists public.keres_pwa_alerts (
  id text primary key,
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  kind text not null,
  severity text not null default 'error'
    check (severity in ('info', 'success', 'warning', 'error', 'critical')),
  state text not null default 'open'
    check (state in ('open', 'acknowledged', 'resolved', 'superseded', 'expired')),
  schedule_id text not null default '',
  task_id text not null default '',
  task_name text not null default '',
  run_id text not null default '',
  run_number integer not null default 0,
  title text not null default '',
  body text not null default '',
  deep_link text not null default '',
  error_code text not null default '',
  dedupe_key text not null,
  occurrences integer not null default 1,
  created_at timestamptz not null default now(),
  last_seen_at timestamptz not null default now(),
  acknowledged_at timestamptz,
  resolved_at timestamptz,
  superseded_at timestamptz,
  unique (account_id, dedupe_key)
);
create index if not exists keres_pwa_alerts_scope_idx
  on public.keres_pwa_alerts (account_id, schedule_id, state, created_at desc);
create index if not exists keres_pwa_alerts_feed_idx
  on public.keres_pwa_alerts (account_id, state, created_at desc);

create table if not exists public.keres_pwa_push_subscriptions (
  id text primary key,
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  session_id text not null default '',
  endpoint text not null unique,
  p256dh text not null,
  auth text not null,
  user_agent text not null default '',
  country text not null default '',
  created_at timestamptz not null default now(),
  last_seen_at timestamptz not null default now(),
  revoked_at timestamptz
);
create index if not exists keres_pwa_push_account_idx
  on public.keres_pwa_push_subscriptions (account_id, revoked_at);

create table if not exists public.keres_pwa_broadcast_reads (
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  broadcast_id text not null,
  read_at timestamptz not null default now(),
  primary key (account_id, broadcast_id)
);

create table if not exists public.keres_pwa_notification_preferences (
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  category text not null,
  enabled boolean not null default true,
  updated_at timestamptz not null default now(),
  primary key (account_id, category)
);

create table if not exists public.keres_cloud_task_catalog (
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  profile_group_id text not null,
  task_id text not null,
  task_name text not null default '',
  updated_at timestamptz not null default now(),
  primary key (account_id, task_id)
);
create index if not exists keres_cloud_task_catalog_group_idx
  on public.keres_cloud_task_catalog (account_id, profile_group_id);

alter table public.keres_pwa_passkeys enable row level security;
alter table public.keres_pwa_sessions enable row level security;
alter table public.keres_pwa_alerts enable row level security;
alter table public.keres_pwa_push_subscriptions enable row level security;
alter table public.keres_pwa_broadcast_reads enable row level security;
alter table public.keres_pwa_notification_preferences enable row level security;
alter table public.keres_cloud_task_catalog enable row level security;

-- The Worker is the only reader/writer (service role). No anon policies.
