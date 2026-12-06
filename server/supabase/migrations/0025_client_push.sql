-- Client-seat Web Push subscriptions (Stage 32G follow-up).
--
-- One row per browser push endpoint bound to a client seat. No account is
-- required. Delivery is best-effort; the authenticated feed stays canonical.

create table if not exists public.keres_client_push_subscriptions (
  id text primary key,
  seat_id text not null references public.keres_client_seats (seat_id) on delete cascade,
  endpoint text not null unique,
  p256dh text not null,
  auth text not null,
  user_agent text not null default '',
  country text not null default '',
  created_at timestamptz not null default now(),
  last_seen_at timestamptz not null default now(),
  revoked_at timestamptz
);
create index if not exists keres_client_push_seat_idx
  on public.keres_client_push_subscriptions (seat_id, revoked_at);

alter table public.keres_client_push_subscriptions enable row level security;
-- Worker service role only.
