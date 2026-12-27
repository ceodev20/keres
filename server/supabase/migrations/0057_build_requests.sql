-- Website "build it for you" requests + email alert delivery state.
-- Written by the public lead endpoint and read only by the operator console.

create table if not exists public.keres_build_requests (
  request_id text primary key,
  created_at_ms bigint not null,
  task text not null,
  site text not null default '',
  frequency text not null default 'daily',
  email text not null,
  status text not null default 'new' check (status in ('new', 'contacted', 'closed')),
  source text not null default 'website',
  email_alert_status text not null default 'pending'
    check (email_alert_status in ('pending', 'sent', 'failed', 'skipped')),
  email_alert_error text not null default '',
  updated_at_ms bigint not null,
  updated_by text not null default 'system'
);
create index if not exists keres_build_requests_created_idx
  on public.keres_build_requests (created_at_ms desc);
create index if not exists keres_build_requests_status_idx
  on public.keres_build_requests (status, created_at_ms desc);

alter table public.keres_build_requests enable row level security;
-- Worker service role only; the public endpoint validates and inserts server-side.
