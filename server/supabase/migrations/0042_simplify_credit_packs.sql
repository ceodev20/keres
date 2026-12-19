-- Pricing v2 sells a single credit top-up (10,000 credits for $10). Remove the
-- retired larger packs so the public catalog and checkout only offer pack_10k.
delete from public.keres_billing_products
where internal_sku in ('pack_60k', 'pack_150k');
