#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

SERVER_PID=""
WEB_PID=""

cleanup() {
  if [[ -n "$WEB_PID" ]] && kill -0 "$WEB_PID" 2>/dev/null; then
    kill "$WEB_PID" 2>/dev/null || true
  fi
  if [[ -n "$SERVER_PID" ]] && kill -0 "$SERVER_PID" 2>/dev/null; then
    kill "$SERVER_PID" 2>/dev/null || true
  fi
}

trap cleanup EXIT INT TERM

echo "[pokestone] Starting Rust server (pokestone-server)..."
if [[ -z "${DATABASE_URL:-}" && -z "${POKESTONE_DB_PATH:-}" ]]; then
  export POKESTONE_DB_PATH="data/pokestone.sqlite3"
fi
cargo run -p pokestone-server &
SERVER_PID=$!

echo "[pokestone] Starting Vite web client (apps/web)..."
bun run --cwd "$ROOT_DIR/apps/web" dev &
WEB_PID=$!

wait "$SERVER_PID" "$WEB_PID"
