-- Pricing v2: Free / Plus / Pro, restricted Free-AI lots, service-aware
-- ledger columns, and an append-only billing event ledger.
--
-- Development reset: it is safe to truncate credit/billing test tables and
-- create fresh accounts after this migration. Never run a destructive reset
-- in production.

-- ---------------------------------------------------------------------------
-- Catalog
-- ---------------------------------------------------------------------------
alter table public.keres_billing_products
  add column if not exists always_on_included integer not null default 0;

alter table public.keres_billing_products
  drop constraint if exists keres_billing_products_kind_check;
alter table public.keres_billing_products
  add constraint keres_billing_products_kind_check
  check (kind in ('plan', 'pack', 'addon'));

alter table public.keres_billing_products
  drop constraint if exists keres_billing_products_workspace_limit_check;
alter table public.keres_billing_products
  add constraint keres_billing_products_workspace_limit_check
  check (workspace_limit >= -1);

alter table public.keres_org_billing
  drop constraint if exists keres_org_billing_workspace_limit_check;
alter table public.keres_org_billing
  add constraint keres_org_billing_workspace_limit_check
  check (workspace_limit >= -1);

delete from public.keres_billing_products where internal_sku = 'plan_agency';
insert into public.keres_billing_products
  (internal_sku, kind, name, price_cents, currency, credits, period, workspace_limit, always_on_included)
values
  ('plan_free', 'plan', 'Free', 0, 'usd', 0, 'month', 1, 0),
  ('plan_plus', 'plan', 'Plus', 1900, 'usd', 10000, 'month', 5, 0),
  ('plan_pro', 'plan', 'Pro', 4900, 'usd', 50000, 'month', -1, 1),
  ('addon_always_on', 'addon', 'Always-On Workspace', 1900, 'usd', 0, 'month', 1, 1)
on conflict (internal_sku) do update set
  kind = excluded.kind,
  name = excluded.name,
  price_cents = excluded.price_cents,
  currency = excluded.currency,
  credits = excluded.credits,
  period = excluded.period,
  workspace_limit = excluded.workspace_limit,
  always_on_included = excluded.always_on_included,
  active = true,
  updated_at = now();

-- ---------------------------------------------------------------------------
-- Entitlements: counted Always-On slots
-- ---------------------------------------------------------------------------
alter table public.keres_entitlements
  add column if not exists addon_always_on_quantity integer not null default 0;
alter table public.keres_entitlements
  add column if not exists always_on_included integer not null default 0;
alter table public.keres_entitlements
  add column if not exists always_on_slots integer not null default 0;

alter table public.keres_entitlements
  drop constraint if exists keres_entitlements_plan_check;
alter table public.keres_entitlements
  add constraint keres_entitlements_plan_check check (plan in ('free', 'plus', 'pro'));

-- ---------------------------------------------------------------------------
-- Credit lots: Free-AI restriction
-- ---------------------------------------------------------------------------
alter table public.keres_credit_lots
  add column if not exists restricted_to text not null default '';

alter table public.keres_credit_lots
  drop constraint if exists keres_credit_lots_source_kind_check;
alter table public.keres_credit_lots
  add constraint keres_credit_lots_source_kind_check
  check (source_kind in ('plan', 'pack', 'trial', 'admin', 'legacy', 'refund', 'free_ai'));

-- ---------------------------------------------------------------------------
-- Ledger: service-aware, balance snapshots
-- ---------------------------------------------------------------------------
alter table public.keres_credit_ledger
  add column if not exists scope text not null default 'paid',
  add column if not exists service text not null default '',
  add column if not exists unit text not null default '',
  add column if not exists quantity numeric not null default 0,
  add column if not exists rate text not null default '',
  add column if not exists balance_before bigint not null default 0,
  add column if not exists reserved_before bigint not null default 0,
  add column if not exists billing_mode text not null default 'managed';

-- ---------------------------------------------------------------------------
-- Free-AI grants: one per account + install + month
-- ---------------------------------------------------------------------------
create table if not exists public.keres_free_ai_grants (
  grant_id text primary key,
  org_id text not null references public.keres_organizations (org_id) on delete cascade,
  account_id text not null,
  install_id text not null,
  month text not null,
  lot_id text not null default '',
  credits_limit bigint not null default 0 check (credits_limit >= 0),
  claimed_at_ms bigint not null,
  unique (account_id, month),
  unique (install_id, month)
);
create index if not exists keres_free_ai_grants_org_idx
  on public.keres_free_ai_grants (org_id, month);

-- ---------------------------------------------------------------------------
-- Billing events: append-only plan/add-on history
-- ---------------------------------------------------------------------------
create table if not exists public.keres_billing_events (
  event_id text primary key,
  org_id text not null references public.keres_organizations (org_id) on delete cascade,
  account_id text not null default '',
  provider text not null default '',
  provider_ref text not null default '',
  event_type text not null,
  plan_sku text not null default '',
  addon_sku text not null default '',
  quantity integer not null default 0,
  previous_plan_sku text not null default '',
  previous_quantity integer not null default 0,
  period_start_ms bigint not null default 0,
  period_end_ms bigint not null default 0,
  status text not null default '',
  credits_granted bigint not null default 0,
  credits_revoked bigint not null default 0,
  reason text not null default '',
  actor text not null default 'system',
  created_at_ms bigint not null
);
create index if not exists keres_billing_events_org_idx
  on public.keres_billing_events (org_id, created_at_ms desc);
create unique index if not exists keres_billing_events_idempotency_idx
  on public.keres_billing_events (provider, provider_ref, event_type);

-- ---------------------------------------------------------------------------
-- Invariants view: add Free-AI visibility
-- ---------------------------------------------------------------------------
create or replace view public.v_free_ai_balances as
select
  l.org_id,
  coalesce(sum(l.credits_remaining) filter (
    where l.source_kind = 'free_ai'
      and l.revoked_at_ms = 0
      and (l.expires_at_ms = 0 or l.expires_at_ms > (extract(epoch from now()) * 1000)::bigint)
  ), 0) as free_ai_credits
from public.keres_credit_lots l
group by l.org_id;

-- ---------------------------------------------------------------------------
-- Development data mapping: old Pro ($29) maps to the new Plus tier; old
-- Agency maps to the new Pro tier. Fresh test accounts can be created at any
-- time; this keeps existing dev rows readable.
-- ---------------------------------------------------------------------------
update public.keres_org_billing
set plan_sku = 'plan_plus', workspace_limit = 5
where plan_sku = 'plan_pro';

update public.keres_org_billing
set plan_sku = 'plan_pro', workspace_limit = -1
where plan_sku = 'plan_agency';

update public.keres_entitlements
set plan = 'plus', always_on_included = 0, always_on_slots = 0
where plan = 'pro';