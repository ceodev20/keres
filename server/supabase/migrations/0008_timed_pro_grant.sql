-- Keres Backend Platform: migration 0008, operator-granted Pro with expiry.
--
-- The operator console can lift an account to Pro for a fixed window
-- (support gesture, anomaly apology, trial extension) without touching
-- Lemon Squeezy: billing still owns paid plans via webhooks, and a webhook
-- Pro flip clears any grant window (source of truth stays the purchase).
-- A manual flip back to Free clears the window too. Expiry is evaluated on
-- read (fetchEntitlement returns the Free-shaped lease past the window);
-- no cron, no background worker.

alter table public.keres_entitlements
  add column if not exists pro_expires_at_ms bigint not null default 0,
  add column if not exists granted_by text not null default '',
  add column if not exists granted_at_ms bigint not null default 0;
