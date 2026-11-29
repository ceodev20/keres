-- One-time add-on grants and entitlement display fields (Stage 31H).
-- A one-time add-on never extends the Base subscription's period. Its expiry
-- is capped at the Base renewal date; when that date passes the grant stops
-- counting even if the user buys another block.

alter table public.keres_entitlements
  add column if not exists addon_compute_once_minutes integer not null default 0,
  add column if not exists addon_storage_once_until_ms bigint not null default 0,
  add column if not exists addon_once_expires_at_ms bigint not null default 0,
  add column if not exists cloud_period_end_ms bigint not null default 0;

create table if not exists public.keres_cloud_addon_grants (
  grant_id text primary key,
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  provider_order_id text not null,
  product_key text not null check (product_key in ('compute_once', 'storage_once')),
  quantity integer not null default 1 check (quantity > 0),
  granted_at_ms bigint not null,
  expires_at_ms bigint not null,
  revoked_at_ms bigint
);
create unique index if not exists keres_cloud_addon_order_idx
  on public.keres_cloud_addon_grants (provider_order_id, product_key);
create index if not exists keres_cloud_addon_account_idx
  on public.keres_cloud_addon_grants (account_id, expires_at_ms);

alter table public.keres_cloud_addon_grants enable row level security;
drop policy if exists "own addon grants read" on public.keres_cloud_addon_grants;
create policy "own addon grants read" on public.keres_cloud_addon_grants
  for select using (auth.uid() = account_id);