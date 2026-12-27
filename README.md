# Pokestone

A private, non-commercial Pokémon Hearthstone fan-game featuring an authoritative Rust rules engine & online server (`crates/pokestone-core`, `crates/pokestone-server`) paired with a performance-first Vite + React 19 + TypeScript + Three.js web client (`apps/web`).

## Non-Commercial Fan-Game Disclaimer

Pokestone is a strictly **non-commercial fan-game** created for personal enjoyment and private play with friends. It contains **zero monetization, zero real-money payments, and zero in-app purchases**.

Pokémon, Pokémon character names, and related trademarks are the property of Nintendo, Creatures Inc., GAME FREAK Inc., and The Pokémon Company. Hearthstone and its game mechanics are the property of Blizzard Entertainment, Inc. This project is not affiliated with, endorsed by, sponsored by, or approved by any of these companies.

## Open Asset Credits & Attribution

All visual sprites and 3D Pokémon models referenced by this project come from open community repositories:

- **3D Pokémon Models**: [Pokemon-3D-api/assets](https://github.com/Pokemon-3D-api/assets) — Draco/WebP `.glb` regular and shiny Pokémon 3D models.
- **2D Sprites, Artwork & Icons**: [PokeAPI/sprites](https://github.com/PokeAPI/sprites) — Official artwork, Pokémon Showdown sprites/GIFs, items, types, and badges.

## Workspace Layout

- `crates/pokestone-core` — Pure Rust deterministic rules engine (no async/HTTP/DB dependencies).
- `crates/pokestone-server` — Rust Axum + Tokio + SQLite authoritative multiplayer, auth, gacha, and AI server.
- `apps/web` — Vite + React 19 + TypeScript (strict) + Three.js + TailwindCSS web client with Vitest & Playwright.
- `scripts/dev.sh` — Single-command launcher for the Rust server and Vite dev server.

## Quickstart

```bash
# Install web dependencies
bun install --cwd apps/web

# Launch both Rust server and Vite web client
./scripts/dev.sh

# Verify Rust workspace and web client
cargo check --workspace
bun run --cwd apps/web typecheck
bun run --cwd apps/web build
bun run --cwd apps/web test
```

## Deploy to Google Cloud Run (Always Free Tier)

`Dockerfile` bundles both the built Vite web client (`apps/web/dist`) and the `pokestone-server` release binary into a single container, with optional [Litestream](https://litestream.io/) SQLite replication to Google Cloud Storage.

```bash
# 1. Authenticate & select your GCP project
gcloud auth login
gcloud config set project YOUR_GCP_PROJECT_ID

# 2. Deploy (ephemeral SQLite, scales to zero in us-west1)
./scripts/deploy-cloudrun.sh pokestone us-west1

# 2b. Optional: Deploy with persistent SQLite synced to an Always Free GCS bucket (us-west1, 5GB free)
gcloud storage buckets create gs://YOUR_BUCKET_NAME --location=us-west1
./scripts/deploy-cloudrun.sh pokestone us-west1 YOUR_BUCKET_NAME
```

Notes:
- `--max-instances 1` is required so all players share the same in-memory Room Code lobby & WebSocket match actors.
- `--timeout 3600` keeps WebSocket matches alive up to 60 minutes.
- Local Docker is not required; `gcloud run deploy --source .` builds the image remotely on Cloud Build.
