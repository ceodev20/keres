-- Cost-anchored credit ledger (Stage 32E, ADR-081).
--
-- Wallets belong to organizations; holds reserve credits before a run and
-- are settled into an append-only ledger. Raw usage stays in micro-USD;
-- credits are a display transform. No secrets, no tenant content.

create table if not exists public.keres_credit_wallets (
  org_id text primary key references public.keres_organizations (org_id) on delete cascade,
  balance_credits bigint not null default 0,
  reserved_credits bigint not null default 0,
  updated_at timestamptz not null default now()
);

create table if not exists public.keres_credit_holds (
  hold_id text primary key,
  org_id text not null references public.keres_organizations (org_id) on delete cascade,
  workspace_id text not null default '',
  run_id text not null,
  credits bigint not null default 0,
  status text not null default 'active' check (status in ('active', 'settled', 'released', 'expired')),
  created_at timestamptz not null default now(),
  expires_at timestamptz not null,
  closed_at timestamptz
);
create index if not exists keres_credit_holds_org_idx
  on public.keres_credit_holds (org_id, status, created_at desc);
create index if not exists keres_credit_holds_run_idx
  on public.keres_credit_holds (run_id);

create table if not exists public.keres_credit_ledger (
  entry_id text primary key,
  org_id text not null references public.keres_organizations (org_id) on delete cascade,
  workspace_id text not null default '',
  run_id text not null default '',
  kind text not null check (kind in ('topup', 'hold', 'release', 'debit', 'adjust')),
  credits bigint not null,
  breakdown jsonb not null default '{}'::jsonb,
  idempotency_key text not null unique,
  created_at timestamptz not null default now()
);
create index if not exists keres_credit_ledger_org_idx
  on public.keres_credit_ledger (org_id, created_at desc);
create index if not exists keres_credit_ledger_workspace_idx
  on public.keres_credit_ledger (workspace_id, created_at desc);

alter table public.keres_credit_wallets enable row level security;
alter table public.keres_credit_holds enable row level security;
alter table public.keres_credit_ledger enable row level security;
-- Worker service role only. Agencies see their own receipts through the API.
