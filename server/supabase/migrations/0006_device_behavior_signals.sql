-- Keres Backend Platform: migration 0006, device behavior signals.
--
-- Lets the operator console measure real usage instead of registrations
-- alone (ADR-041 extension): which app version each machine runs (upgrade
-- adoption) and how often it signs in (engagement). Both are service data
-- (descriptors + counters), never content: no browsing, no profiles, no
-- keystrokes — the privacy boundary does not move.
alter table public.keres_devices
  add column if not exists app_version text not null default '',
  add column if not exists sign_in_count bigint not null default 0;
