-- Event/webhook triggers (Trigger System v1).
-- Control-plane tables for provider trigger instances, inbound events, and
-- runner-only job inputs. All access is service-role only.

create table if not exists public.keres_task_triggers (
  trigger_id text primary key,
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  org_id text not null default '',
  workspace_id text not null,
  task_id text not null,
  task_name text not null default '',
  profile_group_id text not null default '',
  name text not null default '',
  kind text not null check (kind in ('app_event', 'webhook')),
  provider text not null check (provider in ('composio', 'custom')),
  enabled boolean not null default false,
  state text not null default 'draft' check (state in ('draft', 'active', 'paused', 'error')),
  provider_trigger_id text not null default '',
  provider_slug text not null default '',
  provider_event_name text not null default '',
  connected_account_id text not null default '',
  config jsonb not null default '{}'::jsonb,
  public_id text not null default '',
  public_token_hash text not null default '',
  signing_secret_cipher text not null default '',
  sample_fields jsonb not null default '[]'::jsonb,
  sample_payload jsonb,
  sample_at_ms bigint not null default 0,
  overlap_policy text not null default 'queue' check (overlap_policy in ('queue', 'skip')),
  cooldown_seconds integer not null default 0 check (cooldown_seconds between 0 and 86400),
  max_pending integer not null default 10 check (max_pending between 1 and 100),
  last_event_at_ms bigint not null default 0,
  last_error text not null default '',
  created_at_ms bigint not null,
  updated_at_ms bigint not null
);

create unique index if not exists keres_task_triggers_provider_uidx
  on public.keres_task_triggers (provider, provider_trigger_id)
  where provider_trigger_id <> '';

create unique index if not exists keres_task_triggers_public_uidx
  on public.keres_task_triggers (public_token_hash)
  where public_token_hash <> '';

create index if not exists keres_task_triggers_account_idx
  on public.keres_task_triggers (account_id, workspace_id, task_id);

alter table public.keres_task_triggers enable row level security;

create table if not exists public.keres_trigger_events (
  event_id text primary key,
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  org_id text not null default '',
  workspace_id text not null default '',
  trigger_id text not null references public.keres_task_triggers (trigger_id) on delete cascade,
  provider text not null,
  provider_event_id text not null default '',
  event_type text not null default '',
  idempotency_key text not null default '',
  status text not null check (status in ('sample', 'queued', 'duplicate', 'ignored', 'skipped', 'failed')),
  payload jsonb,
  variables jsonb not null default '{}'::jsonb,
  job_id text not null default '',
  summary text not null default '',
  received_at_ms bigint not null,
  created_at_ms bigint not null
);

create unique index if not exists keres_trigger_events_provider_uidx
  on public.keres_trigger_events (provider, provider_event_id)
  where provider_event_id <> '';

create unique index if not exists keres_trigger_events_trigger_idem_uidx
  on public.keres_trigger_events (trigger_id, idempotency_key)
  where idempotency_key <> '';

create index if not exists keres_trigger_events_trigger_idx
  on public.keres_trigger_events (trigger_id, created_at_ms desc);

create index if not exists keres_trigger_events_account_idx
  on public.keres_trigger_events (account_id, created_at_ms desc);

alter table public.keres_trigger_events enable row level security;

alter table public.keres_cloud_jobs
  add column if not exists trigger_id text not null default '',
  add column if not exists trigger_event_id text not null default '',
  add column if not exists trigger_vars jsonb not null default '{}'::jsonb;

alter table public.keres_cloud_jobs drop constraint if exists keres_cloud_jobs_kind_check;
alter table public.keres_cloud_jobs
  add constraint keres_cloud_jobs_kind_check
  check (kind in ('scheduled', 'manual', 'interactive', 'event'));
