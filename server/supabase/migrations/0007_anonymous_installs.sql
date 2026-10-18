-- Keres Backend Platform: migration 0007, anonymous installs.
--
-- Measures the free base the account system cannot see (ADR-042): Free
-- users never sign in, so the console would otherwise be blind to every
-- local-only install. One row per install, descriptors + counters only:
-- random install id, app version, platform, interface, day-level presence,
-- 2-letter country. No email, no identity, no content — anonymous by
-- construction. `account_id` links the row when the install later signs
-- in (the claim: the journey from anonymous to account stays visible).
-- Suspension here is what lets the operator disable a Free install that
-- has no account to suspend.
create table if not exists public.keres_installs (
  install_id text primary key,
  app_version text not null default '',
  platform text not null default '',
  client text not null default '',
  first_seen_ms bigint not null,
  last_seen_ms bigint not null,
  last_country text not null default '',
  account_id uuid references public.keres_accounts (id) on delete set null,
  suspended boolean not null default false,
  suspended_reason text not null default '',
  suspended_message text not null default '',
  suspended_at_ms bigint not null default 0
);
create index if not exists keres_installs_account_idx on public.keres_installs (account_id);
create index if not exists keres_installs_seen_idx on public.keres_installs (last_seen_ms desc);

alter table public.keres_installs enable row level security;

-- Reads stay Worker-only like every other service table: no select policy
-- (service role bypasses RLS; authenticated users get nothing here).

-- Claim link: which install a device row came from (set at registration).
alter table public.keres_devices
  add column if not exists install_id text not null default '';
