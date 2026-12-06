-- Credit ledger audit hardening and manual-session billing support.
--
-- This migration is additive. It completes the ledger columns that were
-- declared in 0026 but never written, allows legitimate refund lots and
-- machine usage rows, and exposes read-only audit views for the operator
-- console. No tenant content or secrets are stored by these views.

alter table public.keres_credit_lots
  drop constraint if exists keres_credit_lots_source_kind_check;
alter table public.keres_credit_lots
  add constraint keres_credit_lots_source_kind_check
  check (source_kind in ('plan', 'pack', 'trial', 'admin', 'legacy', 'refund'));

alter table public.keres_cloud_usage
  drop constraint if exists keres_cloud_usage_kind_check;
alter table public.keres_cloud_usage
  add constraint keres_cloud_usage_kind_check
  check (kind in ('job', 'interactive', 'machine'));

alter table public.keres_credit_ledger
  add column if not exists actor_type text not null default 'system',
  add column if not exists actor_id text not null default '',
  add column if not exists reason text not null default '',
  add column if not exists hold_id text not null default '',
  add column if not exists job_id text not null default '',
  add column if not exists session_id text not null default '',
  add column if not exists provider text not null default '',
  add column if not exists provider_model text not null default '',
  add column if not exists provider_cost_micros bigint not null default 0,
  add column if not exists retail_cost_micros bigint not null default 0,
  add column if not exists pricing_version text not null default '',
  add column if not exists request_id text not null default '';

alter table public.keres_credit_wallets
  drop constraint if exists keres_credit_wallets_balance_nonnegative;
alter table public.keres_credit_wallets
  add constraint keres_credit_wallets_balance_nonnegative check (balance_credits >= 0) not valid;
alter table public.keres_credit_wallets
  validate constraint keres_credit_wallets_balance_nonnegative;

alter table public.keres_credit_wallets
  drop constraint if exists keres_credit_wallets_reserved_nonnegative;
alter table public.keres_credit_wallets
  add constraint keres_credit_wallets_reserved_nonnegative check (reserved_credits >= 0) not valid;
alter table public.keres_credit_wallets
  validate constraint keres_credit_wallets_reserved_nonnegative;

create unique index if not exists keres_credit_holds_active_run_uidx
  on public.keres_credit_holds (org_id, run_id)
  where status = 'active';
create index if not exists keres_credit_holds_workspace_idx
  on public.keres_credit_holds (org_id, workspace_id, status, created_at desc);
create index if not exists keres_credit_ledger_run_idx
  on public.keres_credit_ledger (org_id, workspace_id, run_id, created_at desc);
create index if not exists keres_credit_ledger_kind_time_idx
  on public.keres_credit_ledger (kind, created_at desc);
create index if not exists keres_cloud_jobs_occurrence_idx
  on public.keres_cloud_jobs (org_id, workspace_id, occurrence_id);
create index if not exists keres_cloud_jobs_org_created_idx
  on public.keres_cloud_jobs (org_id, created_at desc);
create index if not exists keres_cloud_usage_job_idx
  on public.keres_cloud_usage (org_id, workspace_id, job_id, started_at desc);
create index if not exists keres_cloud_usage_kind_time_idx
  on public.keres_cloud_usage (kind, started_at desc);
create index if not exists keres_cloud_sessions_when_idx
  on public.keres_cloud_sessions (org_id, workspace_id, machine_id, created_at desc);
create index if not exists keres_admin_audit_scope_idx
  on public.keres_admin_audit (org_id, workspace_id, at_ms desc);
create index if not exists keres_admin_audit_account_idx
  on public.keres_admin_audit (account_id, at_ms desc);
create index if not exists keres_admin_audit_target_idx
  on public.keres_admin_audit (target, at_ms desc);

-- Signed ledger view. Hold/release rows do not change available balance.
create or replace view public.v_credit_ledger_balances as
select
  l.org_id,
  l.workspace_id,
  l.run_id,
  l.entry_id,
  l.kind,
  l.credits,
  l.created_at,
  l.idempotency_key,
  case l.kind
    when 'topup' then l.credits
    when 'debit' then -l.credits
    when 'adjust' then l.credits
    else 0
  end as balance_delta,
  sum(
    case l.kind
      when 'topup' then l.credits
      when 'debit' then -l.credits
      when 'adjust' then l.credits
      else 0
    end
  ) over (partition by l.org_id order by l.created_at, l.entry_id) as running_balance
from public.keres_credit_ledger l;

create or replace view public.v_org_credit_invariants as
with lots as (
  select
    org_id,
    coalesce(sum(credits_remaining) filter (
      where revoked_at_ms = 0 and (expires_at_ms = 0 or expires_at_ms > (extract(epoch from now()) * 1000)::bigint)
    ), 0) as active_lot_credits
  from public.keres_credit_lots
  group by org_id
),
holds as (
  select org_id, coalesce(sum(credits) filter (where status = 'active'), 0) as active_hold_credits
  from public.keres_credit_holds
  group by org_id
),
ledger as (
  select org_id,
    coalesce(sum(case kind
      when 'topup' then credits
      when 'debit' then -credits
      when 'adjust' then credits
      else 0
    end), 0) as ledger_balance
  from public.keres_credit_ledger
  group by org_id
)
select
  w.org_id,
  w.balance_credits,
  w.reserved_credits,
  coalesce(l.active_lot_credits, 0) as active_lot_credits,
  coalesce(h.active_hold_credits, 0) as active_hold_credits,
  coalesce(g.ledger_balance, 0) as ledger_balance,
  w.balance_credits - coalesce(l.active_lot_credits, 0) as lot_drift,
  w.reserved_credits - coalesce(h.active_hold_credits, 0) as hold_drift,
  w.balance_credits - coalesce(g.ledger_balance, 0) as ledger_drift
from public.keres_credit_wallets w
left join lots l on l.org_id = w.org_id
left join holds h on h.org_id = w.org_id
left join ledger g on g.org_id = w.org_id;

create or replace view public.v_cloud_usage_credit_link as
select
  u.id as usage_id,
  u.org_id,
  u.workspace_id,
  u.machine_id,
  u.job_id,
  u.kind as usage_kind,
  u.started_at,
  u.ended_at,
  u.seconds,
  j.occurrence_id as run_id,
  j.state as job_state,
  l.entry_id as debit_entry_id,
  l.credits as charged_credits
from public.keres_cloud_usage u
left join public.keres_cloud_jobs j on j.job_id = u.job_id
left join public.keres_credit_ledger l
  on l.org_id = j.org_id
 and l.workspace_id = j.workspace_id
 and l.run_id = j.occurrence_id
 and l.kind = 'debit';

create or replace view public.v_credit_hold_lifecycle as
select
  h.hold_id,
  h.org_id,
  h.workspace_id,
  h.run_id,
  h.credits,
  h.status,
  h.created_at as reserved_at,
  h.expires_at,
  h.closed_at,
  (h.status = 'active' and h.expires_at < now()) as overdue,
  (h.status = 'active' and h.closed_at is null) as open
from public.keres_credit_holds h;

create or replace view public.v_admin_audit_redacted as
select
  event_id,
  account_id,
  org_id,
  workspace_id,
  actor,
  action,
  target,
  at_ms,
  (detail - 'reason' - 'value' - 'email' - 'name' - 'displayLabel' - 'summary') as detail_redacted
from public.keres_admin_audit;
