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

# Sync self-hosted Pokemon sprites, icons, and 3D models (~182 MB into gitignored apps/web/public/assets/)
bun scripts/sync-assets.ts --sync-all

# Launch both Rust server and Vite web client
./scripts/dev.sh

# Verify Rust workspace and web client
cargo check --workspace
bun run --cwd apps/web typecheck
bun run --cwd apps/web build
bun run --cwd apps/web test
```

## Deploy to Cloudflare Pages (Static Frontend + Assets) + Render (API/WS) + Neon (PostgreSQL)

To keep outbound static asset egress (sprites, boards, UI art, 3D models) completely off Render's 5 GB/month free bandwidth limit, deploy the built web client and self-hosted assets to **Cloudflare Pages** (unlimited static bandwidth) while pointing API & WebSocket traffic to Render (`VITE_API_BASE=https://pokestone.onrender.com`):

```bash
# Deploy web client + self-hosted assets to Cloudflare Pages (`pokestone.pages.dev`)
./scripts/deploy-pages.sh
```

`Dockerfile` also bundles both the built Vite web client (`apps/web/dist`) and the `pokestone-server` release binary into a single container as a self-contained fallback. When `DATABASE_URL` is set, the server connects to PostgreSQL (Neon) over TLS and applies the schema automatically; when unset (local development / tests), it uses local SQLite WAL (`POKESTONE_DB_PATH`).

1. Push this repository to GitHub and create a new **Blueprint** (or **Web Service** with Docker runtime) in Render using [render.yaml](render.yaml) (`region: singapore`, `plan: free`, `healthCheckPath: /health`).
2. Set the `DATABASE_URL` secret environment variable in Render to your Neon PostgreSQL connection URI (Singapore `aws-ap-southeast-1`).
3. (Optional) Configure anti-cheat & operations environment variables:
   - `POKESTONE_ADMIN_TOKEN`: Bearer token enabling `/api/admin/anticheat/*` audit & review endpoints (routes return `404` when unset).
   - `POKESTONE_REGISTER_POW_BITS`: SHA-256 Proof-of-Work difficulty bits for account registration (`0` disabled, `14` default in `render.yaml`; solved automatically by the web client).
   - `POKESTONE_MIN_RANKED_MATCHES`: Minimum eligible completed matches required before entering Ranked PvP queue (`3` default in production).
   - `POKESTONE_STRICT_IP_MATCHING`: Set to `true` (default) to block same-IP/subnet Ranked PvP pairing (`false` to disable for shared-LAN play).
   - `TEST_DATABASE_URL`: Optional live PostgreSQL URI for running `cargo test -p pokestone-server --test postgres_smoke`.

Notes:
- Single instance on Render keeps all in-memory Room Code lobbies & WebSocket match actors in one process.
- Static assets are served with gzip/brotli compression and `Cache-Control` headers to minimize outbound bandwidth.
- Render Free services spin down after 15 minutes with no HTTP or WebSocket traffic and wake on the next request; persistent accounts, collections, decks, and progression live in Neon PostgreSQL.
- A deploy or sleep ends in-progress matches, because match state lives in memory.

## Licensing

This repository follows the [REUSE specification](https://reuse.software/): copyright and licensing metadata for every file is declared either inside the file itself or in [REUSE.toml](REUSE.toml).

Full file-by-file licensing information can be inspected with [REUSE's tooling](https://github.com/fsfe/reuse-tool) (e.g., `reuse spdx` or `reuse lint`). An abbreviated summary is as follows:

- **Source code, scripts, and project configs** — licensed under [AGPL-3.0-only](LICENSES/AGPL-3.0-only.txt) (see also root [LICENSE](LICENSE)).
- **Documentation** (Markdown files including this README) — licensed under [CC-BY-NC-SA-4.0](LICENSES/CC-BY-NC-SA-4.0.txt).
- **Bundled project visual assets** (`apps/web/public/boards`, `apps/web/public/scenes`, `apps/web/public/ui`) — to the extent they are [licensable and applicable](https://creativecommons.org/licenses/by-nc-sa/4.0/deed.en#ref-exception-or-limitation), licensed under [CC-BY-NC-SA-4.0](LICENSES/CC-BY-NC-SA-4.0.txt) unless otherwise noted in [REUSE.toml](REUSE.toml). Original third-party IP (Pokémon, Hearthstone) remains the property of its respective rights holders as stated in the disclaimer above.
- **Bundled third-party Draco decoder** (`apps/web/public/draco`) — licensed under [Apache-2.0](LICENSES/Apache-2.0.txt) by The Draco Authors.
- **Lockfiles and trivial ignore files** (`Cargo.lock`, `apps/web/bun.lock`, `.gitignore`, `.dockerignore`) — dedicated to the public domain under [CC0-1.0](LICENSES/CC0-1.0.txt).
