-- Keres Backend Platform: migration 0009, device uniqueness per account.
--
-- `device_id` is already the primary key (globally unique), but the
-- register path is SELECT-then-INSERT, so a lost race could double-insert
-- before the re-read. An explicit composite unique makes "one row per
-- device per account" a database guarantee, not just application intent,
-- and gives `Prefer: resolution=ignore-duplicates` a real target.
alter table public.keres_devices
  add constraint keres_devices_account_device_unique
  unique (account_id, device_id);
