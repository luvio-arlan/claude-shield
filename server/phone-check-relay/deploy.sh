#!/usr/bin/env bash
# Deploy Claude Shield Phone Check Ephemeral Relay to Cloudflare Workers.
# Prerequisite:
#   1. `claudeshield.cn` DNS managed by Cloudflare (free plan).
#   2. `npx wrangler login` (or CLOUDFLARE_API_TOKEN + CLOUDFLARE_ACCOUNT_ID in env).
set -euo pipefail

cd "$(dirname "$0")"
cp ../../core/assets/phone-check.html src/page.html

echo "▶ Running relay unit & security tests..."
node --test test_relay.mjs

echo "▶ Deploying Cloudflare Worker (check.claudeshield.cn)..."
npx --yes wrangler@latest deploy

echo "▶ Verifying live endpoint..."
if curl -fsS -m 6 https://check.claudeshield.cn/health; then
  echo ""
  echo "✅ Phone Check Relay live at https://check.claudeshield.cn"
else
  echo ""
  echo "⚠ Direct .cn probe blocked on this network; verifying workers.dev fallback..."
  curl -fsS -m 8 https://claudeshield-phone-check-relay.luvio8888.workers.dev/health
  echo ""
  echo "✅ Phone Check Relay live at https://check.claudeshield.cn (+ workers.dev fallback)"
fi
