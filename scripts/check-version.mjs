#!/usr/bin/env node
// Version consistency checker for ClipMaster-Rust.
//
// Reads and cross-checks the version declared in:
//   - package.json                                  (frontend / npm)
//   - src-tauri/Cargo.toml   [package] version      (Rust crate)
//   - src-tauri/Cargo.lock   version of clipmaster-rust
//   - src-tauri/tauri.conf.json                     (Tauri bundle)
//   - the optional tag argument (e.g. "v2.1.2"), compared with the leading "v" stripped
//
// Zero dependencies (plain Node, ESM). Exits non-zero with a clear message on mismatch.
//
// Usage:
//   node scripts/check-version.mjs            # compare manifests only
//   node scripts/check-version.mjs v2.1.2     # also require the tag to match

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = join(dirname(fileURLToPath(import.meta.url)), "..");

function readText(relPath) {
  const abs = join(repoRoot, relPath);
  try {
    return readFileSync(abs, "utf8");
  } catch (err) {
    fail(`Could not read ${relPath}: ${err.message}`);
  }
}

function fail(message) {
  console.error(`::error::${message}`);
  console.error(`\nVersion check failed: ${message}`);
  process.exit(1);
}

// Extract the version declared inside the [package] table of a Cargo.toml.
function cargoTomlVersion(text, relPath) {
  const lines = text.split(/\r?\n/);
  let inPackage = false;
  for (const line of lines) {
    const trimmed = line.trim();
    if (trimmed.startsWith("[")) {
      // Any new table header ends the [package] section.
      inPackage = trimmed === "[package]";
      continue;
    }
    if (inPackage) {
      const m = trimmed.match(/^version\s*=\s*"([^"]+)"/);
      if (m) return m[1];
    }
  }
  fail(`No [package] version found in ${relPath}`);
}

// Extract the version of a named package from a Cargo.lock file.
function cargoLockVersion(text, pkgName, relPath) {
  const blocks = text.split(/\[\[package\]\]/).slice(1);
  for (const block of blocks) {
    const nameMatch = block.match(/^\s*name\s*=\s*"([^"]+)"/m);
    if (nameMatch && nameMatch[1] === pkgName) {
      const versionMatch = block.match(/^\s*version\s*=\s*"([^"]+)"/m);
      if (versionMatch) return versionMatch[1];
      fail(`Package "${pkgName}" in ${relPath} has no version field`);
    }
  }
  fail(`Package "${pkgName}" not found in ${relPath}`);
}

function stripLeadingV(value) {
  return value.replace(/^v/i, "");
}

function main() {
  const tagArg = process.argv[2];

  const packageJson = JSON.parse(readText("package.json"));
  const tauriConf = JSON.parse(readText("src-tauri/tauri.conf.json"));
  const cargoTomlVersionValue = cargoTomlVersion(
    readText("src-tauri/Cargo.toml"),
    "src-tauri/Cargo.toml",
  );
  const cargoLockVersionValue = cargoLockVersion(
    readText("src-tauri/Cargo.lock"),
    "clipmaster-rust",
    "src-tauri/Cargo.lock",
  );

  const sources = [
    ["package.json", packageJson.version],
    ["src-tauri/Cargo.toml [package]", cargoTomlVersionValue],
    ["src-tauri/Cargo.lock (clipmaster-rust)", cargoLockVersionValue],
    ["src-tauri/tauri.conf.json", tauriConf.version],
  ];

  for (const [label, value] of sources) {
    if (!value) fail(`${label} does not declare a version`);
  }

  console.log("Declared versions:");
  for (const [label, value] of sources) console.log(`  ${label}: ${value}`);

  const expected = sources[0][1];
  const mismatches = sources.filter(([, value]) => value !== expected);
  if (mismatches.length > 0) {
    const detail = mismatches.map(([label, value]) => `  ${label} = ${value}`).join("\n");
    fail(
      `Version mismatch across manifests (expected ${expected} from package.json):\n${detail}`,
    );
  }

  if (tagArg !== undefined) {
    const tagVersion = stripLeadingV(tagArg.trim());
    console.log(`Tag argument: ${tagArg} (normalized: ${tagVersion})`);
    if (tagVersion !== expected) {
      fail(
        `Tag "${tagArg}" does not match manifest version ${expected} ` +
          `(expected tag v${expected})`,
      );
    }
  }

  console.log(`\nOK: all versions are consistent at ${expected}${tagArg ? ` (tag ${tagArg})` : ""}.`);
}

main();
