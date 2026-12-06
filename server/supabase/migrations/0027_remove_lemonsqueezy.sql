-- Lemon Squeezy removal (Stage 33B).
--
-- Development-only cutover: no real subscribers exist, so LS billing rows and
-- LS-only tables are purged. Accounts, profiles, workspaces, and cloud data
-- are untouched. Entitlements for any LS-linked dev account return to Free.

update public.keres_entitlements e
  set plan = 'free',
      plan_version = 1,
      profile_cap = 3,
      sync_enabled = false,
      cli_enabled = true,
      cloud_enabled = false,
      pro_expires_at_ms = 0,
      granted_by = '',
      granted_at_ms = 0,
      updated_at_ms = (extract(epoch from now()) * 1000)::bigint
  where exists (
    select 1 from public.keres_subscriptions s
    where s.account_id = e.account_id and lower(s.provider) = 'lemonsqueezy'
  );

delete from public.keres_cloud_addon_grants;
delete from public.keres_billing_subscriptions;
delete from public.keres_billing_events;
delete from public.keres_subscriptions where lower(provider) = 'lemonsqueezy';

drop table if exists public.keres_cloud_addon_grants;
drop table if exists public.keres_billing_subscriptions;
drop table if exists public.keres_billing_events;
