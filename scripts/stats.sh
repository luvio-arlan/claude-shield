#!/usr/bin/env bash
# Claude Shield — Blazing-fast live usage & download stats dashboard
# Fetches in parallel:
#   1) Unique hardware-bound Guardian Pass count from claudeshield.cn registry
#   2) Cumulative & per-release GitHub Releases downloads (.dmg / .zip)
#   3) GitHub 14-day traffic (views, clones, referrers) & Stars (when `gh` is authenticated)
#
# Usage:
#   ./scripts/stats.sh          # pretty terminal dashboard
#   ./scripts/stats.sh --json   # machine-readable JSON
set -euo pipefail

REPO="${SHIELD_GITHUB_REPO:-luvio-arlan/claude-shield}"
REGISTRY_URL="${SHIELD_REGISTRY_URL:-https://claudeshield.cn/api/guardian/count}"
DEPLOY_HOST="${DEPLOY_HOST:-talent-ecs}"
JSON_MODE="0"
[[ "${1:-}" == "--json" ]] && JSON_MODE="1"

TMP="$(mktemp -d "${TMPDIR:-/tmp}/cs-stats.XXXXXX")"
trap 'rm -rf "${TMP}"' EXIT

# 1) Unique deduplicated Guardian devices (HTTPS first, fallback to ECS loopback over SSH while ICP pending)
(
  if curl -fsS --max-time 4 "${REGISTRY_URL}" > "${TMP}/registry.json" 2>/dev/null; then
    echo "https" > "${TMP}/registry.via"
  elif ssh -o BatchMode=yes -o ConnectTimeout=4 "${DEPLOY_HOST}" \
       "curl -fsS --max-time 3 http://127.0.0.1:18910/api/guardian/count" > "${TMP}/registry.json" 2>/dev/null; then
    echo "ecs-ssh" > "${TMP}/registry.via"
  else
    echo "" > "${TMP}/registry.json"
  fi
) &

# 2) GitHub Releases downloads + repo metadata + 14d traffic (parallel)
if command -v gh >/dev/null 2>&1; then
  (gh api --paginate "repos/${REPO}/releases?per_page=100" > "${TMP}/releases.json" 2>/dev/null || echo "[]" > "${TMP}/releases.json") &
  (gh api "repos/${REPO}" > "${TMP}/repo.json" 2>/dev/null || echo "{}" > "${TMP}/repo.json") &
  (gh api "repos/${REPO}/traffic/views" > "${TMP}/views.json" 2>/dev/null || echo "{}" > "${TMP}/views.json") &
  (gh api "repos/${REPO}/traffic/clones" > "${TMP}/clones.json" 2>/dev/null || echo "{}" > "${TMP}/clones.json") &
  (gh api "repos/${REPO}/traffic/popular/referrers" > "${TMP}/referrers.json" 2>/dev/null || echo "[]" > "${TMP}/referrers.json") &
else
  (curl -fsS --max-time 8 "https://api.github.com/repos/${REPO}/releases?per_page=100" > "${TMP}/releases.json" 2>/dev/null || echo "[]" > "${TMP}/releases.json") &
  (curl -fsS --max-time 8 "https://api.github.com/repos/${REPO}" > "${TMP}/repo.json" 2>/dev/null || echo "{}" > "${TMP}/repo.json") &
  echo "{}" > "${TMP}/views.json"
  echo "{}" > "${TMP}/clones.json"
  echo "[]" > "${TMP}/referrers.json"
fi

wait

python3 - "${TMP}" "${JSON_MODE}" <<'PYEOF'
import json, pathlib, sys

tmp = pathlib.Path(sys.argv[1])
json_mode = sys.argv[2] == "1"

def load_json(name, default):
    p = tmp / name
    if not p.exists():
        return default
    raw = p.read_text(encoding="utf-8", errors="ignore").strip()
    if not raw:
        return default
    try:
        # Handle `gh api --paginate` concatenated JSON arrays (`[...][...]`)
        dec = json.JSONDecoder()
        idx = 0
        out = None
        while idx < len(raw):
            obj, end = dec.raw_decode(raw, idx)
            if out is None:
                out = obj
            elif isinstance(out, list) and isinstance(obj, list):
                out.extend(obj)
            idx = end
            while idx < len(raw) and raw[idx].isspace():
                idx += 1
        return out if out is not None else default
    except Exception:
        return default

reg = load_json("registry.json", {})
via = (tmp / "registry.via").read_text(encoding="utf-8").strip() if (tmp / "registry.via").exists() else ""
releases = load_json("releases.json", [])
repo = load_json("repo.json", {})
views = load_json("views.json", {})
clones = load_json("clones.json", {})
referrers = load_json("referrers.json", [])

total_dmg = total_zip = total_sha = 0
per_rel = []
for r in releases:
    if not isinstance(r, dict) or r.get("draft"):
        continue
    dmg = sum(int(a.get("download_count") or 0) for a in r.get("assets", []) if str(a.get("name", "")).lower().endswith(".dmg"))
    zp = sum(int(a.get("download_count") or 0) for a in r.get("assets", []) if str(a.get("name", "")).lower().endswith(".zip"))
    sha = sum(int(a.get("download_count") or 0) for a in r.get("assets", []) if a.get("name") == "SHA256SUMS.txt")
    total_dmg += dmg
    total_zip += zp
    total_sha += sha
    per_rel.append({
        "tag": r.get("tag_name", ""),
        "published_at": str(r.get("published_at", ""))[:10],
        "dmg": dmg,
        "zip": zp,
        "installers": dmg + zp,
    })

summary = {
    "unique_guardians": reg.get("total"),
    "legacy_baseline": reg.get("legacy_baseline"),
    "live_devices": reg.get("live_devices"),
    "next_serial": reg.get("next_serial"),
    "registry_via": via or None,
    "github": {
        "stars": repo.get("stargazers_count"),
        "forks": repo.get("forks_count"),
        "releases_count": len(per_rel),
        "total_installers": total_dmg + total_zip,
        "total_dmg": total_dmg,
        "total_zip": total_zip,
        "views_14d": views.get("count"),
        "unique_visitors_14d": views.get("uniques"),
        "clones_14d": clones.get("count"),
        "unique_cloners_14d": clones.get("uniques"),
        "referrers_14d": referrers[:5] if isinstance(referrers, list) else [],
        "recent_releases": per_rel[:6],
    },
}

if json_mode:
    print(json.dumps(summary, ensure_ascii=False, indent=2))
    sys.exit(0)

B, G, C, D, Y, R = "\033[1m", "\033[32m", "\033[36m", "\033[2m", "\033[33m", "\033[0m"
print(f"\n{B}🛡️  Claude Shield · 实时用户与下载看板{R}")
print(f"{D}{'─' * 56}{R}")

if isinstance(summary["unique_guardians"], int):
    nxt = summary["next_serial"]
    base = summary.get("legacy_baseline")
    live = summary.get("live_devices")
    extra = f"历史 {base} + v4.5.2+ 去重设备 {live} 台 · " if isinstance(base, int) and base > 0 else ""
    print(f"  {B}官网实时守护者总数{R}:             {G}{B}{summary['unique_guardians']}{R} 位  {D}({extra}下一编号 NO.{nxt:04d} · via {via}){R}")
else:
    print(f"  {B}官网实时守护者总数{R}:             {Y}暂不可达{R}")

gh = summary["github"]
print(f"  {B}GitHub 安装包累计下载{R}:          {C}{B}{gh['total_installers']}{R} 次  {D}(.dmg {gh['total_dmg']} + .zip {gh['total_zip']} · 共 {gh['releases_count']} 个版本){R}")
if gh["stars"] is not None:
    print(f"  {B}GitHub Stars / Forks{R}:           {B}{gh['stars']}{R} ★  /  {gh['forks']} forks")
if gh["unique_visitors_14d"] is not None:
    print(f"  {B}近 14 天独立访客 / 浏览{R}:        {B}{gh['unique_visitors_14d']}{R} 人  /  {gh['views_14d']} 次")
if gh["unique_cloners_14d"] is not None:
    print(f"  {B}近 14 天独立克隆 / 次数{R}:        {B}{gh['unique_cloners_14d']}{R} 人  /  {gh['clones_14d']} 次")

if gh["recent_releases"]:
    print(f"\n{B}最近 6 个版本下载明细{R}")
    print(f"  {D}{'版本':<10} {'日期':<12} {'DMG':>5} {'ZIP':>5} {'合计':>6}{R}")
    for rel in gh["recent_releases"]:
        print(f"  {rel['tag']:<10} {rel['published_at']:<12} {rel['dmg']:>5} {rel['zip']:>5} {B}{rel['installers']:>6}{R}")

if gh["referrers_14d"]:
    refs = ", ".join(f"{x.get('referrer')} ({x.get('uniques')} UV)" for x in gh["referrers_14d"])
    print(f"\n  {D}近 14 天来源: {refs}{R}")
print("")
PYEOF
