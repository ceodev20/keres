create table if not exists keres_pwa_approvals (
  id text primary key,
  account_id text not null,
  workspace_id text not null default '',
  execution_id text not null,
  agent_id text not null default '',
  tool text not null,
  risk text not null default 'normal',
  reason text not null default '',
  preview text not null default '',
  state text not null default 'pending',
  decision text not null default '',
  created_at timestamptz not null default now(),
  expires_at timestamptz not null,
  decided_at timestamptz,
  decided_by text not null default ''
);
create index if not exists keres_pwa_approvals_scope_idx
  on keres_pwa_approvals (account_id, workspace_id, state, expires_at);
alter table keres_pwa_approvals enable row level security;
