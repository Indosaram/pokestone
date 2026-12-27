#!/usr/bin/env bash
set -euo pipefail

# Free-tier Cloud Run deployment script for Pokestone.
# Usage:
#   ./scripts/deploy-cloudrun.sh [SERVICE_NAME] [REGION] [OPTIONAL_GCS_BUCKET]
# Example (ephemeral SQLite):
#   ./scripts/deploy-cloudrun.sh pokestone us-west1
# Example (persistent SQLite via Litestream + GCS Always Free bucket):
#   ./scripts/deploy-cloudrun.sh pokestone us-west1 my-pokestone-db-bucket

SERVICE_NAME="${1:-pokestone}"
REGION="${2:-us-west1}"
GCS_BUCKET="${3:-}"

ENV_VARS="POKESTONE_HOST=0.0.0.0,POKESTONE_STATIC_DIR=/app/static,POKESTONE_DB_PATH=/tmp/pokestone.sqlite3"
if [[ -n "$GCS_BUCKET" ]]; then
  ENV_VARS="${ENV_VARS},LITESTREAM_GCS_BUCKET=${GCS_BUCKET}"
fi

echo "Deploying '${SERVICE_NAME}' to Cloud Run (${REGION})..."
echo "  - max-instances=1 (required for in-memory Room Code & WS match actors)"
echo "  - min-instances=0 (scale-to-zero for Always Free tier)"
echo "  - timeout=3600    (60m WebSocket session limit)"

gcloud run deploy "${SERVICE_NAME}" \
  --source . \
  --region "${REGION}" \
  --platform managed \
  --allow-unauthenticated \
  --memory 512Mi \
  --cpu 1 \
  --min-instances 0 \
  --max-instances 1 \
  --concurrency 80 \
  --timeout 3600 \
  --set-env-vars "${ENV_VARS}"
