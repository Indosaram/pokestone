#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

API_BASE="${VITE_API_BASE:-https://pokestone.onrender.com}"
PAGES_PROJECT="${CLOUDFLARE_PAGES_PROJECT:-pokestone}"

echo "[deploy-pages] Ensuring self-hosted Pokemon sprites & 3D models are synced..."
bun scripts/sync-assets.ts --sync-all

echo "[deploy-pages] Building web bundle (VITE_API_BASE=${API_BASE})..."
VITE_API_BASE="$API_BASE" VITE_DISCORD_INVITE_URL="${VITE_DISCORD_INVITE_URL:-}" \
  bun run --cwd apps/web build

rm -f apps/web/dist/assets/cache-index.json

echo "[deploy-pages] Deploying apps/web/dist to Cloudflare Pages project '${PAGES_PROJECT}'..."
wrangler pages deploy apps/web/dist --project-name="$PAGES_PROJECT" --branch=main
