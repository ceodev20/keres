-- Atomic credit ledger commit + Free-AI claim RPCs.
--
-- Every balance movement (grant, hold, settle, direct charge, revoke, expire,
-- refund) is committed in one transaction with optimistic concurrency:
--   wallet + lots + hold + append-only ledger.
-- The Worker calls these RPCs through PostgREST; a version mismatch returns
-- {ok:false, conflict:true} and the caller re-reads and retries.

alter table public.keres_credit_wallets
  add column if not exists version bigint not null default 0;

create or replace function public.keres_credit_commit(
  p_org_id text,
  p_expected_version bigint,
  p_wallet jsonb,
  p_lots jsonb,
  p_hold jsonb,
  p_ledger jsonb
) returns jsonb
language plpgsql
security definer
set search_path = public
as $$
declare
  v_wallet public.keres_credit_wallets%rowtype;
  v_lot jsonb;
  v_entry_id text;
  v_next_version bigint;
  v_now timestamptz := now();
begin
  insert into public.keres_credit_wallets
    (org_id, balance_credits, reserved_credits, version, updated_at)
  values (p_org_id, 0, 0, 0, v_now)
  on conflict (org_id) do nothing;

  select * into v_wallet
  from public.keres_credit_wallets
  where org_id = p_org_id
  for update;

  -- Idempotency: an existing ledger key means this movement already landed.
  if p_ledger is not null
     and jsonb_typeof(p_ledger) = 'object'
     and coalesce(p_ledger->>'idempotencyKey', '') <> '' then
    select entry_id into v_entry_id
    from public.keres_credit_ledger
    where idempotency_key = p_ledger->>'idempotencyKey'
    limit 1;
    if v_entry_id is not null then
      return jsonb_build_object(
        'ok', true,
        'already', true,
        'version', v_wallet.version,
        'balanceCredits', v_wallet.balance_credits,
        'reservedCredits', v_wallet.reserved_credits
      );
    end if;
  end if;

  if v_wallet.version <> p_expected_version then
    return jsonb_build_object(
      'ok', false,
      'conflict', true,
      'version', v_wallet.version,
      'balanceCredits', v_wallet.balance_credits,
      'reservedCredits', v_wallet.reserved_credits
    );
  end if;

  v_next_version := v_wallet.version + 1;

  update public.keres_credit_wallets
  set balance_credits = coalesce((p_wallet->>'balanceCredits')::bigint, v_wallet.balance_credits),
      reserved_credits = coalesce((p_wallet->>'reservedCredits')::bigint, v_wallet.reserved_credits),
      version = v_next_version,
      updated_at = to_timestamp(
        coalesce(
          (p_wallet->>'updatedAtMs')::double precision,
          extract(epoch from v_now) * 1000
        ) / 1000.0
      )
  where org_id = p_org_id;

  if p_lots is not null and jsonb_typeof(p_lots) = 'array' then
    for v_lot in select jsonb_array_elements(p_lots) loop
      insert into public.keres_credit_lots
        (lot_id, org_id, source_kind, source_ref, credits_total, credits_remaining,
         expires_at_ms, created_at_ms, revoked_at_ms, restricted_to)
      values
        (v_lot->>'lotId', v_lot->>'orgId', v_lot->>'sourceKind', coalesce(v_lot->>'sourceRef', ''),
         coalesce((v_lot->>'creditsTotal')::bigint, 0),
         coalesce((v_lot->>'creditsRemaining')::bigint, 0),
         coalesce((v_lot->>'expiresAtMs')::bigint, 0),
         coalesce((v_lot->>'createdAtMs')::bigint, 0),
         coalesce((v_lot->>'revokedAtMs')::bigint, 0),
         coalesce(v_lot->>'restrictedTo', ''))
      on conflict (lot_id) do update set
        credits_remaining = excluded.credits_remaining,
        revoked_at_ms = excluded.revoked_at_ms;
    end loop;
  end if;

  if p_hold is not null and jsonb_typeof(p_hold) = 'object' then
    insert into public.keres_credit_holds
      (hold_id, org_id, workspace_id, run_id, credits, status, created_at, expires_at, closed_at)
    values
      (p_hold->>'holdId', p_hold->>'orgId', coalesce(p_hold->>'workspaceId', ''),
       p_hold->>'runId', coalesce((p_hold->>'credits')::bigint, 0),
       coalesce(p_hold->>'status', 'active'),
       to_timestamp(
         coalesce((p_hold->>'createdAtMs')::double precision, extract(epoch from v_now) * 1000)
         / 1000.0
       ),
       to_timestamp(
         coalesce(
           (p_hold->>'expiresAtMs')::double precision,
           extract(epoch from v_now) * 1000 + 1200000
         ) / 1000.0
       ),
       case when coalesce((p_hold->>'closedAtMs')::bigint, 0) > 0
            then to_timestamp((p_hold->>'closedAtMs')::double precision / 1000.0)
            else null end)
    on conflict (hold_id) do update set
      status = excluded.status,
      closed_at = excluded.closed_at;
  end if;

  if p_ledger is not null and jsonb_typeof(p_ledger) = 'object' then
    insert into public.keres_credit_ledger
      (entry_id, org_id, workspace_id, run_id, kind, credits, breakdown, idempotency_key,
       created_at, lot_id, provider_ref, balance_after, actor_type, actor_id, reason,
       hold_id, job_id, session_id, provider, provider_model, provider_cost_micros,
       retail_cost_micros, pricing_version, request_id, scope, service, unit, quantity,
       rate, balance_before, reserved_before, billing_mode)
    values (
      p_ledger->>'entryId',
      p_ledger->>'orgId',
      coalesce(p_ledger->>'workspaceId', ''),
      coalesce(p_ledger->>'runId', ''),
      p_ledger->>'kind',
      coalesce((p_ledger->>'credits')::bigint, 0),
      coalesce(p_ledger->'breakdown', '{}'::jsonb),
      p_ledger->>'idempotencyKey',
      to_timestamp(
        coalesce((p_ledger->>'createdAtMs')::double precision, extract(epoch from v_now) * 1000)
        / 1000.0
      ),
      coalesce(p_ledger->>'lotId', ''),
      coalesce(p_ledger->>'providerRef', ''),
      coalesce((p_ledger->>'balanceAfter')::bigint, 0),
      coalesce(p_ledger->>'actorType', 'system'),
      coalesce(p_ledger->>'actorId', ''),
      coalesce(p_ledger->>'reason', ''),
      coalesce(p_ledger->>'holdId', ''),
      coalesce(p_ledger->>'jobId', ''),
      coalesce(p_ledger->>'sessionId', ''),
      coalesce(p_ledger->>'provider', ''),
      coalesce(p_ledger->>'providerModel', ''),
      coalesce((p_ledger->>'providerCostMicros')::bigint, 0),
      coalesce((p_ledger->>'retailCostMicros')::bigint, 0),
      coalesce(p_ledger->>'pricingVersion', ''),
      coalesce(p_ledger->>'requestId', ''),
      coalesce(p_ledger->>'scope', 'paid'),
      coalesce(p_ledger->>'service', ''),
      coalesce(p_ledger->>'unit', ''),
      coalesce((p_ledger->>'quantity')::numeric, 0),
      coalesce(p_ledger->>'rate', ''),
      coalesce((p_ledger->>'balanceBefore')::bigint, 0),
      coalesce((p_ledger->>'reservedBefore')::bigint, 0),
      coalesce(p_ledger->>'billingMode', 'managed')
    );
  end if;

  return jsonb_build_object(
    'ok', true,
    'already', false,
    'version', v_next_version,
    'balanceCredits', coalesce((p_wallet->>'balanceCredits')::bigint, v_wallet.balance_credits),
    'reservedCredits', coalesce((p_wallet->>'reservedCredits')::bigint, v_wallet.reserved_credits)
  );
end;
$$;

revoke all on function public.keres_credit_commit(text, bigint, jsonb, jsonb, jsonb, jsonb) from public;
grant execute on function public.keres_credit_commit(text, bigint, jsonb, jsonb, jsonb, jsonb) to service_role;

create or replace function public.keres_free_ai_claim(
  p_grant_id text,
  p_org_id text,
  p_account_id text,
  p_install_id text,
  p_month text,
  p_limit bigint,
  p_now_ms bigint
) returns jsonb
language plpgsql
security definer
set search_path = public
as $$
begin
  if exists (
    select 1 from public.keres_free_ai_grants
    where account_id = p_account_id and month = p_month
  ) then
    return jsonb_build_object('allowed', false, 'reason', 'account_used');
  end if;
  if exists (
    select 1 from public.keres_free_ai_grants
    where install_id = p_install_id and month = p_month
  ) then
    return jsonb_build_object('allowed', false, 'reason', 'install_used');
  end if;
  begin
    insert into public.keres_free_ai_grants
      (grant_id, org_id, account_id, install_id, month, credits_limit, claimed_at_ms)
    values
      (p_grant_id, p_org_id, p_account_id, p_install_id, p_month, p_limit, p_now_ms);
  exception when unique_violation then
    return jsonb_build_object('allowed', false, 'reason', 'account_used');
  end;
  return jsonb_build_object('allowed', true, 'reason', 'granted');
end;
$$;

revoke all on function public.keres_free_ai_claim(text, text, text, text, text, bigint, bigint) from public;
grant execute on function public.keres_free_ai_claim(text, text, text, text, text, bigint, bigint) to service_role;
