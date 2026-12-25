# Distribution & Code Signing Guide / 分发与代码签名指南

## 1. Windows Code Signing / Windows 代码签名

`ClipMaster Rust` uses low-level Windows APIs (`WH_KEYBOARD_LL`, `SendInput`) for the paste queue, global text expander, and quick paste. Unsigned installers may trigger Windows SmartScreen warnings.

`.github/workflows/release.yml` includes **conditional** Authenticode signing via Tauri v2's `signCommand` ([scripts/sign-windows.ps1](../scripts/sign-windows.ps1)), so both the inner `clipmaster-rust.exe` (before NSIS packing) and the final `x64-setup.exe` installer are signed automatically once you add these repository secrets:

| Secret                  | Description                                    |
| ----------------------- | ---------------------------------------------- |
| `SIGNING_CERT_BASE64`   | Base64-encoded `.pfx` code-signing certificate |
| `SIGNING_CERT_PASSWORD` | Password for the `.pfx` certificate            |

### Step-by-Step Checklist: SignPath Foundation (Free for OSS)

1. Confirm this repository is public, MIT-licensed, and has reproducible GitHub Actions builds (`.github/workflows/release.yml`).
2. Apply at https://signpath.org with repository URL `https://github.com/dhadb/ClipMaster-Rust`, describing the project as a local-first privacy clipboard utility.
3. Once approved, create a signing policy and artifact configuration matching `ClipMaster_*_x64-setup.exe` and `ClipMaster_*_x64-portable.exe`.
4. Add the GitHub App / OIDC token secret (`SIGNPATH_API_TOKEN`) to repository secrets and wire the SignPath GitHub Action step before checksum generation (so `checksums.sha256` hashes the signed binaries).
5. Approve the first tagged release in the SignPath dashboard and verify Authenticode signature with `signtool verify /pa`.

### Step-by-Step Checklist: Azure Trusted Signing

1. Create an Azure Trusted Signing Account (~$9.99/month) and complete individual/organization identity validation.
2. Create a Certificate Profile (Public Trust) and note the Endpoint, Account Name, and Certificate Profile Name.
3. Configure federated credentials (OIDC) or a Service Principal with `Trusted Signing Certificate Profile Signer` role.
4. Add the signing secrets to GitHub Actions and invoke `azure/trusted-signing-action` on the built EXE and NSIS setup installer before generating `checksums.sha256`.
5. Run `Get-AuthenticodeSignature <exe>` locally to confirm `Status: Valid` and timestamp counter-signature.

When signing secrets are unset, `release.yml` cleanly skips signing and continues producing SHA-256 checksums.

---

## 2. Scoop Bucket Distribution / Scoop 分发

Each release workflow generates `dist-release/manifests/scoop/clipmaster-rust.json` with:

- True portable mode (`portable.flag` created automatically on install)
- Bundled `clipmaster-cli.exe` exposed via Scoop `bin`
- Multi-architecture support (`64bit` x64 + `arm64` Windows ARM64)
- Persistent encrypted storage (`persist: "portable-data"`)
- `checkver` & `autoupdate` pointing at GitHub Releases

### Setup Checklist

1. Create a public GitHub repository named `scoop-bucket` (e.g. `https://github.com/dhadb/scoop-bucket`) with a `bucket/` folder.
2. Copy `dist-release/manifests/scoop/clipmaster-rust.json` from the release artifacts into `bucket/clipmaster-rust.json` and commit to `main`.
3. (Optional) Enable Scoop's `excavator` GitHub Action workflow in the bucket repo so `checkver` + `autoupdate` open version bump PRs automatically after every GitHub Release.
4. Users install and upgrade via:

```powershell
scoop bucket add clipmaster https://github.com/dhadb/scoop-bucket
scoop install clipmaster-rust
scoop update clipmaster-rust
```

---

## 3. Winget Distribution / Winget 分发

Each release workflow generates a 4-file Winget 1.6.0 manifest set in `dist-release/manifests/winget/`:

- `dhadb.ClipMasterRust.yaml`
- `dhadb.ClipMasterRust.installer.yaml`
- `dhadb.ClipMasterRust.locale.en-US.yaml`
- `dhadb.ClipMasterRust.locale.zh-CN.yaml`

### Setup Checklist

1. Fork `microsoft/winget-pkgs` under your GitHub account.
2. Create a fine-grained GitHub Personal Access Token (PAT) with `Contents: Read & Write` and `Pull requests: Read & Write` scoped to your `winget-pkgs` fork.
3. Add the PAT as repository secret `WINGET_TOKEN` in `dhadb/ClipMaster-Rust`.
4. Submit the initial manifest set manually once (`wingetcreate.exe submit --token <PAT> dist-release/manifests/winget`) and wait for Microsoft validation CI to pass.
5. For every subsequent **published** GitHub Release (never unpublished drafts), `release.yml` automatically submits the new version via `wingetcreate.exe submit`.
6. Once merged into `winget-pkgs`, users install and upgrade via:

```powershell
winget install dhadb.ClipMasterRust
winget upgrade dhadb.ClipMasterRust
```
