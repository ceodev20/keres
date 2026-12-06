-- Provider-neutral billing core (Stage 33A).
--
-- Keres owns plans, workspace caps, credit lots, and idempotency. The
-- payment provider is a checkout/webhook adapter only. No provider secret,
-- card, tax, or invoice data is stored here.

create table if not exists public.keres_billing_accounts (
  account_id uuid primary key references public.keres_accounts (id) on delete cascade,
  provider text not null default '',
  external_customer_id text not null default '',
  external_license_id text not null default '',
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

create table if not exists public.keres_billing_products (
  internal_sku text primary key,
  kind text not null check (kind in ('plan', 'pack')),
  name text not null,
  price_cents integer not null default 0 check (price_cents >= 0),
  currency text not null default 'usd',
  credits integer not null default 0 check (credits >= 0),
  period text not null default 'month' check (period in ('month', 'year', 'none')),
  workspace_limit integer not null default 1 check (workspace_limit >= 1),
  provider text not null default '',
  provider_product_id text not null default '',
  provider_plan_id text not null default '',
  active boolean not null default true,
  updated_at timestamptz not null default now()
);

create table if not exists public.keres_org_billing (
  org_id text primary key references public.keres_organizations (org_id) on delete cascade,
  plan_sku text not null default 'plan_free',
  provider text not null default '',
  external_customer_id text not null default '',
  external_subscription_id text not null default '',
  status text not null default 'inactive'
    check (status in ('inactive', 'active', 'past_due', 'cancelled', 'paused')),
  period_start_ms bigint not null default 0,
  period_end_ms bigint not null default 0,
  workspace_limit integer not null default 1 check (workspace_limit >= 1),
  updated_at timestamptz not null default now()
);

create table if not exists public.keres_processed_webhooks (
  id text primary key,
  provider text not null,
  event_id text not null,
  event_type text not null default '',
  received_at timestamptz not null default now(),
  result text not null default 'processed',
  unique (provider, event_id)
);
create index if not exists keres_processed_webhooks_provider_idx
  on public.keres_processed_webhooks (provider, received_at desc);

create table if not exists public.keres_credit_lots (
  lot_id text primary key,
  org_id text not null references public.keres_organizations (org_id) on delete cascade,
  source_kind text not null check (source_kind in ('plan', 'pack', 'trial', 'admin', 'legacy')),
  source_ref text not null default '',
  credits_total bigint not null default 0 check (credits_total >= 0),
  credits_remaining bigint not null default 0 check (credits_remaining >= 0),
  expires_at_ms bigint not null default 0,
  created_at_ms bigint not null,
  revoked_at_ms bigint not null default 0,
  unique (source_kind, source_ref)
);
create index if not exists keres_credit_lots_org_idx
  on public.keres_credit_lots (org_id, expires_at_ms, created_at_ms);

alter table public.keres_credit_holds
  add column if not exists allocation jsonb not null default '{}'::jsonb;
alter table public.keres_credit_ledger
  add column if not exists lot_id text not null default '',
  add column if not exists provider_ref text not null default '',
  add column if not exists balance_after bigint not null default 0;

alter table public.keres_billing_accounts enable row level security;
alter table public.keres_billing_products enable row level security;
alter table public.keres_org_billing enable row level security;
alter table public.keres_processed_webhooks enable row level security;
alter table public.keres_credit_lots enable row level security;
-- Worker service role only.

insert into public.keres_billing_products
  (internal_sku, kind, name, price_cents, currency, credits, period, workspace_limit)
values
  ('plan_free',   'plan', 'Free',        0,    'usd', 0,       'month', 1),
  ('plan_pro',    'plan', 'Pro',         2900, 'usd', 10000,   'month', 5),
  ('plan_agency', 'plan', 'Agency',      14900,'usd', 50000,   'month', 20),
  ('pack_10k',    'pack', '10,000 credits', 1000, 'usd', 10000, 'none', 1),
  ('pack_60k',    'pack', '60,000 credits', 5000, 'usd', 60000, 'none', 1),
  ('pack_150k',   'pack', '150,000 credits',10000,'usd', 150000,'none', 1)
on conflict (internal_sku) do update set
  name = excluded.name,
  price_cents = excluded.price_cents,
  credits = excluded.credits,
  period = excluded.period,
  workspace_limit = excluded.workspace_limit;
