# Keres cloud runner image (Stage 31B, ADR-060).
#
# The Rust binary is compiled once in CI and baked into the image. Machines
# never install software at boot. User data lives only on the attached /data
# volume; the image is shared read-only by every machine.

FROM rust:1.97-bookworm AS build

RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential \
    pkg-config \
    libssl-dev \
    libwebkit2gtk-4.1-dev \
    libappindicator3-dev \
    librsvg2-dev \
    patchelf \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /src
COPY . .
WORKDIR /src/src-tauri
RUN cargo build --release --bin keres-runner

# Camoufox is baked into the read-only image so a cloud profile that selects
# Camoufox launches the real runtime immediately instead of downloading and
# unpacking ~3.4 GB onto the small profile volume at interactive-launch time.
FROM debian:bookworm-slim AS camoufox

ARG CAMOUFOX_URL=https://github.com/daijro/camoufox/releases/download/v158.0.1-beta.41/camoufox-158.0.1-beta.41-lin.x86_64.zip
ARG CAMOUFOX_SHA256=3f2eb1d0451fa58e45e43e55f5e6181565069791ae60c0574f0ceb1f01341c33

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    unzip \
    && rm -rf /var/lib/apt/lists/* \
    && curl -fL --retry 3 "$CAMOUFOX_URL" -o /tmp/camoufox.zip \
    && echo "$CAMOUFOX_SHA256  /tmp/camoufox.zip" | sha256sum -c - \
    && mkdir -p /tmp/camoufox /opt/camoufox \
    && unzip -q /tmp/camoufox.zip -d /tmp/camoufox \
    && root="$(dirname "$(find /tmp/camoufox \( -type f -o -type l \) -name camoufox | head -n 1)")" \
    && test -n "$root" \
    && cp -a "$root"/. /opt/camoufox/ \
    && chmod +x /opt/camoufox/camoufox \
    && rm -rf /tmp/camoufox /tmp/camoufox.zip

FROM debian:bookworm-slim

ENV DEBIAN_FRONTEND=noninteractive \
    HOME=/data \
    XDG_DATA_HOME=/data \
    XDG_CACHE_HOME=/data/cache \
    XDG_CONFIG_HOME=/data/config \
    DISPLAY=:99 \
    KERES_IMAGE_VERSION=dev \
    KERES_CLOUD_RUNNER=1 \
    KERES_CAMOUFOX_PATH=/opt/camoufox/camoufox \
    KERES_CAMOUFOX_VERSION=158.0.1

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    xvfb \
    tigervnc-standalone-server \
    openbox \
    xdotool \
    x11-utils \
    x11-xserver-utils \
    imagemagick \
    nginx \
    chromium \
    firefox-esr \
    python3 \
    python3-pip \
    x11vnc \
    websockify \
    novnc \
    gosu \
    fonts-liberation \
    fonts-noto-color-emoji \
    libnss3 \
    libasound2 \
    libgbm1 \
    libxdamage1 \
    libxkbcommon0 \
    libxshmfence1 \
    libglib2.0-0 \
    libgtk-3-0 \
    libdbus-glib-1-2 \
    libxt6 \
    libxtst6 \
    libxss1 \
    libpci3 \
    libegl1 \
    libgl1 \
    libpulse0 \
    libxfixes3 \
    libxinerama1 \
    libwebkit2gtk-4.1-0 \
    libjavascriptcoregtk-4.1-0 \
    libsoup-3.0-0 \
    libx11-xcb1 \
    libxcomposite1 \
    libxrandr2 \
    && rm -rf /var/lib/apt/lists/*

COPY --from=camoufox /opt/camoufox /opt/camoufox
COPY --from=build /src/src-tauri/target/release/keres-runner /usr/local/bin/keres-runner
COPY cloud/entrypoint.sh /usr/local/bin/keres-entrypoint
COPY cloud/keres-nginx.conf /etc/nginx/keres.conf
COPY cloud/keres-openbox.xml /etc/keres-openbox.xml
COPY cloud/start.html /usr/share/keres/start.html
RUN pip3 install --no-cache-dir --break-system-packages selkies==2.3.1 \
    && chmod +x /usr/local/bin/keres-runner /usr/local/bin/keres-entrypoint \
    && command -v openbox >/dev/null \
    && command -v xdotool >/dev/null \
    && command -v import >/dev/null \
    && command -v xprop >/dev/null \
    && test -x /usr/local/bin/selkies \
    && test -f /etc/keres-openbox.xml \
    && test -f /usr/share/keres/start.html \
    && (ldd /usr/local/bin/keres-runner | grep -q 'not found' && ldd /usr/local/bin/keres-runner && exit 1 || true) \
    && (ldd /opt/camoufox/camoufox 2>&1 | grep -q 'not found' && ldd /opt/camoufox/camoufox && exit 1 || true) \
    && (ldd /usr/bin/firefox-esr 2>&1 | grep -q 'not found' && ldd /usr/bin/firefox-esr && exit 1 || true) \
    && useradd --create-home --uid 1000 --shell /usr/sbin/nologin keres \
    && mkdir -p /data && chown -R keres:keres /data

VOLUME ["/data"]
USER root
ENTRYPOINT ["/usr/local/bin/keres-entrypoint"]


