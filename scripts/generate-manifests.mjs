#!/usr/bin/env node
// Generates Scoop and Winget (schema 1.6.0) package manifests for a release.
// Zero dependencies (Node ESM only).
//
// Usage:
//   node scripts/generate-manifests.mjs --version 2.1.3 --checksums dist-release/checksums.sha256 --out dist-release/manifests

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const REPO = 'dhadb/ClipMaster-Rust'
const PACKAGE_ID = 'dhadb.ClipMasterRust'

function parseArgs(argv) {
  const args = {}
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i].startsWith('--') && i + 1 < argv.length) {
      args[argv[i].slice(2)] = argv[i + 1]
      i += 1
    }
  }
  return args
}

function findHash(text, filename) {
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim()
    if (!line) continue
    const m = line.match(/^([a-fA-F0-9]{64})\s+\*?(.+)$/)
    if (m && m[2].trim().toLowerCase() === filename.toLowerCase()) {
      return m[1].toUpperCase()
    }
  }
  return null
}

function main() {
  const args = parseArgs(process.argv.slice(2))
  const version = (args.version || '').replace(/^v/i, '').trim()
  const checksumsPath = args.checksums
  const outDir = args.out

  if (!/^\d+\.\d+\.\d+/.test(version) || !checksumsPath || !outDir) {
    console.error(
      'Usage: node scripts/generate-manifests.mjs --version <x.y.z> --checksums <path> --out <dir>',
    )
    process.exit(1)
  }

  const checksums = readFileSync(checksumsPath, 'utf8')
  const setupName = `ClipMaster_${version}_x64-setup.exe`
  const portableName = `ClipMaster_${version}_x64-portable.exe`
  const setupHash = findHash(checksums, setupName)
  const portableHash = findHash(checksums, portableName)

  if (!setupHash || !portableHash) {
    console.error(
      `Missing SHA-256 entry in ${checksumsPath} (setup=${Boolean(setupHash)}, portable=${Boolean(portableHash)})`,
    )
    process.exit(1)
  }

  const baseUrl = `https://github.com/${REPO}/releases/download/v${version}`
  const scoopDir = join(outDir, 'scoop')
  const wingetDir = join(outDir, 'winget')
  mkdirSync(scoopDir, { recursive: true })
  mkdirSync(wingetDir, { recursive: true })

  // 1. Scoop manifest (true portable mode via portable.flag + persisted portable-data)
  const scoopManifest = {
    version,
    description:
      'Local-first Windows privacy clipboard manager with offline OCR, redaction, text expander, Windows Hello vault, zero-cloud sync, and CLI (Rust + Tauri v2)',
    homepage: `https://github.com/${REPO}`,
    license: 'MIT',
    architecture: {
      '64bit': {
        url: `${baseUrl}/${portableName}#/clipmaster-rust.exe`,
        hash: portableHash.toLowerCase(),
      },
    },
    pre_install: [
      'New-Item -Path "$dir\\portable.flag" -ItemType File -Force | Out-Null',
    ],
    persist: 'portable-data',
    shortcuts: [['clipmaster-rust.exe', 'ClipMaster']],
    checkver: { github: `https://github.com/${REPO}` },
    autoupdate: {
      architecture: {
        '64bit': {
          url: `https://github.com/${REPO}/releases/download/v$version/ClipMaster_$version_x64-portable.exe#/clipmaster-rust.exe`,
        },
      },
    },
  }
  writeFileSync(
    join(scoopDir, 'clipmaster-rust.json'),
    `${JSON.stringify(scoopManifest, null, 2)}\n`,
    'utf8',
  )

  // 2. Winget multi-file manifest (schema 1.6.0)
  const versionYaml = [
    `PackageIdentifier: ${PACKAGE_ID}`,
    `PackageVersion: ${version}`,
    'DefaultLocale: en-US',
    'ManifestType: version',
    'ManifestVersion: 1.6.0',
    '',
  ].join('\n')

  const installerYaml = [
    `PackageIdentifier: ${PACKAGE_ID}`,
    `PackageVersion: ${version}`,
    'InstallerType: nullsoft',
    'Scope: user',
    'InstallModes:',
    '  - interactive',
    '  - silent',
    'UpgradeBehavior: install',
    'Installers:',
    '  - Architecture: x64',
    `    InstallerUrl: ${baseUrl}/${setupName}`,
    `    InstallerSha256: ${setupHash}`,
    'ManifestType: installer',
    'ManifestVersion: 1.6.0',
    '',
  ].join('\n')

  const localeEnYaml = [
    `PackageIdentifier: ${PACKAGE_ID}`,
    `PackageVersion: ${version}`,
    'PackageLocale: en-US',
    'Publisher: dhadb',
    `PublisherUrl: https://github.com/${REPO}`,
    'PackageName: ClipMaster Rust',
    `PackageUrl: https://github.com/${REPO}`,
    'License: MIT',
    `LicenseUrl: https://github.com/${REPO}/blob/main/LICENSE`,
    'ShortDescription: Local-first privacy clipboard manager for Windows with offline OCR, redaction, text expander, vault, zero-cloud sync, and CLI.',
    'Tags:',
    '  - clipboard',
    '  - privacy',
    '  - ocr',
    '  - text-expander',
    '  - qr-code',
    '  - encryption',
    '  - productivity',
    '  - tauri',
    'ManifestType: defaultLocale',
    'ManifestVersion: 1.6.0',
    '',
  ].join('\n')

  const localeZhYaml = [
    `PackageIdentifier: ${PACKAGE_ID}`,
    `PackageVersion: ${version}`,
    'PackageLocale: zh-CN',
    'Publisher: dhadb',
    `PublisherUrl: https://github.com/${REPO}`,
    'PackageName: ClipMaster Rust',
    `PackageUrl: https://github.com/${REPO}`,
    'License: MIT',
    `LicenseUrl: https://github.com/${REPO}/blob/main/LICENSE`,
    'ShortDescription: 轻量级 Windows 本地隐私剪贴板管理器（离线 OCR/打码、全局文本扩展、Windows Hello 保险箱、零云端同步与 CLI）。',
    'ManifestType: locale',
    'ManifestVersion: 1.6.0',
    '',
  ].join('\n')

  writeFileSync(join(wingetDir, `${PACKAGE_ID}.yaml`), versionYaml, 'utf8')
  writeFileSync(join(wingetDir, `${PACKAGE_ID}.installer.yaml`), installerYaml, 'utf8')
  writeFileSync(join(wingetDir, `${PACKAGE_ID}.locale.en-US.yaml`), localeEnYaml, 'utf8')
  writeFileSync(join(wingetDir, `${PACKAGE_ID}.locale.zh-CN.yaml`), localeZhYaml, 'utf8')

  console.log(`Generated Scoop and Winget manifests for v${version} in ${outDir}`)
}

main()
