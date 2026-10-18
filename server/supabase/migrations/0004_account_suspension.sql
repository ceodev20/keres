-- Keres Backend Platform: migration 0004, account suspension.
--
-- Supports operator action against abuse (ADR-041): a suspended account is
-- denied all Pro value at every gate (ACCOUNT_SUSPENDED) while local data
-- stays untouched. Suspension preserves evidence and is reversible —
-- deletion would destroy both. No RLS change: writes stay Worker-only.
alter table public.keres_accounts
  add column if not exists suspended boolean not null default false,
  add column if not exists suspended_reason text not null default '',
  add column if not exists suspended_at_ms bigint not null default 0;
