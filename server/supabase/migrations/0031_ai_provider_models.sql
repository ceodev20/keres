-- Admin-managed AI model discovery + fallback order (Stage 34).
alter table public.keres_ai_providers
  add column if not exists available_models jsonb not null default '[]'::jsonb,
  add column if not exists models_fetched_at bigint not null default 0;
