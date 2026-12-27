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
