-- Keres Backend Platform: migration 0005, suspension message.
--
-- Operator-authored, user-facing copy shown in-app on suspended machines
-- (ADR-041 extension: disabling Free access as upgrade leverage). Empty =
-- the default suspension notice. Length-capped at write time (500).
alter table public.keres_accounts
  add column if not exists suspended_message text not null default '';
