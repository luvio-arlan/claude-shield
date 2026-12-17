# Release, Signing & Rollback

> Version SSOT: [`VERSION`](../VERSION) (`python3 scripts/sync-version.py <X.Y.Z>` / `--check`).

## Release Command
Run on a clean `main` branch (tags are immutable; never rewrite or force-push published tags):

```bash
./scripts/shield.sh release <X.Y.Z>
./scripts/release.sh <X.Y.Z> --dry-run --allow-branch
```

- **Local Packaging Prerequisites**: macOS requires Rust (`rust-toolchain.toml`) + Xcode CLT (`./scripts/shield.sh build`); Windows x64 requires Rust (`x86_64-pc-windows-msvc`), VS C++ Build Tools, Node 22 + pnpm, and NSIS 3 (`.\windows\installer\build-release.ps1`). Windows Setup/ZIP require WebView2 (silent `/S` exits `2` if missing; portable ZIP omits the WFP service).
- **CI Matrix (`.github/workflows/release.yml`)**: draft release → macOS + Windows builds & live smoke tests → auto-publish only when all 6 assets (`dmg`, `macOS.zip`, `SHA256SUMS.txt`, `Setup.exe`, `Windows.zip`, `SHA256SUMS-Windows.txt`) exist.

## Optional Signing & Notarization (Fail-Closed)
Without secrets, macOS uses ad-hoc signing and Windows ships unsigned (both enforce SHA-256 verification). Setting any secret enables fail-closed signing/notarization:

| Platform | GitHub Secrets / Local Env | Purpose |
|---|---|---|
| macOS | `APPLE_DEV_CERT_B64`, `APPLE_DEV_CERT_PASS`, `APPLE_SIGN_IDENTITY` (local: `SHIELD_SIGN_IDENTITY`) | Developer ID inside-out Hardened Runtime signing |
| macOS | `APPLE_NOTARY_KEY_B64`, `APPLE_NOTARY_KEY_ID`, `APPLE_NOTARY_ISSUER_ID` (local: `SHIELD_NOTARY_PROFILE`) | `notarytool submit --wait` → `stapler` → `spctl` |
| Windows | `WINDOWS_SIGN_THUMBPRINT` (+ optional `WINDOWS_SIGN_TIMESTAMP_URL`) or `WINDOWS_AZURE_SIGN_METADATA` (+ `WINDOWS_AZURE_SIGN_DLIB`) | Authenticode / Azure Trusted Signing |

## Verification & Rollback
```bash
TMP="$(mktemp -d)" && gh release download v<X.Y.Z> -D "$TMP"
(cd "$TMP" && shasum -a 256 -c SHA256SUMS.txt && shasum -a 256 -c SHA256SUMS-Windows.txt) && rm -rf "$TMP"
```
- **Draft failure**: delete draft (`gh release delete vX.Y.Z`), fix on `main`, release `vX.Y.(Z+1)`.
- **Post-release regression**: restore previous Latest (`gh release edit v<prev> --latest`), mark broken tag prerelease, `git revert` + add regression test on `main`, then release `vX.Y.(Z+1)`.
