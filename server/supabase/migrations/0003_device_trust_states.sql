-- Keres Backend Platform: migration 0003, device trust states.
--
-- Supports the anti-resale model (ADR-040): every device is active, pending
-- (awaiting owner approval), or revoked. The first device on an account is
-- trusted by email proof and becomes active immediately; later devices wait
-- for approval from an active device. `revoked` is kept in sync by writers
-- for backward compatibility with the 0002 cap trigger (which counts
-- non-revoked rows) and older readers.
alter table public.keres_devices
  add column if not exists status text not null default 'active'
    check (status in ('active', 'pending', 'revoked')),
  add column if not exists approved_by_device text,
  add column if not exists client text not null default '',
  add column if not exists last_country text not null default '';

-- Backfill: existing rows keep their standing (revoked stays revoked).
update public.keres_devices
  set status = case when revoked then 'revoked' else 'active' end
  where status = 'active' and revoked;
