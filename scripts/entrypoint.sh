#!/usr/bin/env bash
set -euo pipefail

DB_PATH="${POKESTONE_DB_PATH:-/tmp/pokestone.sqlite3}"
mkdir -p "$(dirname "$DB_PATH")"

if [[ -n "${LITESTREAM_GCS_BUCKET:-}" ]]; then
  REPLICA_URL="gcs://${LITESTREAM_GCS_BUCKET}/${LITESTREAM_GCS_PATH:-pokestone.sqlite3}"
  echo "[entrypoint] Litestream enabled -> ${REPLICA_URL}"
  if [[ ! -f "$DB_PATH" ]]; then
    litestream restore -if-replica-exists -o "$DB_PATH" "$REPLICA_URL"
  fi
  cat > /tmp/litestream.yml <<EOF
dbs:
  - path: ${DB_PATH}
    replicas:
      - url: ${REPLICA_URL}
        sync-interval: 5s
EOF
  exec litestream replicate -config /tmp/litestream.yml -exec "/app/pokestone-server"
else
  echo "[entrypoint] Starting pokestone-server without Litestream (ephemeral SQLite at ${DB_PATH})"
  exec /app/pokestone-server
fi
