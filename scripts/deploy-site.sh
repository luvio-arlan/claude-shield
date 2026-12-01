#!/usr/bin/env bash
# Deploy site/ to the claudeshield.cn production server (static files only).
# Usage: ./scripts/deploy-site.sh [--dry-run]
# Needs the `talent-ecs` alias in ~/.ssh/config (key-only login; password login is disabled).
# First-time server setup (nginx vhost + Let's Encrypt via acme.sh) is described in docs/DEPLOY-SITE.md.
set -euo pipefail

cd "$(dirname "$0")/.."
HOST="${DEPLOY_HOST:-talent-ecs}"
REMOTE_DIR="/var/www/claudeshield/"
FLAGS=(-az --delete --exclude='.claude/' --exclude='.DS_Store' --exclude='assets/bgm.mp3')
[[ "${1:-}" == "--dry-run" ]] && FLAGS+=(--dry-run -v)

rsync "${FLAGS[@]}" -e "ssh -o BatchMode=yes" site/ "${HOST}:${REMOTE_DIR}"

if [[ "${1:-}" != "--dry-run" ]]; then
  code=$(curl -s -m 15 -o /dev/null -w '%{http_code}' https://claudeshield.cn/ || true)
  echo "https://claudeshield.cn/ -> HTTP ${code}"
fi
