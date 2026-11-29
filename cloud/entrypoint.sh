#!/bin/sh
# Keres cloud runner entrypoint.
# The Fly volume is mounted at /data; make it writable by the unprivileged
# runner user, then replace this shell with the runner so it is PID 1.
set -eu

mkdir -p /data /data/cache /data/config
mkdir -p /tmp/.X11-unix
chmod 1777 /tmp/.X11-unix
chown -R keres:keres /data

if [ -x /usr/bin/chromium ]; then
  export KERES_CHROMIUM_PATH=/usr/bin/chromium
  chromium_version=$(dpkg-query -W -f='${Version}' chromium 2>/dev/null \
    | grep -oE '^[0-9]+\.[0-9]+\.[0-9]+(\.[0-9]+)?' | head -n 1 || true)
  if [ -n "${chromium_version}" ]; then
    export KERES_CHROMIUM_VERSION="${chromium_version}"
  fi
fi

exec gosu keres /usr/local/bin/keres-runner
