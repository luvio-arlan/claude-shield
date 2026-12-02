# Claude Shield Windows release

Run from a Windows x64 checkout that includes `windows/app/src-tauri/Cargo.toml`.

## Prerequisites

- PowerShell 7 or Windows PowerShell 5.1.
- Rust with `x86_64-pc-windows-msvc`, Visual Studio C++ Build Tools, and the Windows SDK.
- Node.js and pnpm on `PATH`; use a pnpm version compatible with the checked-in lockfile.
- NSIS 3 (Unicode, with its stock plugins) with `makensis.exe` on `PATH`.

## Build

From the repository root:

```powershell
.\windows\installer\build-release.ps1
# Optional release version override:
.\windows\installer\build-release.ps1 -Version 4.5.8
```

The default version comes from `core/Cargo.toml`. `dist/` receives
`Claude-Shield-v<VERSION>-Windows-x64-Setup.exe`, a same-version portable `.zip`
containing `windows-staging/`, and `SHA256SUMS-Windows.txt`. Setup is capped at
25 MiB after signing. Publish the two artifacts listed in the checksum manifest.

## Optional signing

- **Authenticode:** put the Windows SDK's `signtool.exe` on `PATH`. Set
  `WINDOWS_SIGN_THUMBPRINT` to the certificate thumbprint in `CurrentUser\My`.
  `WINDOWS_SIGN_TIMESTAMP_URL` defaults to `http://timestamp.digicert.com`.
- **Azure Trusted Signing:** use an authenticated Azure identity and put the
  matching Windows SDK `signtool.exe` on `PATH`. Set `WINDOWS_AZURE_SIGN_METADATA`
  to the metadata JSON path. Set `WINDOWS_AZURE_SIGN_DLIB` to the signing client
  DLL path if `Azure.CodeSigning.Dlib.dll` is not beside SignTool.

Set only one signing method. With neither set, the build is unsigned. Every
requested signature must verify before the build publishes either artifact.

Setup needs administrator rights. If WebView2 is absent, install Microsoft's
Evergreen Runtime and rerun Setup. For `/S`, exit code `2` means WebView2 is missing.
The portable ZIP requires WebView2 too; extracting it does not register the firewall service.
