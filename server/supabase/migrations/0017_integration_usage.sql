-- ADR-072: managed integration usage ledger.
-- Free accounts are metered 10 executions per UTC calendar month; Pro is
-- unlimited. Reads are never metered. Service-role only (RLS, no policies).

create table if not exists public.keres_integration_usage (
  account_id uuid not null,
  month text not null,
  runs integer not null default 0 check (runs >= 0),
  updated_at timestamptz not null default now(),
  primary key (account_id, month)
);

alter table public.keres_integration_usage enable row level security;
