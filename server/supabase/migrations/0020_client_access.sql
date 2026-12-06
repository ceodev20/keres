-- Workspace client access keys, client seats, scoped sessions, and agency
-- messages (Stage 32G, ADR-082/084).
--
-- A client access key is a one-time workspace invite. First use creates a
-- client seat bound to one device; the client must set their own passkey
-- before any workspace data is shown. Client seats have no Keres account.

create table if not exists public.keres_workspace_access_keys (
  key_id text primary key,
  org_id text not null references public.keres_organizations (org_id) on delete cascade,
  workspace_id text not null references public.keres_workspaces (workspace_id) on delete cascade,
  label text not null default '',
  role text not null default 'viewer' check (role in ('viewer', 'operator')),
  salt_b64 text not null,
  hash_b64 text not null,
  iterations integer not null default 50000,
  status text not null default 'active' check (status in ('active', 'consumed', 'revoked', 'expired')),
  expires_at timestamptz not null,
  created_by uuid not null references public.keres_accounts (id) on delete cascade,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  consumed_at timestamptz,
  consumed_device_id text not null default '',
  last_used_at timestamptz,
  revoked_at timestamptz
);
create index if not exists keres_workspace_access_keys_scope_idx
  on public.keres_workspace_access_keys (workspace_id, status, created_at desc);

create table if not exists public.keres_client_seats (
  seat_id text primary key,
  org_id text not null references public.keres_organizations (org_id) on delete cascade,
  workspace_id text not null references public.keres_workspaces (workspace_id) on delete cascade,
  key_id text not null,
  label text not null default '',
  role text not null default 'viewer' check (role in ('viewer', 'operator')),
  device_id text not null default '',
  device_name text not null default '',
  passkey_salt_b64 text not null default '',
  passkey_hash_b64 text not null default '',
  passkey_iterations integer not null default 50000,
  setup_hash_b64 text not null default '',
  setup_expires_at timestamptz,
  status text not null default 'setup' check (status in ('setup', 'active', 'revoked')),
  failed_attempts integer not null default 0,
  locked_until timestamptz,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  last_seen_at timestamptz,
  revoked_at timestamptz
);
create index if not exists keres_client_seats_scope_idx
  on public.keres_client_seats (workspace_id, status, created_at desc);

create table if not exists public.keres_client_sessions (
  session_id text primary key,
  session_hash text not null unique,
  seat_id text not null references public.keres_client_seats (seat_id) on delete cascade,
  org_id text not null,
  workspace_id text not null,
  device_id text not null default '',
  device_name text not null default '',
  created_at timestamptz not null default now(),
  last_seen_at timestamptz not null default now(),
  expires_at timestamptz not null,
  absolute_expires_at timestamptz not null,
  revoked_at timestamptz
);
create index if not exists keres_client_sessions_seat_idx
  on public.keres_client_sessions (seat_id, last_seen_at desc);
create index if not exists keres_client_sessions_expiry_idx
  on public.keres_client_sessions (expires_at, revoked_at);

create table if not exists public.keres_agency_messages (
  message_id text primary key,
  org_id text not null references public.keres_organizations (org_id) on delete cascade,
  workspace_id text not null references public.keres_workspaces (workspace_id) on delete cascade,
  seat_id text not null default '',
  title text not null default '',
  body text not null default '',
  priority text not null default 'normal' check (priority in ('low', 'normal', 'high')),
  link text,
  created_by uuid not null references public.keres_accounts (id) on delete cascade,
  created_at timestamptz not null default now(),
  expires_at timestamptz not null,
  archived_at timestamptz
);
create index if not exists keres_agency_messages_scope_idx
  on public.keres_agency_messages (workspace_id, archived_at, created_at desc);

create table if not exists public.keres_message_receipts (
  message_id text not null references public.keres_agency_messages (message_id) on delete cascade,
  seat_id text not null references public.keres_client_seats (seat_id) on delete cascade,
  delivered_at timestamptz not null default now(),
  read_at timestamptz,
  acknowledged_at timestamptz,
  primary key (message_id, seat_id)
);

alter table public.keres_workspace_access_keys enable row level security;
alter table public.keres_client_seats enable row level security;
alter table public.keres_client_sessions enable row level security;
alter table public.keres_agency_messages enable row level security;
alter table public.keres_message_receipts enable row level security;

-- Worker service role only. No anon/client policies: a client seat proves
-- possession of its passkey through the Worker, never through Supabase.
