# syntax=docker/dockerfile:1

# --- Stage 1: Sync self-hosted assets and build Vite + React + Three.js web client ---
FROM oven/bun:1-alpine AS web-builder
WORKDIR /build
COPY scripts/sync-assets.ts ./scripts/sync-assets.ts
RUN bun scripts/sync-assets.ts --sync-all
WORKDIR /build/apps/web
COPY apps/web/package.json apps/web/bun.lock ./
RUN bun install --frozen-lockfile
COPY apps/web ./
RUN bun run build

# --- Stage 2: Build Rust authoritative server (PostgreSQL + SQLite dual backend) ---
FROM rust:1.92-slim-bookworm AS rust-builder
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release --locked --jobs 2 --bin pokestone-server

# --- Stage 3: Minimal runtime image for Render ---
FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=rust-builder /build/target/release/pokestone-server /app/pokestone-server
COPY --from=web-builder /build/apps/web/dist /app/static

ENV POKESTONE_HOST=0.0.0.0 \
    PORT=10000 \
    POKESTONE_STATIC_DIR=/app/static \
    RUST_LOG=pokestone_server=info,tower_http=info

EXPOSE 10000
CMD ["/app/pokestone-server"]
