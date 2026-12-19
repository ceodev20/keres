-- Interactive cloud browser session progress. The runner reports startup
-- phases and failures so the desktop/PWA can explain a failed launch instead
-- of showing an indefinite black noVNC screen.
alter table public.keres_cloud_sessions
  add column if not exists phase text not null default '';

alter table public.keres_cloud_sessions
  add column if not exists error_code text not null default '';

alter table public.keres_cloud_sessions
  add column if not exists error_message text not null default '';
