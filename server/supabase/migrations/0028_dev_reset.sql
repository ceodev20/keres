-- Development reset (Stage 33). Deletes every Keres service row, keeps the
-- schema and the billing catalog. Auth identities are left to Supabase Auth.
do $$
declare tables text;
begin
  select string_agg(format('public.%I', tablename), ', ')
    into tables
    from pg_tables
   where schemaname = 'public'
     and tablename like 'keres_%'
     and tablename <> 'keres_billing_products';
  if tables is not null then
    execute 'truncate table ' || tables || ' cascade';
  end if;
end $$;

insert into public.keres_billing_products
  (internal_sku, kind, name, price_cents, currency, credits, period, workspace_limit)
values
  ('plan_free',   'plan', 'Free',        0,    'usd', 0,       'month', 1),
  ('plan_pro',    'plan', 'Pro',         2900, 'usd', 10000,   'month', 5),
  ('plan_agency', 'plan', 'Agency',      14900,'usd', 50000,   'month', 20),
  ('pack_10k',    'pack', '10,000 credits', 1000, 'usd', 10000, 'none', 1),
  ('pack_60k',    'pack', '60,000 credits', 5000, 'usd', 60000, 'none', 1),
  ('pack_150k',   'pack', '150,000 credits',10000,'usd', 150000,'none', 1)
on conflict (internal_sku) do update set
  name = excluded.name,
  price_cents = excluded.price_cents,
  credits = excluded.credits,
  period = excluded.period,
  workspace_limit = excluded.workspace_limit;
