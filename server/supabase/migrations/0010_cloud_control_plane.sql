-- Keres Cloud control plane (Stage 31A, ADR-060/061), migration 0010.
--
-- Service data only: machine/job identifiers, timestamps, usage, hashed
-- tokens, and encrypted bundle references. The bytes of a profile bundle live
-- in R2 (encrypted client-side); this schema never stores cookies, passwords,
-- task outputs, or plaintext key material.

create table if not exists public.keres_cloud_machines (
  machine_id text primary key,
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  provider text not null default 'fly',
  provider_machine_id text not null,
  volume_id text not null default '',
  profile_group_id text not null,
  region text not null default 'fra',
  size text not null default 'standard',
  key_mode text not null default 'device' check (key_mode in ('device', 'escrow')),
  state text not null default 'stopped'
    check (state in ('stopped', 'waking', 'running', 'idle', 'stopping', 'error')),
  image_version text not null default '',
  token_hash text not null default '',
  token_expires_at timestamptz not null default now(),
  last_wake_at timestamptz not null default now(),
  last_sleep_at timestamptz not null default now(),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  unique (account_id, profile_group_id)
);
create index if not exists keres_cloud_machines_account_idx
  on public.keres_cloud_machines (account_id);
create index if not exists keres_cloud_machines_token_idx
  on public.keres_cloud_machines (token_hash);

create table if not exists public.keres_cloud_schedules (
  schedule_id text primary key,
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  machine_id text not null references public.keres_cloud_machines (machine_id) on delete cascade,
  task_id text not null,
  profile_group_id text not null,
  recurrence text not null default 'daily',
  period_ms bigint not null default 0,
  run_at timestamptz not null,
  wake_at timestamptz not null,
  end_at timestamptz,
  timezone text not null default 'UTC',
  missed_policy text not null default 'skip'
    check (missed_policy in ('skip', 'run_on_recovery')),
  state text not null default 'queued'
    check (state in ('queued', 'fired', 'expired', 'paused')),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
create index if not exists keres_cloud_schedules_due_idx
  on public.keres_cloud_schedules (state, wake_at);

create table if not exists public.keres_cloud_jobs (
  job_id text primary key,
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  machine_id text not null references public.keres_cloud_machines (machine_id) on delete cascade,
  task_id text not null,
  occurrence_id text not null,
  kind text not null default 'scheduled'
    check (kind in ('scheduled', 'manual', 'interactive')),
  state text not null default 'queued'
    check (state in ('queued', 'waking', 'claimed', 'running', 'completed',
                     'failed', 'needs_login', 'needs_unlock', 'cancelled', 'missed')),
  bundle_id text,
  job_token_hash text not null default '',
  deadline timestamptz not null,
  lease_expires_at timestamptz not null default now(),
  created_at timestamptz not null default now(),
  started_at timestamptz,
  finished_at timestamptz,
  error_code text,
  summary text not null default '',
  unique (account_id, occurrence_id)
);
create index if not exists keres_cloud_jobs_machine_state_idx
  on public.keres_cloud_jobs (machine_id, state, created_at);
create index if not exists keres_cloud_jobs_lease_idx
  on public.keres_cloud_jobs (state, lease_expires_at);

create table if not exists public.keres_cloud_usage (
  id text primary key,
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  machine_id text not null,
  job_id text not null,
  started_at timestamptz not null,
  ended_at timestamptz not null,
  seconds integer not null default 0
);
create index if not exists keres_cloud_usage_account_idx
  on public.keres_cloud_usage (account_id, started_at);

create table if not exists public.keres_cloud_bundles (
  bundle_id text primary key,
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  profile_group_id text not null,
  revision integer not null default 0,
  sha256 text not null default '',
  bytes bigint not null default 0,
  object_key text not null default '',
  key_envelope jsonb not null,
  created_at timestamptz not null default now(),
  revoked_at timestamptz
);
create index if not exists keres_cloud_bundles_account_idx
  on public.keres_cloud_bundles (account_id, profile_group_id);

create table if not exists public.keres_cloud_sessions (
  session_id text primary key,
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  machine_id text not null references public.keres_cloud_machines (machine_id) on delete cascade,
  token_hash text not null,
  purpose text not null default 'remote_login',
  state text not null default 'pending'
    check (state in ('pending', 'active', 'closed', 'expired')),
  expires_at timestamptz not null,
  created_at timestamptz not null default now()
);
create index if not exists keres_cloud_sessions_expiry_idx
  on public.keres_cloud_sessions (state, expires_at);

-- Atomic claim: two cron ticks or two provider callbacks must never hand the
-- same job to two runners.
create or replace function public.keres_claim_cloud_job(
  p_machine_id text,
  p_now timestamptz,
  p_lease_ms integer
)
returns setof public.keres_cloud_jobs
language plpgsql
security definer
as $$
declare
  claimed public.keres_cloud_jobs;
begin
  select * into claimed
    from public.keres_cloud_jobs
   where machine_id = p_machine_id
     and state = 'queued'
   order by created_at asc
   limit 1
   for update skip locked;

  if not found then
    return;
  end if;

  update public.keres_cloud_jobs
     set state = 'claimed',
         started_at = p_now,
         lease_expires_at = p_now + make_interval(secs => p_lease_ms / 1000.0)
   where job_id = claimed.job_id
   returning * into claimed;

  return next claimed;
end;
$$;

alter table public.keres_cloud_machines enable row level security;
alter table public.keres_cloud_schedules enable row level security;
alter table public.keres_cloud_jobs enable row level security;
alter table public.keres_cloud_usage enable row level security;
alter table public.keres_cloud_bundles enable row level security;
alter table public.keres_cloud_sessions enable row level security;

-- Clients never read cloud control rows directly; the Worker (service role)
-- is the only writer and the only reader of machine/job metadata.
drop policy if exists "own cloud machines read" on public.keres_cloud_machines;
create policy "own cloud machines read" on public.keres_cloud_machines
  for select using (auth.uid() = account_id);

drop policy if exists "own cloud jobs read" on public.keres_cloud_jobs;
create policy "own cloud jobs read" on public.keres_cloud_jobs
  for select using (auth.uid() = account_id);

drop policy if exists "own cloud usage read" on public.keres_cloud_usage;
create policy "own cloud usage read" on public.keres_cloud_usage
  for select using (auth.uid() = account_id);

drop policy if exists "own cloud bundles read" on public.keres_cloud_bundles;
create policy "own cloud bundles read" on public.keres_cloud_bundles
  for select using (auth.uid() = account_id);
