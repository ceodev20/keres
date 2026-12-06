-- Keres platform announcements (Stage 32I, ADR-084).
--
-- Operator-authored, server-resolved audiences. Separate from the public
-- broadcast feed and from agency messages. Bodies never contain tenant data,
-- credentials, cookies, or task output.

create table if not exists public.keres_platform_announcements (
  announcement_id text primary key,
  title text not null default '',
  body text not null default '',
  priority text not null default 'normal' check (priority in ('low', 'normal', 'high')),
  link text,
  audience_kind text not null default 'all'
    check (audience_kind in ('all', 'agencies', 'client_seats', 'orgs', 'workspaces', 'seats')),
  audience_ids jsonb not null default '[]'::jsonb,
  created_by text not null default 'operator',
  created_at timestamptz not null default now(),
  expires_at timestamptz not null,
  archived_at timestamptz
);
create index if not exists keres_platform_announcements_live_idx
  on public.keres_platform_announcements (archived_at, expires_at desc);

create table if not exists public.keres_announcement_receipts (
  announcement_id text not null references public.keres_platform_announcements (announcement_id) on delete cascade,
  subject_type text not null check (subject_type in ('account', 'client_seat')),
  subject_id text not null,
  read_at timestamptz not null default now(),
  primary key (announcement_id, subject_type, subject_id)
);

alter table public.keres_platform_announcements enable row level security;
alter table public.keres_announcement_receipts enable row level security;
-- Worker service role only; audiences are resolved server-side.
