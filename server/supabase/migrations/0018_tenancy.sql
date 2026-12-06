-- Multi-tenant tenancy foundation (Stage 32A, ADR-079).
--
-- Organization = tenant (agency). Workspace = primary isolation boundary
-- (client). Accounts remain the authentication/billing identity. Every
-- existing account is backfilled with one personal organization and one
-- default workspace so single-user installs see no change.

create table if not exists public.keres_organizations (
  org_id text primary key,
  owner_account_id uuid not null references public.keres_accounts (id) on delete cascade,
  name text not null default 'Personal',
  plan text not null default 'free' check (plan in ('free', 'pro')),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
create index if not exists keres_organizations_owner_idx
  on public.keres_organizations (owner_account_id);

create table if not exists public.keres_memberships (
  org_id text not null references public.keres_organizations (org_id) on delete cascade,
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  role text not null default 'viewer'
    check (role in ('owner', 'admin', 'manager', 'operator', 'developer', 'viewer')),
  status text not null default 'active' check (status in ('active', 'invited', 'suspended')),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  primary key (org_id, account_id)
);
create index if not exists keres_memberships_account_idx
  on public.keres_memberships (account_id, status);

create table if not exists public.keres_workspaces (
  workspace_id text primary key,
  org_id text not null references public.keres_organizations (org_id) on delete cascade,
  name text not null default 'Workspace',
  created_by uuid references public.keres_accounts (id) on delete set null,
  status text not null default 'active' check (status in ('active', 'paused', 'archived')),
  settings jsonb not null default '{}'::jsonb,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
create index if not exists keres_workspaces_org_idx
  on public.keres_workspaces (org_id, status);

create table if not exists public.keres_workspace_members (
  workspace_id text not null references public.keres_workspaces (workspace_id) on delete cascade,
  account_id uuid not null references public.keres_accounts (id) on delete cascade,
  role text not null default 'viewer'
    check (role in ('owner', 'admin', 'manager', 'operator', 'developer', 'viewer')),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  primary key (workspace_id, account_id)
);
create index if not exists keres_workspace_members_account_idx
  on public.keres_workspace_members (account_id);

create table if not exists public.keres_tenancy_audit (
  event_id text primary key,
  org_id text not null default '',
  workspace_id text not null default '',
  actor_id text not null default '',
  actor_type text not null default 'account' check (actor_type in ('account', 'client_seat', 'system')),
  action text not null,
  resource_type text not null default '',
  resource_id text not null default '',
  result text not null default 'allowed' check (result in ('allowed', 'denied', 'error')),
  request_id text,
  metadata jsonb not null default '{}'::jsonb,
  created_at timestamptz not null default now()
);
create index if not exists keres_tenancy_audit_scope_idx
  on public.keres_tenancy_audit (org_id, workspace_id, created_at desc);
create index if not exists keres_tenancy_audit_actor_idx
  on public.keres_tenancy_audit (actor_id, created_at desc);

-- Backfill: one personal org + workspace per existing account. Idempotent.
insert into public.keres_organizations (org_id, owner_account_id, name)
select 'org_personal_' || replace(a.id::text, '-', ''), a.id, 'Personal'
  from public.keres_accounts a
on conflict (org_id) do nothing;

insert into public.keres_memberships (org_id, account_id, role, status)
select 'org_personal_' || replace(a.id::text, '-', ''), a.id, 'owner', 'active'
  from public.keres_accounts a
on conflict (org_id, account_id) do nothing;

insert into public.keres_workspaces (workspace_id, org_id, name, created_by, settings)
select
  'ws_personal_' || replace(a.id::text, '-', ''),
  'org_personal_' || replace(a.id::text, '-', ''),
  'Personal',
  a.id,
  '{"personal":true}'::jsonb
  from public.keres_accounts a
on conflict (workspace_id) do nothing;

insert into public.keres_workspace_members (workspace_id, account_id, role)
select
  'ws_personal_' || replace(a.id::text, '-', ''),
  a.id,
  'owner'
  from public.keres_accounts a
on conflict (workspace_id, account_id) do nothing;

alter table public.keres_organizations enable row level security;
alter table public.keres_memberships enable row level security;
alter table public.keres_workspaces enable row level security;
alter table public.keres_workspace_members enable row level security;
alter table public.keres_tenancy_audit enable row level security;

-- Clients never read tenancy rows directly; the Worker (service role) is the
-- only reader/writer. These policies are defense-in-depth for future
-- direct-client access and never grant cross-org reads.
drop policy if exists "own organization read" on public.keres_organizations;
create policy "own organization read" on public.keres_organizations
  for select using (owner_account_id = auth.uid());

drop policy if exists "own membership read" on public.keres_memberships;
create policy "own membership read" on public.keres_memberships
  for select using (account_id = auth.uid());

drop policy if exists "own workspace membership read" on public.keres_workspace_members;
create policy "own workspace membership read" on public.keres_workspace_members
  for select using (account_id = auth.uid());

drop policy if exists "own tenancy audit read" on public.keres_tenancy_audit;
create policy "own tenancy audit read" on public.keres_tenancy_audit
  for select using (
    exists (
      select 1 from public.keres_memberships m
      where m.account_id = auth.uid()
        and m.org_id = keres_tenancy_audit.org_id
        and m.status = 'active'
    )
  );
