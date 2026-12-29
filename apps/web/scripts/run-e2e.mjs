#!/usr/bin/env node
/**
 * Self-contained PokeStone Full-Stack E2E runner.
 *
 * - Launches pokestone-server on a dedicated port (default 18720) with a temp SQLite DB
 * - Launches Vite dev server on a dedicated port (default 15180) proxied to pokestone-server
 * - Runs Playwright E2E suite (defaults to e2e/full-suite.spec.ts)
 * - Guarantees clean teardown of child processes and temp SQLite files on exit / SIGINT / SIGTERM
 */
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const WEB_DIR = path.resolve(__dirname, '..');
const REPO_ROOT = path.resolve(WEB_DIR, '..', '..');

const SERVER_PORT = Number(process.env.POKESTONE_E2E_SERVER_PORT ?? 18720);
const WEB_PORT = Number(process.env.POKESTONE_E2E_WEB_PORT ?? 15180);
const SERVER_URL = `http://127.0.0.1:${SERVER_PORT}`;
const WEB_URL = `http://127.0.0.1:${WEB_PORT}`;

const tmpDbPath = path.join(
  os.tmpdir(),
  `pokestone-e2e-${process.pid}-${Date.now()}.sqlite3`,
);

const children = [];
let cleanedUp = false;

function killTree(child) {
  if (!child || child.exitCode !== null || !child.pid) return;
  try {
    process.kill(-child.pid, 'SIGTERM');
  } catch {
    try {
      child.kill('SIGTERM');
    } catch {
      // already gone
    }
  }
}

function forceKillTree(child) {
  if (!child || child.exitCode !== null || !child.pid) return;
  try {
    process.kill(-child.pid, 'SIGKILL');
  } catch {
    try {
      child.kill('SIGKILL');
    } catch {
      // already gone
    }
  }
}

function cleanupTempDb() {
  for (const suffix of ['', '-wal', '-shm']) {
    const file = `${tmpDbPath}${suffix}`;
    try {
      if (fs.existsSync(file)) {
        fs.unlinkSync(file);
      }
    } catch {
      // best effort
    }
  }
}

async function cleanup() {
  if (cleanedUp) return;
  cleanedUp = true;

  for (const child of children) {
    killTree(child);
  }

  const deadline = Date.now() + 2500;
  while (Date.now() < deadline) {
    if (children.every((c) => c.exitCode !== null)) break;
    await new Promise((r) => setTimeout(r, 100));
  }

  for (const child of children) {
    forceKillTree(child);
  }

  cleanupTempDb();
}

async function waitForHttp(url, label, timeoutMs = 30_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const res = await fetch(url);
      if (res.ok) return;
    } catch {
      // retry
    }
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(`Timed out waiting for ${label} at ${url}`);
}

function ensureServerBinary() {
  if (process.env.POKESTONE_SERVER_BIN && fs.existsSync(process.env.POKESTONE_SERVER_BIN)) {
    return process.env.POKESTONE_SERVER_BIN;
  }
  const binaryPath = path.join(REPO_ROOT, 'target', 'debug', 'pokestone-server');
  if (fs.existsSync(binaryPath)) {
    return binaryPath;
  }
  console.log('[e2e] Building pokestone-server binary...');
  const build = spawnSync('cargo', ['build', '-p', 'pokestone-server'], {
    cwd: REPO_ROOT,
    stdio: 'inherit',
    env: {
      ...process.env,
      PRO_ALLOW_LOCAL_BUILD: '1',
    },
  });
  if (build.status !== 0) {
    throw new Error(`cargo build -p pokestone-server failed with status ${build.status}`);
  }
  return binaryPath;
}

for (const sig of ['SIGINT', 'SIGTERM']) {
  process.on(sig, async () => {
    await cleanup();
    process.exit(130);
  });
}

async function main() {
  const extraArgs = process.argv.slice(2);
  const specArgs = extraArgs.length > 0 ? extraArgs : ['e2e/full-suite.spec.ts'];

  try {
    const serverBin = ensureServerBinary();

    console.log(`[e2e] Starting pokestone-server on ${SERVER_URL} (db: ${tmpDbPath})`);
    const serverProc = spawn(serverBin, [], {
      cwd: REPO_ROOT,
      detached: true,
      stdio: ['ignore', 'pipe', 'pipe'],
      env: {
        ...process.env,
        POKESTONE_HOST: '127.0.0.1',
        POKESTONE_PORT: String(SERVER_PORT),
        POKESTONE_DB_PATH: tmpDbPath,
        DATABASE_URL: '',
        POKESTONE_STATIC_DIR: '',
        POKESTONE_REGISTER_MAX: process.env.POKESTONE_REGISTER_MAX ?? '500',
        POKESTONE_REGISTER_POW_BITS: process.env.POKESTONE_REGISTER_POW_BITS ?? '0',
        POKESTONE_QUEST_REROLL_COOLDOWN_SECS: process.env.POKESTONE_QUEST_REROLL_COOLDOWN_SECS ?? '0',
        POKESTONE_API_MAX_REQUESTS_PER_MIN: process.env.POKESTONE_API_MAX_REQUESTS_PER_MIN ?? '0',
      },
    });
    children.push(serverProc);
    serverProc.stderr?.on('data', (chunk) => {
      if (process.env.E2E_VERBOSE === '1') {
        process.stderr.write(`[server] ${chunk}`);
      }
    });

    await waitForHttp(`${SERVER_URL}/health`, 'pokestone-server');
    console.log(`[e2e] pokestone-server ready at ${SERVER_URL}`);

    console.log(`[e2e] Starting Vite dev server on ${WEB_URL} -> proxy ${SERVER_URL}`);
    const viteProc = spawn(
      'bunx',
      ['vite', '--host', '127.0.0.1', '--port', String(WEB_PORT), '--strictPort'],
      {
        cwd: WEB_DIR,
        detached: true,
        stdio: ['ignore', 'pipe', 'pipe'],
        env: {
          ...process.env,
          VITE_API_PROXY_TARGET: SERVER_URL,
        },
      },
    );
    children.push(viteProc);
    viteProc.stderr?.on('data', (chunk) => {
      if (process.env.E2E_VERBOSE === '1') {
        process.stderr.write(`[vite] ${chunk}`);
      }
    });

    await waitForHttp(`${WEB_URL}/`, 'Vite web server');
    console.log(`[e2e] Vite web server ready at ${WEB_URL}`);

    const evidenceDir =
      process.env.E2E_EVIDENCE_DIR ?? path.join(WEB_DIR, 'test-results', 'evidence');
    console.log(`[e2e] Running Playwright: playwright test ${specArgs.join(' ')}`);
    const pw = spawn('bunx', ['playwright', 'test', ...specArgs], {
      cwd: WEB_DIR,
      stdio: 'inherit',
      env: {
        ...process.env,
        E2E_BASE_URL: WEB_URL,
        AUTH_E2E_URL: `${WEB_URL}/`,
        SHOP_E2E_URL: `${WEB_URL}/`,
        LOBBY_E2E_URL: `${WEB_URL}/`,
        MATCH_E2E_URL: `${WEB_URL}/`,
        MOCKUP_URL: `${WEB_URL}/mockup`,
        PREVIEW_URL: `${WEB_URL}/?preview=cards`,
        E2E_EVIDENCE_DIR: evidenceDir,
      },
    });

    const exitCode = await new Promise((resolve) => {
      pw.on('exit', (code, signal) => {
        resolve(code ?? (signal ? 1 : 0));
      });
    });

    await cleanup();
    process.exit(exitCode);
  } catch (err) {
    console.error('[e2e] Runner error:', err);
    await cleanup();
    process.exit(1);
  }
}

await main();
