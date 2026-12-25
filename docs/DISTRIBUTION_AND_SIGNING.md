# Distribution & Code Signing Guide / 分发与代码签名指南

## 1. Windows Code Signing / Windows 代码签名

`ClipMaster Rust` uses low-level Windows APIs (`WH_KEYBOARD_LL`, `SendInput`) for the paste queue and quick paste. Unsigned installers may trigger Windows SmartScreen warnings.

`.github/workflows/release.yml` includes **conditional** Authenticode signing via Tauri v2's `signCommand` ([scripts/sign-windows.ps1](../scripts/sign-windows.ps1)), so both the inner `clipmaster-rust.exe` (before NSIS packing) and the final `x64-setup.exe` installer are signed automatically once you add these repository secrets:

| Secret                  | Description                                    |
| ----------------------- | ---------------------------------------------- |
| `SIGNING_CERT_BASE64`   | Base64-encoded `.pfx` code-signing certificate |
| `SIGNING_CERT_PASSWORD` | Password for the `.pfx` certificate            |

### Recommended Free / Low-Cost Options

- **SignPath Foundation (free for OSS)**: Apply at https://signpath.org with this public GitHub repository; approve signing requests via GitHub Releases workflow integration.
- **Azure Trusted Signing**: Managed cloud signing (~$9.99/month) with native `azure/trusted-signing-action` integration for `signtool` / RFC 3161 timestamps.

When the secrets above are unset, `release.yml` cleanly skips signing and continues producing SHA-256 checksums.

---

## 2. Scoop Bucket Distribution / Scoop 分发

Each release workflow generates `dist-release/manifests/scoop/clipmaster-rust.json` with:

- True portable mode (`portable.flag` created automatically on install)
- Persistent encrypted storage (`persist: "portable-data"`)
- `checkver` & `autoupdate` pointing at GitHub Releases

Copy that file into your Scoop bucket's `bucket/` directory and users can install via:

```powershell
scoop bucket add clipmaster https://github.com/dhadb/scoop-bucket
scoop install clipmaster-rust
```

---

## 3. Winget Distribution / Winget 分发

Each release workflow generates a 4-file Winget 1.6.0 manifest set in `dist-release/manifests/winget/`:

- `dhadb.ClipMasterRust.yaml`
- `dhadb.ClipMasterRust.installer.yaml`
- `dhadb.ClipMasterRust.locale.en-US.yaml`
- `dhadb.ClipMasterRust.locale.zh-CN.yaml`

To submit automatically when a GitHub Release is **published** (never on unpublished drafts) via `wingetcreate.exe submit`, configure the repository secret `WINGET_TOKEN` (a fine-grained GitHub PAT with PR permission on your fork of `microsoft/winget-pkgs`).
