-- Billing webhook environment (sandbox vs live).
alter table public.keres_processed_webhooks add column if not exists environment text not null default 'live';

