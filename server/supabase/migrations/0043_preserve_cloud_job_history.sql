-- Keep cloud run history after ephemeral machine cleanup. Jobs previously
-- cascade-deleted with their ephemeral machine, hiding failures from Cloud
-- Activities and Remote. The machine_id becomes archival-only once a run
-- machine retires.
do $$
begin
  if exists (
    select 1
    from pg_constraint
    where conrelid = 'public.keres_cloud_jobs'::regclass
      and conname = 'keres_cloud_jobs_machine_id_fkey'
  ) then
    alter table public.keres_cloud_jobs
      drop constraint keres_cloud_jobs_machine_id_fkey;
  end if;
end $$;

alter table public.keres_cloud_jobs
  alter column machine_id drop not null;

do $$
begin
  if not exists (
    select 1
    from pg_constraint
    where conrelid = 'public.keres_cloud_jobs'::regclass
      and conname = 'keres_cloud_jobs_machine_id_fkey'
  ) then
    alter table public.keres_cloud_jobs
      add constraint keres_cloud_jobs_machine_id_fkey
      foreign key (machine_id)
      references public.keres_cloud_machines (machine_id)
      on delete set null;
  end if;
end $$;

create index if not exists keres_cloud_jobs_task_created_idx
  on public.keres_cloud_jobs (account_id, task_id, created_at desc);
