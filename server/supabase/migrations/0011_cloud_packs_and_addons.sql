-- Cloud packs and subscription add-ons (Stage 31G).
--
-- Base, compute, and storage are separate Lemon Squeezy subscriptions. The
-- account entitlement is derived from active rows and the selected machine
-- pack. No user data or payment secrets are stored here.

alter table public.keres_entitlements
  add column if not exists cloud_pack text not null default 'balanced'
    check (cloud_pack in ('efficient', 'balanced', 'power')),
  add column if not exists addon_compute_quantity integer not null default 0
    check (addon_compute_quantity >= 0),
  add column if not exists addon_storage_active boolean not null default false,
  add column if not exists compute_minutes_limit integer not null default 9000,
  add column if not exists volume_gb integer not null default 7,
  add column if not exists cloud_files_quota_bytes bigint not null default 7516192768;

alter table public.keres_cloud_machines
  add column if not exists volume_gb integer not null default 10;

alter table public.keres_cloud_usage
  add column if not exists kind text not null default 'job'
    check (kind in ('job', 'interactive'));

create table if not exists public.keres_billing_subscriptions (
  provider_subscription_id text primary key,
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  product_key text not null check (product_key in ('base', 'compute', 'storage')),
  variant_id text not null default '',
  subscription_item_id text not null default '',
  quantity integer not null default 1 check (quantity >= 0),
  status text not null default 'inactive',
  renews_at timestamptz,
  cancelled_at timestamptz,
  updated_at_ms bigint not null
);
create index if not exists keres_billing_subscriptions_account_idx
  on public.keres_billing_subscriptions (account_id, product_key);

create table if not exists public.keres_billing_events (
  event_id text primary key,
  account_id uuid references public.keres_accounts (id) on delete cascade,
  event_name text not null,
  received_at_ms bigint not null
);

alter table public.keres_billing_subscriptions enable row level security;
alter table public.keres_billing_events enable row level security;

drop policy if exists "own billing subscriptions read" on public.keres_billing_subscriptions;
create policy "own billing subscriptions read" on public.keres_billing_subscriptions
  for select using (auth.uid() = account_id);

-- Existing dev machines were created at 10 GB. Keep that physical size; new
-- machines use the selected pack (10/7/5 GB).
update public.keres_cloud_machines
  set volume_gb = 10
  where volume_gb = 10;