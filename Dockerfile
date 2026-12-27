# syntax=docker/dockerfile:1

# --- Stage 1: Build Vite + React + Three.js web client ---
FROM oven/bun:1-alpine AS web-builder
WORKDIR /build/apps/web
COPY apps/web/package.json apps/web/bun.lock ./
RUN bun install --frozen-lockfile
COPY apps/web ./
RUN bun run build

# --- Stage 2: Build Rust authoritative server ---
FROM rust:1.86-slim-bookworm AS rust-builder
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY apps/web/src/assets/manifest.json ./apps/web/src/assets/manifest.json
RUN cargo build --release --bin pokestone-server

# --- Stage 3: Minimal runtime (debian-slim + optional Litestream for GCS SQLite sync) ---
FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && curl -fsSL https://github.com/benbjohnson/litestream/releases/download/v0.3.13/litestream-v0.3.13-linux-amd64.tar.gz \
       | tar -xz -C /usr/local/bin \
    && apt-get purge -y --auto-remove curl \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=rust-builder /build/target/release/pokestone-server /app/pokestone-server
COPY --from=web-builder /build/apps/web/dist /app/static
COPY scripts/entrypoint.sh /app/entrypoint.sh
RUN chmod +x /app/entrypoint.sh

ENV POKESTONE_HOST=0.0.0.0 \
    PORT=8080 \
    POKESTONE_STATIC_DIR=/app/static \
    POKESTONE_DB_PATH=/tmp/pokestone.sqlite3 \
    RUST_LOG=pokestone_server=info,tower_http=info

EXPOSE 8080
ENTRYPOINT ["/app/entrypoint.sh"]
