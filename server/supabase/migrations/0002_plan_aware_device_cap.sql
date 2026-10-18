-- Keres Backend Platform: migration 0002, plan-aware device cap.
--
-- Replaces the flat 5-device trigger (0001) with per-plan enforcement:
-- Free accounts cover 2 machines, Pro is unlimited. Accounts with no
-- entitlement row are treated as Free. Existing rows are never touched —
-- only new registrations past the cap are rejected, so accounts that
-- already hold more Free devices keep them until they revoke down.
create or replace function public.keres_enforce_device_cap()
returns trigger
language plpgsql
as $$
declare
  active_count integer;
  account_plan text;
begin
  if new.revoked then
    return new;
  end if;
  select plan into account_plan
    from public.keres_entitlements
    where account_id = new.account_id;
  if account_plan = 'pro' then
    return new;
  end if;
  select count(*) into active_count
    from public.keres_devices
    where account_id = new.account_id
      and revoked = false
      and device_id <> new.device_id;
  if active_count >= 2 then
    raise exception 'DEVICE_LIMIT_REACHED' using errcode = 'P0001';
  end if;
  return new;
end;
$$;

drop trigger if exists keres_devices_cap on public.keres_devices;
create trigger keres_devices_cap
  before insert or update on public.keres_devices
  for each row execute function public.keres_enforce_device_cap();
