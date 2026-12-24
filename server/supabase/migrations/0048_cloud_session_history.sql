-- Preserve closed Cloud session rows after their ephemeral machine is retired.
--
-- The client confirms a Quit by polling the session's saved/failed state after
-- the runner uploads the profile bundle. Deleting the machine used to cascade
-- delete the session, so a heartbeat racing finalization could never observe
-- `state_status = 'saved'` and reported a false save-confirmation failure.
-- Keep the session history/status by clearing machine_id on machine deletion.

alter table public.keres_cloud_sessions
  alter column machine_id drop not null;

alter table public.keres_cloud_sessions
  drop constraint if exists keres_cloud_sessions_machine_id_fkey;

alter table public.keres_cloud_sessions
  add constraint keres_cloud_sessions_machine_id_fkey
  foreign key (machine_id) references public.keres_cloud_machines (machine_id)
  on delete set null;
