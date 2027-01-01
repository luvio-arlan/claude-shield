#!/usr/bin/env bash
# Gate, tag and push, then verify and independently sign the cloud build.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
cd "${REPO_ROOT}"

DRY_RUN=0
ALLOW_BRANCH=0
VERSION=""

for arg in "$@"; do
  case "${arg}" in
    --dry-run) DRY_RUN=1 ;;
    --allow-branch) ALLOW_BRANCH=1 ;;
    -h|--help)
      echo "Usage: ./scripts/release.sh <X.Y.Z> [--dry-run] [--allow-branch]"
      exit 0
      ;;
    *)
      if [[ -z "${VERSION}" ]]; then
        VERSION="${arg}"
      else
        echo "❌ Unexpected argument: ${arg}" >&2
        exit 1
      fi
      ;;
  esac
done

if [[ ! "${VERSION}" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "❌ Usage: ./scripts/release.sh <X.Y.Z> [--dry-run] [--allow-branch]" >&2
  exit 1
fi

TAG="v${VERSION}"
BRANCH="$(git rev-parse --abbrev-ref HEAD)"
START_HEAD="$(git rev-parse HEAD)"

if [[ "${BRANCH}" != "main" && ( "${ALLOW_BRANCH}" -eq 0 || "${DRY_RUN}" -eq 0 ) ]]; then
  echo "❌ Release must run from 'main' (current branch: '${BRANCH}'). Pass --allow-branch only for dry-run checks." >&2
  exit 1
fi

if [[ -n "$(git status --porcelain)" ]]; then
  echo "❌ Working tree is not clean. Commit or stash all changes before releasing." >&2
  git status -s >&2
  exit 1
fi

if git rev-parse -q --verify "refs/tags/${TAG}" >/dev/null; then
  echo "❌ Tag '${TAG}' already exists locally. Never rewrite published tags." >&2
  exit 1
fi

REMOTE_TAG="$(git ls-remote --tags origin "refs/tags/${TAG}")"
if [[ -n "$REMOTE_TAG" ]]; then
  echo "❌ Tag '${TAG}' already exists on origin. Never rewrite published tags." >&2
  exit 1
fi

if [[ "${DRY_RUN}" -eq 0 ]]; then
  command -v gh >/dev/null
  gh auth status --hostname github.com >/dev/null
  "${SCRIPT_DIR}/update-signature.sh" check
  python3 -B "${SCRIPT_DIR}/publish_release.py" "$TAG" --preflight
fi

echo "🔢 [1/6] Syncing single-source VERSION -> ${VERSION}..."
python3 "${SCRIPT_DIR}/sync-version.py" "${VERSION}"

echo "📝 [2/6] Updating CHANGELOG.md for ${TAG}..."
python3 "${SCRIPT_DIR}/gen-changelog.py" "${VERSION}"

echo "🛡️  [3/6] Running full quality gate..."
"${SCRIPT_DIR}/check.sh"

if [[ "${DRY_RUN}" -eq 1 ]]; then
  echo "🧪 [dry-run] Release checks passed. Diff summary (not committed/tagged/pushed):"
  git status -s
  exit 0
fi

echo "🏷️  [4/6] Committing (if changed) and creating annotated tag ${TAG}..."
# Do not accidentally publish unrelated files created during the gate.
if [[ "$(git rev-parse HEAD)" != "$START_HEAD" || "$(git rev-parse --abbrev-ref HEAD)" != "$BRANCH" ]] || ! git diff --cached --quiet; then
  echo "❌ The current commit, branch or index changed during release." >&2
  exit 1
fi
git add -- VERSION CHANGELOG.md README.md design/tokens.json app/Sources/State/AppVersion.swift \
    core/Cargo.toml core/Cargo.lock mobile/core-ffi/Cargo.toml mobile/core-ffi/Cargo.lock \
    mobile/android/app/build.gradle.kts mobile/ios/project.yml
if ! git diff --quiet || [[ -n "$(git ls-files --others --exclude-standard)" ]]; then
  echo "❌ Unexpected changes during release. Inspect git status before retrying." >&2
  exit 1
fi
if ! git diff --cached --quiet; then
  git commit -m "chore(release): ${TAG}"
fi
NOTES_FILE="$(mktemp "${TMPDIR:-/tmp}/shield-release-notes.XXXXXX")"
trap 'rm -f "${NOTES_FILE}"' EXIT
python3 "${SCRIPT_DIR}/gen-changelog.py" "${VERSION}" --extract > "${NOTES_FILE}"
git tag -a "${TAG}" -F "${NOTES_FILE}"

echo "🚀 [5/6] Pushing ${BRANCH} and tag ${TAG} to origin..."
git push --atomic origin "refs/heads/${BRANCH}" "refs/tags/${TAG}"

echo "🔏 [6/6] Waiting for verified cloud artifacts. To resume, run ./scripts/shield.sh publish ${VERSION}"
exec python3 -B "${SCRIPT_DIR}/publish_release.py" "$TAG" --wait
