-- Interactive billing starts only when a real noVNC/control WebSocket connects.
-- A session that is created but never connects records no usage.

alter table keres_cloud_sessions
  add column if not exists connected_at timestamptz,
  add column if not exists last_seen_at timestamptz;
