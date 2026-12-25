/* global console, fetch, process, setTimeout */
// Zero-dependency WebView2 E2E smoke suite driven via tauri-driver (W3C WebDriver).
// Usage:
//   node e2e/webview2/smoke.mjs [--app path/to/clipmaster-rust.exe] [--port 4444]
// Requires `tauri-driver` and `msedgedriver` on PATH (Windows runner).

import { spawn } from 'node:child_process'
import { existsSync } from 'node:fs'
import path from 'node:path'

const args = process.argv.slice(2)
function argValue(flag, fallback) {
  const idx = args.indexOf(flag)
  return idx >= 0 && args[idx + 1] ? args[idx + 1] : fallback
}

const port = Number(argValue('--port', '4444'))
const defaultApp = path.resolve('src-tauri/target/release/clipmaster-rust.exe')
const appPath = path.resolve(argValue('--app', defaultApp))
const baseUrl = `http://127.0.0.1:${port}`

async function wd(method, route, body) {
  const res = await fetch(`${baseUrl}${route}`, {
    method,
    headers: { 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  const text = await res.text()
  let json
  try {
    json = JSON.parse(text)
  } catch {
    json = { value: text }
  }
  if (!res.ok) {
    throw new Error(`WebDriver ${method} ${route} failed (${res.status}): ${text}`)
  }
  return json.value
}

async function waitForDriver(timeoutMs = 15000) {
  const deadline = Date.now() + timeoutMs
  while (Date.now() < deadline) {
    try {
      const res = await fetch(`${baseUrl}/status`)
      if (res.ok) return
    } catch {
      // retry
    }
    await new Promise((r) => setTimeout(r, 250))
  }
  throw new Error(`tauri-driver did not become ready on ${baseUrl} within ${timeoutMs}ms`)
}

async function waitForText(sessionId, needle, timeoutMs = 15000) {
  const deadline = Date.now() + timeoutMs
  while (Date.now() < deadline) {
    const bodyText = await wd('POST', `/session/${sessionId}/execute/sync`, {
      script: 'return document.body ? document.body.innerText : "";',
      args: [],
    })
    if (typeof bodyText === 'string' && bodyText.includes(needle)) {
      return bodyText
    }
    await new Promise((r) => setTimeout(r, 400))
  }
  throw new Error(`Timed out waiting for UI text "${needle}"`)
}

async function main() {
  if (!existsSync(appPath)) {
    throw new Error(`App binary not found at ${appPath}`)
  }

  console.log(`[webview2-e2e] Starting tauri-driver on port ${port} for ${appPath}`)
  const driver = spawn('tauri-driver', ['--port', String(port)], {
    stdio: ['ignore', 'pipe', 'pipe'],
  })
  driver.stdout.on('data', (d) => process.stdout.write(`[driver] ${d}`))
  driver.stderr.on('data', (d) => process.stderr.write(`[driver] ${d}`))

  let sessionId = null
  try {
    await waitForDriver()
    const created = await wd('POST', '/session', {
      capabilities: {
        alwaysMatch: {
          'tauri:options': {
            application: appPath,
            args: ['--portable'],
          },
        },
      },
    })
    sessionId = created.sessionId
    if (!sessionId) throw new Error('WebDriver session did not return a sessionId')

    // 1. Verify main shell renders with ClipMaster brand header.
    await waitForText(sessionId, 'ClipMaster')
    console.log('[webview2-e2e] OK: main window rendered')

    // 2. Open Settings via the header Settings button and verify real settings UI renders.
    const clickedSettings = await wd('POST', `/session/${sessionId}/execute/sync`, {
      script: `
        const btns = Array.from(document.querySelectorAll('button'));
        const s = btns.find((b) => /设置|Settings/i.test(b.getAttribute('aria-label') || ''));
        if (s) s.click();
        return Boolean(s);
      `,
      args: [],
    })
    if (!clickedSettings) throw new Error('Settings button not found in main window')
    await new Promise((r) => setTimeout(r, 900))
    const settingsOk = await wd('POST', `/session/${sessionId}/execute/sync`, {
      script:
        'return /(常规|快捷键|隐私|General|Shortcuts|Privacy)/i.test(document.body ? document.body.innerText : "");',
      args: [],
    })
    if (!settingsOk) throw new Error('Settings panel did not render expected sections')
    console.log('[webview2-e2e] OK: settings navigation smoke passed')

    // 3. Verify Tauri IPC invoke bridge responds cleanly (get_app_version).
    const version = await wd('POST', `/session/${sessionId}/execute/async`, {
      script: `
        const done = arguments[arguments.length - 1];
        if (!window.__TAURI_INTERNALS__ || !window.__TAURI_INTERNALS__.invoke) {
          done({ ok: false, error: 'missing __TAURI_INTERNALS__.invoke' });
          return;
        }
        window.__TAURI_INTERNALS__.invoke('get_app_version')
          .then((v) => done({ ok: true, v }))
          .catch((e) => done({ ok: false, error: String(e) }));
      `,
      args: [],
    })
    if (!version?.ok) {
      throw new Error(`Tauri IPC invoke failed: ${JSON.stringify(version)}`)
    }
    console.log(`[webview2-e2e] OK: IPC get_app_version => ${version.v}`)
  } finally {
    if (sessionId) {
      try {
        await wd('DELETE', `/session/${sessionId}`)
      } catch {
        // ignore cleanup error
      }
    }
    if (process.platform === 'win32' && driver.pid) {
      spawn('taskkill', ['/PID', String(driver.pid), '/T', '/F'], { stdio: 'ignore' })
    } else {
      driver.kill('SIGTERM')
    }
  }
}

main().catch((err) => {
  console.error(`[webview2-e2e] FAILED: ${err.message}`)
  process.exit(1)
})
