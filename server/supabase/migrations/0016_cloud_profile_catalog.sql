-- Cloud profile catalog (Keres Remote profile picker).
--
-- Names and identifiers only. Browser data stays inside the encrypted bundle;
-- this table exists so the mobile client can offer the same profile choices as
-- Desktop without ever reading profile contents.

create table if not exists public.keres_cloud_profile_catalog (
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  profile_id text not null,
  profile_name text not null default '',
  engine text not null default '',
  updated_at timestamptz not null default now(),
  primary key (account_id, profile_id)
);
create index if not exists keres_cloud_profile_catalog_account_idx
  on public.keres_cloud_profile_catalog (account_id, profile_name);

alter table public.keres_cloud_profile_catalog enable row level security;

-- Worker-only metadata, like the cloud task catalog. No anon/client policy.
