import fs from 'node:fs';
import path from 'node:path';
import { expect, test } from '@playwright/test';

const EVIDENCE_DIR =
  process.env.E2E_EVIDENCE_DIR ??
  (process.env.CI
    ? path.resolve(process.cwd(), 'test-results', 'evidence')
    : '/Users/indo/code/project/.omo/evidence/pokemon-hearthstone');
const SCREENSHOT_PATH = path.join(EVIDENCE_DIR, 'task-16-pokemon-hearthstone.png');
const LOG_PATH = path.join(EVIDENCE_DIR, 'task-16-pokemon-hearthstone.txt');

if (process.env.PLAYWRIGHT_CHANNEL) {
  test.use({ channel: process.env.PLAYWRIGHT_CHANNEL });
} else if (!process.env.CI) {
  test.use({ channel: 'chrome' });
}

test('Todo 16: Secret-key registration, 1-time issuance, re-login, session persistence & invalid-key 401 feedback', async ({
  page,
}) => {
  fs.mkdirSync(EVIDENCE_DIR, { recursive: true });
  const logs: string[] = [];
  const pageErrors: string[] = [];
  const consoleErrors: string[] = [];

  page.on('pageerror', (err) => {
    pageErrors.push(err.message);
  });
  page.on('console', (msg) => {
    if (msg.type() === 'error') {
      consoleErrors.push(msg.text());
    }
  });

  await page.setViewportSize({ width: 1280, height: 720 });
  const targetUrl = process.env.AUTH_E2E_URL ?? 'http://127.0.0.1:5173/';
  await page.goto(targetUrl, { waitUntil: 'networkidle' });

  // Step 1 -> Step 2: Verify Welcome & all 9 starter classes and attribution footer
  await expect(page.getByTestId('auth-page')).toBeVisible();
  await expect(page.getByTestId('auth-disclaimer-footer')).toContainText('Pokemon-3D-api/assets');
  await expect(page.getByTestId('auth-disclaimer-footer')).toContainText('PokeAPI/sprites');
  await expect(page.getByText(/forgot key/i)).toHaveCount(0);
  await page.getByTestId('onboarding-start-btn').click();

  const starterTiles = page.locator('[data-testid^="starter-class-"]');
  await expect(starterTiles).toHaveCount(9);
  logs.push('Loaded stepped AuthPage at 1280x720 with all 9 starter classes, disclaimer footer, and zero Forgot Key UI.');

  // Step 2: Select Fire (Red & Charizard) -> Step 3: fill trainer nickname
  await page.getByTestId('starter-class-fire').click();
  await expect(page.getByTestId('selected-starter-title')).toContainText('Red & Charizard');
  await page.getByTestId('onboarding-next-btn').click();
  await page.getByTestId('nickname-input').fill('LeagueChampRed');

  // Capture 16:9 screenshot of the onboarding screen before submitting
  await page.screenshot({ path: SCREENSHOT_PATH, fullPage: false });
  logs.push(`Captured onboarding screenshot to ${SCREENSHOT_PATH}.`);

  // Register new account against live pokestone-server
  await page.getByTestId('register-submit').click();

  const issuedKeyLocator = page.getByTestId('issued-secret-key');
  await expect(issuedKeyLocator).toBeVisible();
  const issuedKey = (await issuedKeyLocator.textContent())?.trim() ?? '';
  expect(issuedKey).toMatch(/^pkst_[0-9a-f]{12}_[0-9a-f]{64}$/);
  logs.push(`Registered new trainer account and received 1-time secret key (prefix: ${issuedKey.slice(0, 17)}...).`);

  // Verify localStorage stores ONLY session_token, never the raw secret key, and URL has no key
  const storageSnapshot = await page.evaluate(() => {
    const entries: Record<string, string | null> = {};
    for (let i = 0; i < window.localStorage.length; i += 1) {
      const k = window.localStorage.key(i);
      if (k) entries[k] = window.localStorage.getItem(k);
    }
    return { entries, url: window.location.href };
  });
  expect(storageSnapshot.entries['pokestone.session_token']).toMatch(/^pksess_[0-9a-f]{64}$/);
  expect(JSON.stringify(storageSnapshot.entries)).not.toContain('pkst_');
  expect(storageSnapshot.url).not.toContain('pkst_');
  logs.push('Verified localStorage contains ONLY session_token (no raw pkst_ key) and URL has zero key params.');

  // Click Copy Key, verify Continue stays disabled until acknowledgment checkbox is checked
  await page.getByTestId('copy-secret-key').click();
  const continueBtn = page.getByTestId('continue-after-key');
  await expect(continueBtn).toBeDisabled();
  await page.getByTestId('ack-saved-key-checkbox').check();
  await expect(continueBtn).toBeEnabled();
  await continueBtn.click();

  // Verify authenticated Trainer Hall with 8 welcome packs
  await expect(page.getByTestId('trainer-hall')).toBeVisible();
  await expect(page.getByTestId('hall-trainer-badge')).toContainText('LeagueChampRed');
  await expect(page.getByTestId('hall-welcome-packs')).toContainText('8');
  logs.push('Entered Trainer Hall after acknowledging 1-time key; verified 8 free welcome packs.');

  // Reload page to verify session persistence via /api/auth/me
  await page.reload({ waitUntil: 'networkidle' });
  await expect(page.getByTestId('trainer-hall')).toBeVisible();
  await expect(page.getByTestId('hall-trainer-badge')).toContainText('LeagueChampRed');
  logs.push('Reloaded page and verified session persistence via GET /api/auth/me.');

  // Log out
  await page.getByTestId('logout-button').click();
  await expect(page.getByTestId('auth-page')).toBeVisible();
  logs.push('Logged out cleanly back to AuthPage.');

  // Switch to Existing Trainer tab and test invalid key -> inline 401 error without crash
  await page.getByTestId('tab-existing-trainer').click();
  await expect(page.getByText(/forgot key/i)).toHaveCount(0);
  await page.getByTestId('login-secret-key-input').fill('pkst_000000000000_ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff');
  await page.getByTestId('login-submit').click();
  await expect(page.getByTestId('auth-error')).toBeVisible();
  await expect(page.getByTestId('auth-error')).toContainText(/invalid secret key/i);
  logs.push('Verified invalid secret key displays clear inline 401 error feedback without crashing.');

  // Log back in with the exact copied secret key
  await page.getByTestId('login-secret-key-input').fill(issuedKey);
  await page.getByTestId('login-submit').click();
  await expect(page.getByTestId('trainer-hall')).toBeVisible();
  await expect(page.getByTestId('hall-trainer-badge')).toContainText('LeagueChampRed');
  logs.push('Logged back in with exact issued pkst_ secret key and verified Trainer Hall session.');

  // Ensure zero uncaught page errors
  expect(pageErrors).toEqual([]);
  logs.push('Zero uncaught page errors.');

  fs.writeFileSync(LOG_PATH, `${logs.join('\n')}\n`, 'utf-8');
});
