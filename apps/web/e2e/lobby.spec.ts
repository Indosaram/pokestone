import fs from 'node:fs';
import path from 'node:path';
import { expect, test, type Page } from '@playwright/test';

const EVIDENCE_DIR =
  process.env.E2E_EVIDENCE_DIR ??
  (process.env.CI
    ? path.resolve(process.cwd(), 'test-results', 'evidence')
    : '/Users/indo/code/project/.omo/evidence/pokemon-hearthstone');
const SCREENSHOT_PATH = path.join(EVIDENCE_DIR, 'task-18-pokemon-hearthstone.png');
const E2E_LOG_PATH = path.join(EVIDENCE_DIR, 'task-18-playwright-run.txt');

if (process.env.PLAYWRIGHT_CHANNEL) {
  test.use({ channel: process.env.PLAYWRIGHT_CHANNEL });
} else if (!process.env.CI) {
  test.use({ channel: 'chrome' });
}

async function registerAndEnterLobby(
  page: Page,
  targetUrl: string,
  starterSlug: string,
  nickname: string,
): Promise<void> {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto(targetUrl, { waitUntil: 'domcontentloaded' });

  await expect(page.getByTestId('auth-page')).toBeVisible();
  await page.getByTestId('onboarding-start-btn').click();
  await page.getByTestId(`starter-class-${starterSlug}`).click();
  await page.getByTestId('onboarding-next-btn').click();
  await page.getByTestId('nickname-input').fill(nickname);
  await page.getByTestId('register-submit').click();

  await expect(page.getByTestId('issued-secret-key')).toBeVisible();
  await page.getByTestId('ack-saved-key-checkbox').check();
  await page.getByTestId('continue-after-key').click();

  await expect(page.getByTestId('trainer-hall')).toBeVisible();
  await expect(page.getByTestId('lobby-page')).toBeVisible();
  await expect(page.getByTestId('lobby-connection-status')).toContainText('Pokémon Center Online', {
    timeout: 10_000,
  });
}

async function openWelcomePacksAndAutoStarterDeck(
  page: Page,
  heroClass: string,
): Promise<void> {
  await page.evaluate(async (cls) => {
    const token = window.localStorage.getItem('pokestone.session_token');
    if (!token) throw new Error('Missing session token in localStorage');

    for (let i = 0; i < 8; i += 1) {
      const res = await fetch('/api/gacha/open', {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
          Authorization: `Bearer ${token}`,
        },
        body: JSON.stringify({
          pack_type: 'welcome',
          idempotency_key: `e2e-todo18-${cls}-${i}-${Date.now()}-${Math.random()}`,
        }),
      });
      if (!res.ok) {
        throw new Error(`Pack open ${i + 1} failed: ${res.status} ${await res.text()}`);
      }
    }

    const deckRes = await fetch('/api/decks/auto-starter', {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        Authorization: `Bearer ${token}`,
      },
      body: JSON.stringify({ hero_class: cls }),
    });
    if (!deckRes.ok) {
      throw new Error(`Auto-starter deck failed: ${deckRes.status} ${await deckRes.text()}`);
    }
  }, heroClass);

  await page.getByTestId('lobby-refresh-decks').click();
  await expect(page.locator('[data-testid^="lobby-deck-"]').first()).toBeVisible({
    timeout: 10_000,
  });
}

test('Todo 18: Two-context Room Code PvP lobby flow, invalid room code toast, 9-board picker & live match entry', async ({
  browser,
}) => {
  test.setTimeout(process.env.CI ? 60_000 : 35_000);
  fs.mkdirSync(EVIDENCE_DIR, { recursive: true });
  const logs: string[] = [];
  const pageErrors: string[] = [];

  const targetUrl = process.env.LOBBY_E2E_URL ?? 'http://127.0.0.1:5173/';

  const contextA = await browser.newContext();
  const contextB = await browser.newContext();
  const pageA = await contextA.newPage();
  const pageB = await contextB.newPage();

  pageA.on('pageerror', (err) => pageErrors.push(`ContextA: ${err.message}`));
  pageB.on('pageerror', (err) => pageErrors.push(`ContextB: ${err.message}`));

  try {
    // 1. Register Trainer A (Fire) & Trainer B (Water) in two isolated browser contexts
    await Promise.all([
      registerAndEnterLobby(pageA, targetUrl, 'fire', 'LobbyHostRed'),
      registerAndEnterLobby(pageB, targetUrl, 'water', 'LobbyGuestMisty'),
    ]);
    logs.push('Registered Trainer A (LobbyHostRed) & Trainer B (LobbyGuestMisty) and connected authenticated /ws.');

    // Verify guided CTA appears when no 30-card deck exists yet
    await expect(pageA.getByTestId('lobby-no-decks-cta')).toBeVisible();
    await expect(pageB.getByTestId('lobby-no-decks-cta')).toBeVisible();
    logs.push('Verified guided CTA renders when trainer has no legal 30-card deck yet.');

    // 2. Open 8 welcome packs & auto-build legal 30-card starter decks for both trainers
    await Promise.all([
      openWelcomePacksAndAutoStarterDeck(pageA, 'fire'),
      openWelcomePacksAndAutoStarterDeck(pageB, 'water'),
    ]);
    logs.push('Opened welcome packs & auto-built server-validated 30-card starter decks for both trainers.');

    // 3. Verify manual board theme picker is absent (arenas are assigned randomly by the server)
    await expect(pageA.getByTestId('lobby-board-picker')).toHaveCount(0);
    await expect(pageA.locator('[data-testid^="board-theme-"]')).toHaveCount(0);
    logs.push('Verified manual board theme picker is removed in LobbyPage.');

    // 4. Context A creates a Room Code
    await pageA.getByTestId('lobby-create-room-button').click();
    await expect(pageA.getByTestId('lobby-room-waiting')).toBeVisible();
    const roomCode = ((await pageA.getByTestId('lobby-room-code').textContent()) ?? '').trim();
    expect(roomCode).toMatch(/^[A-Z0-9]{6}$/);
    logs.push(`Context A created private Room Code: ${roomCode} (random server arena).`);

    // Capture 16:9 warm Hearthstone LobbyPage screenshot with active Room Code plaque
    await pageA.screenshot({ path: SCREENSHOT_PATH, fullPage: false });
    logs.push(`Captured 16:9 LobbyPage screenshot to ${SCREENSHOT_PATH}.`);

    // 5. Context B attempts an invalid room code -> non-blocking error toast without leaving lobby
    await pageB.getByTestId('lobby-join-code-input').fill('ZZZZZZ');
    await pageB.getByTestId('lobby-join-room-button').click();
    await expect(pageB.getByTestId('lobby-error-toast')).toBeVisible();
    await expect(pageB.getByTestId('lobby-error-toast')).toContainText(/ZZZZZZ|does not exist/i);
    await expect(pageB.getByTestId('lobby-page')).toBeVisible();
    await expect(pageB.getByTestId('lobby-connection-status')).toContainText('Pokémon Center Online');
    logs.push('Verified invalid room code shows non-blocking error toast in Context B without leaving lobby.');

    // 6. Context B joins with the real 6-char Room Code -> BOTH clients enter active match state!
    await pageB.getByTestId('lobby-join-code-input').fill(roomCode);
    await pageB.getByTestId('lobby-join-room-button').click();

    await expect(pageA.getByTestId('active-match-stage')).toBeVisible({ timeout: 10_000 });
    await expect(pageB.getByTestId('active-match-stage')).toBeVisible({ timeout: 10_000 });

    const matchIdA = ((await pageA.getByTestId('active-match-id').textContent()) ?? '').trim();
    const matchIdB = ((await pageB.getByTestId('active-match-id').textContent()) ?? '').trim();
    expect(matchIdA).toMatch(/^m_[0-9a-f]+$/);
    expect(matchIdA).toBe(matchIdB);
    logs.push(`Both Context A & Context B entered active match ${matchIdA} cleanly!`);

    expect(pageErrors).toEqual([]);
    logs.push('Zero uncaught page errors across both browser contexts.');

    fs.writeFileSync(E2E_LOG_PATH, `${logs.join('\n')}\n`, 'utf-8');
  } finally {
    await contextA.close();
    await contextB.close();
  }
});
