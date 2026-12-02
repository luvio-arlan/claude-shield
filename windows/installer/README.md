# Windows release

Needs a Windows x64 checkout, Rust (`x86_64-pc-windows-msvc`) + VS C++ Build Tools + Windows SDK, Node + pnpm, and NSIS 3 (`makensis.exe` on `PATH`).

```powershell
.\windows\installer\build-release.ps1 [-Version x.y.z]   # default: core/Cargo.toml
```

`dist/` receives `Claude-Shield-v<VERSION>-Windows-x64-Setup.exe` (≤ 25 MiB), the portable `.zip`, and `SHA256SUMS-Windows.txt`.

Optional signing (set exactly one; unset = unsigned; every requested signature must verify): `WINDOWS_SIGN_THUMBPRINT` (+ `WINDOWS_SIGN_TIMESTAMP_URL`) for Authenticode, or `WINDOWS_AZURE_SIGN_METADATA` (+ `WINDOWS_AZURE_SIGN_DLIB`) for Azure Trusted Signing.

Setup needs admin and WebView2 (silent `/S` exits `2` when WebView2 is missing). The portable ZIP also needs WebView2 and does not register the firewall service.
