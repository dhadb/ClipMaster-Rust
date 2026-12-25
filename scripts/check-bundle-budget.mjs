#!/usr/bin/env node
// Bundle budget gate for ClipMaster-Rust.
//
// Runs after `vite build` and inspects dist/assets/*.js (the minified,
// uncompressed ESM output). It fails the build when:
//
//   1. The entry chunk (the module Vite wires into index.html) exceeds the
//      entry budget (default 200 kB uncompressed), or
//   2. recharts / its d3 stack leaked into the entry chunk instead of living
//      in a separate, lazily-loaded "charts" chunk.
//
// Zero dependencies (plain Node, ESM). Reads dist/ only — no bundler import.
//
// Usage:
//   node scripts/check-bundle-budget.mjs            # after `pnpm run build`
//   node scripts/check-bundle-budget.mjs --dir dist

import { readFileSync, readdirSync, statSync, existsSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = join(dirname(fileURLToPath(import.meta.url)), "..");

// Uncompressed size ceiling for the entry chunk, in bytes.
const ENTRY_BUDGET_BYTES = 200 * 1024; // 200 kB

// Signatures that prove recharts (or its d3 stack) was bundled into a chunk.
// These identifiers are emitted by the minified recharts/d3 builds and are a
// reliable marker of the charting stack being present in that chunk.
const CHARTS_MARKERS = [
  "recharts",
  "d3-scale",
  "d3-shape",
  "victory-vendor",
];

function fail(message) {
  console.error(`::error::${message}`);
  console.error(`\nBundle budget check failed: ${message}`);
  process.exit(1);
}

function parseArgs(argv) {
  const dirIdx = argv.indexOf("--dir");
  if (dirIdx !== -1 && argv[dirIdx + 1]) return argv[dirIdx + 1];
  return join(repoRoot, "dist");
}

function readDistAssets(distDir) {
  if (!existsSync(distDir)) {
    fail(`dist directory not found at ${distDir} — run \`pnpm run build\` first.`);
  }
  const assetsDir = join(distDir, "assets");
  if (!existsSync(assetsDir)) {
    fail(`assets directory not found at ${assetsDir} — build output looks incomplete.`);
  }
  const files = readdirSync(assetsDir).filter((name) => name.endsWith(".js"));
  if (files.length === 0) {
    fail(`no JavaScript chunks found in ${assetsDir} — build output looks empty.`);
  }
  return files.map((name) => {
    const abs = join(assetsDir, name);
    return {
      name,
      rel: relative(distDir, abs).replace(/\\/g, "/"),
      abs,
      bytes: statSync(abs).size,
    };
  });
}

// Find the entry chunk by following the <script type="module" src=...> in
// index.html that points at dist/assets/*.js.
function findEntryChunk(distDir, chunks) {
  const indexPath = join(distDir, "index.html");
  if (!existsSync(indexPath)) {
    fail(`index.html not found at ${indexPath} — build output looks incomplete.`);
  }
  const html = readFileSync(indexPath, "utf8");
  const match = html.match(/<script[^>]+src="([^"]+\.js)"[^>]*>/i);
  if (!match) {
    fail("could not locate the entry <script src> in dist/index.html.");
  }
  // src looks like "/assets/index-XXXX.js" or "./assets/index-XXXX.js".
  const srcPath = match[1].replace(/^\.?\//, "");
  const entryName = srcPath.split("/").pop();
  const entry = chunks.find((c) => c.name === entryName);
  if (!entry) {
    fail(
      `entry script "${entryName}" referenced by index.html was not found in dist/assets.`,
    );
  }
  return entry;
}

function chunkContainsAnyMarker(chunk, markers) {
  const source = readFileSync(chunk.abs, "utf8");
  return markers.filter((marker) => source.includes(marker));
}

function kb(bytes) {
  return `${(bytes / 1024).toFixed(2)} kB`;
}

function main() {
  const distDir = parseArgs(process.argv.slice(2));
  const chunks = readDistAssets(distDir);

  console.log("Bundle chunks (uncompressed):");
  for (const chunk of [...chunks].sort((a, b) => b.bytes - a.bytes)) {
    console.log(`  ${chunk.rel}: ${kb(chunk.bytes)}`);
  }

  const entry = findEntryChunk(distDir, chunks);
  console.log(`\nEntry chunk: ${entry.rel} (${kb(entry.bytes)})`);
  console.log(`Entry budget: ${kb(ENTRY_BUDGET_BYTES)}`);

  let failed = false;

  // 1. Entry size ceiling.
  if (entry.bytes > ENTRY_BUDGET_BYTES) {
    console.error(
      `::error::Entry chunk ${entry.rel} is ${kb(entry.bytes)}, over the ${kb(ENTRY_BUDGET_BYTES)} budget.`,
    );
    failed = true;
  }

  // 2. recharts must not be in the entry chunk.
  const leakedIntoEntry = chunkContainsAnyMarker(entry, CHARTS_MARKERS);
  if (leakedIntoEntry.length > 0) {
    console.error(
      `::error::recharts/d3 code found in the entry chunk (${leakedIntoEntry.join(", ")}). ` +
        `Charts must stay in a separate, lazily-loaded chunk.`,
    );
    failed = true;
  }

  // 3. A dedicated charts chunk must exist (when recharts is part of the app).
  const chartsChunks = chunks.filter(
    (c) => c.name !== entry.name && chunkContainsAnyMarker(c, CHARTS_MARKERS).length > 0,
  );
  if (chartsChunks.length === 0) {
    console.error(
      "::error::no separate charts chunk containing recharts was found — " +
        "recharts may have been tree-shaken away or merged into the entry.",
    );
    failed = true;
  } else {
    for (const charts of chartsChunks) {
      console.log(`Charts chunk: ${charts.rel} (${kb(charts.bytes)}) — separate from entry. OK`);
    }
  }

  if (failed) {
    process.exit(1);
  }

  console.log(
    `\nOK: entry ${kb(entry.bytes)} <= ${kb(ENTRY_BUDGET_BYTES)} and recharts is isolated in a separate chunk.`,
  );
}

main();
