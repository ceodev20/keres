-- Device passkeys generated on the signed-in Desktop. One passkey is bound to
-- one PWA device on first use. The server stores only a PBKDF2 verifier.

create table if not exists public.keres_pwa_device_passkeys (
  id text primary key,
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  label text not null default 'Keres Remote device',
  salt_b64 text not null,
  hash_b64 text not null,
  iterations integer not null default 600000,
  device_id text not null default '',
  device_name text not null default '',
  status text not null default 'active' check (status in ('active', 'revoked')),
  failed_attempts integer not null default 0,
  locked_until timestamptz,
  created_at timestamptz not null default now(),
  last_used_at timestamptz,
  revoked_at timestamptz
);
create index if not exists keres_pwa_device_passkeys_account_idx
  on public.keres_pwa_device_passkeys (account_id, status, created_at desc);

alter table public.keres_pwa_sessions
  add column if not exists passkey_id text not null default '';

alter table public.keres_pwa_device_passkeys enable row level security;
-- Worker service role only.
