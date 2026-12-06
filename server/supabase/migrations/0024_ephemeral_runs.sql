-- Ephemeral per-run execution marker (Stage 32C, ADR-080).
--
-- A persistent machine is a workspace binding that sleeps between runs.
-- An ephemeral machine is a single-run Fly Machine with no volume; the
-- control plane destroys it after the job reports or the watchdog expires.

alter table public.keres_cloud_machines
  add column if not exists execution_mode text not null default 'persistent'
  check (execution_mode in ('persistent', 'ephemeral'));

create index if not exists keres_cloud_machines_ephemeral_idx
  on public.keres_cloud_machines (execution_mode, state)
  where execution_mode = 'ephemeral';
