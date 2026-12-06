-- Runner capability metadata used to refuse jobs that the deployed image
-- cannot deserialize. Older runners leave these values empty/zero.

alter table keres_cloud_machines
  add column if not exists runner_version text not null default '',
  add column if not exists task_schema_version integer not null default 0,
  add column if not exists ready_at timestamptz;
