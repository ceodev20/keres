-- Keres Backend Platform (Stage 27): service-data schema, migration 0001.
--
-- Stores ONLY Keres service data (identity, devices, entitlements,
-- subscriptions, ids-only audit). It must NEVER gain workspace tables
-- (profiles, tasks, memory, cookies, files, backups). See STAGES.md v3.0
-- data-ownership rule and ADR-032.

create table if not exists public.keres_accounts (
  id uuid primary key default gen_random_uuid(),
  display_label text not null default 'Keres User',
  created_at_ms bigint not null default (extract(epoch from now()) * 1000)::bigint
);

create table if not exists public.keres_devices (
  device_id text primary key,
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  name text not null default '',
  platform text not null default '',
  registered_at_ms bigint not null,
  last_seen_ms bigint not null,
  revoked boolean not null default false
);
create index if not exists keres_devices_account_idx on public.keres_devices (account_id);

-- One row per account. plan_version is additive (a future Team tier adds
-- values, never reinterprets existing ones).
create table if not exists public.keres_entitlements (
  account_id uuid primary key references public.keres_accounts (id) on delete cascade,
  plan text not null default 'free' check (plan in ('free', 'pro')),
  plan_version integer not null default 1,
  profile_cap integer, -- NULL = unlimited (Pro)
  sync_enabled boolean not null default false,
  cli_enabled boolean not null default false,
  cloud_enabled boolean not null default false,
  updated_at_ms bigint not null
);

create table if not exists public.keres_subscriptions (
  account_id uuid primary key references public.keres_accounts (id) on delete cascade,
  status text not null default 'inactive'
    check (status in ('inactive', 'active', 'past_due', 'cancelled')),
  provider text not null default '',
  provider_ref text not null default '',
  updated_at_ms bigint not null
);

-- Identifiers only: never tokens, cookies, or workspace content.
create table if not exists public.keres_security_audit (
  id bigserial primary key,
  account_id uuid references public.keres_accounts (id) on delete cascade,
  event text not null,
  device_id text not null default '',
  at_ms bigint not null
);
create index if not exists keres_security_audit_account_idx
  on public.keres_security_audit (account_id);

-- Enforce the 5-device cap at the database layer (ADR-031 D4).
create or replace function public.keres_enforce_device_cap()
returns trigger
language plpgsql
as $$
declare
  active_count integer;
begin
  if new.revoked then
    return new;
  end if;
  select count(*) into active_count
    from public.keres_devices
    where account_id = new.account_id
      and revoked = false
      and device_id <> new.device_id;
  if active_count >= 5 then
    raise exception 'DEVICE_LIMIT_REACHED' using errcode = 'P0001';
  end if;
  return new;
end;
$$;

drop trigger if exists keres_devices_cap on public.keres_devices;
create trigger keres_devices_cap
  before insert or update on public.keres_devices
  for each row execute function public.keres_enforce_device_cap();

alter table public.keres_accounts enable row level security;
alter table public.keres_devices enable row level security;
alter table public.keres_entitlements enable row level security;
alter table public.keres_subscriptions enable row level security;
alter table public.keres_security_audit enable row level security;

-- Authenticated users read their own service rows. All writes go through the
-- Worker with the service role (never direct from clients).
drop policy if exists "own account read" on public.keres_accounts;
create policy "own account read" on public.keres_accounts
  for select using (auth.uid() = id);

drop policy if exists "own devices read" on public.keres_devices;
create policy "own devices read" on public.keres_devices
  for select using (auth.uid() = account_id);

drop policy if exists "own entitlement read" on public.keres_entitlements;
create policy "own entitlement read" on public.keres_entitlements
  for select using (auth.uid() = account_id);

drop policy if exists "own subscription read" on public.keres_subscriptions;
create policy "own subscription read" on public.keres_subscriptions
  for select using (auth.uid() = account_id);

drop policy if exists "own audit read" on public.keres_security_audit;
create policy "own audit read" on public.keres_security_audit
  for select using (auth.uid() = account_id);
