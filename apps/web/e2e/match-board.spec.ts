import fs from 'node:fs';
import path from 'node:path';
import { expect, test, type Page } from '@playwright/test';

const EVIDENCE_DIR =
  process.env.E2E_EVIDENCE_DIR ?? path.resolve(process.cwd(), 'test-results', 'evidence');
const SCREENSHOT_PATH = path.join(EVIDENCE_DIR, 'task-19-pokemon-hearthstone.png');

if (process.env.PLAYWRIGHT_CHANNEL) {
  test.use({ channel: process.env.PLAYWRIGHT_CHANNEL });
} else if (!process.env.CI) {
  test.use({ channel: 'chrome' });
}

async function registerAndBuildStarterDeck(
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

  await expect(page.getByTestId('lobby-page')).toBeVisible();
  await expect(page.getByTestId('lobby-connection-status')).toContainText('Pokémon Center Online', {
    timeout: 10_000,
  });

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
          idempotency_key: `e2e-todo19-${cls}-${i}-${Date.now()}-${Math.random()}`,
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
  }, starterSlug);

  await page.getByTestId('lobby-refresh-decks').click();
  await expect(page.locator('[data-testid^="lobby-deck-"]').first()).toBeVisible({
    timeout: 10_000,
  });
}

async function tryPlayOnePlayableCard(page: Page): Promise<boolean> {
  const discover = page.getByTestId('discover-overlay');
  if (await discover.isVisible().catch(() => false)) {
    await page.getByTestId('discover-option-0').click();
    return true;
  }

  const playableCards = page.locator('[data-testid="hand-arc"] [data-playable="true"]');
  const count = await playableCards.count();
  if (count === 0) return false;

  await playableCards.last().click({ force: true });

  // Handle Choose One overlay if triggered
  const chooseOne = page.getByTestId('choose-one-overlay');
  if (await chooseOne.isVisible().catch(() => false)) {
    await page.getByTestId('choose-one-option-0').click();
  }

  // If targeting a specific enemy or hero is required, click the first targetable element
  const targetable = page.locator('[data-targetable="true"]').first();
  if (await targetable.isVisible().catch(() => false)) {
    await targetable.click();
    if (await discover.isVisible().catch(() => false)) {
      await page.getByTestId('discover-option-0').click();
    }
    return true;
  }

  // Otherwise click player board drop zone to play untargeted minion/spell
  const dropZone = page.getByTestId('player-board-row');
  if ((await dropZone.getAttribute('data-drop-active')) === 'true') {
    await dropZone.click();
    if (await discover.isVisible().catch(() => false)) {
      await page.getByTestId('discover-option-0').click();
    }
    return true;
  }

  if (await discover.isVisible().catch(() => false)) {
    await page.getByTestId('discover-option-0').click();
    return true;
  }

  return false;
}

test('Todo 19: Live AI Match Board — Mulligan, Multi-Turn Plays, Hero Power + 2x Type Burst, webglcontextlost 2D Fallback, and Post-Match Rewards', async ({
  page,
}) => {
  test.setTimeout(process.env.CI ? 90_000 : 60_000);
  fs.mkdirSync(EVIDENCE_DIR, { recursive: true });

  const pageErrors: string[] = [];
  page.on('pageerror', (err) => pageErrors.push(err.message));

  const targetUrl = process.env.MATCH_E2E_URL ?? 'http://127.0.0.1:5173/';

  // 1. Register Fire trainer, open welcome packs & auto-build legal 30-card starter deck
  await registerAndBuildStarterDeck(page, targetUrl, 'fire', 'MatchBoardRed');

  // 2. Launch Play vs. AI against a Grass trainer (server assigns a random arena)
  await page.getByTestId('lobby-mode-ai').click();
  await page.getByTestId('lobby-ai-class-select').selectOption('grass');
  await page.getByTestId('lobby-start-ai-button').click();

  // 3. Verify full 16:9 MatchPage mounts with strictly 1 shared WebGL2 canvas
  await expect(page.getByTestId('active-match-stage')).toBeVisible({ timeout: 10_000 });
  await expect(page.getByTestId('match-tabletop-stage')).toBeVisible();
  const canvasCountStart = await page.evaluate(() => document.querySelectorAll('canvas').length);
  expect(canvasCountStart).toBe(1);

  // 4. Complete Mulligan: toggle card 0 to Replace, confirm Mulligan
  await expect(page.getByTestId('mulligan-overlay')).toBeVisible({ timeout: 10_000 });
  await page.getByTestId('mulligan-card-0').click();
  await expect(page.getByTestId('mulligan-card-0')).toHaveAttribute('data-marked-replace', 'true');
  await page.getByTestId('mulligan-confirm-button').click();
  await expect(page.getByTestId('mulligan-overlay')).toBeHidden({ timeout: 10_000 });

  // 5. Turn 1: wait for End Turn to be enabled (your turn), play a card if playable, end turn
  const endTurnBtn = page.getByTestId('end-turn-button');
  await expect(endTurnBtn).toBeEnabled({ timeout: 10_000 });
  await tryPlayOnePlayableCard(page);
  await endTurnBtn.click();

  // 6. Turn 2: wait for your turn again (>= 2 mana so Hero Power is ready)
  await expect(endTurnBtn).toBeEnabled({ timeout: 10_000 });
  const heroPowerBtn = page.getByTestId('hero-power-button');
  await expect(heroPowerBtn).toBeEnabled({ timeout: 10_000 });

  // Heroes have no type: an armed Type Burst must not be spent by a Hero Power that hits one
  const typeBurstBtn = page.getByTestId('type-burst-toggle');
  await expect(typeBurstBtn).toBeEnabled();
  await expect(typeBurstBtn).toHaveAttribute('data-charges', '2');
  await typeBurstBtn.click();
  await expect(typeBurstBtn).toHaveAttribute('data-active', 'true');

  // Armor takes damage before health does, so the hit is measured on both together.
  const opponentDurability = async (): Promise<number> => {
    const health = await page.getByTestId('opponent-hero-medallion-hp').innerText();
    const armor = await page.getByTestId('opponent-hero-medallion-armor').allInnerTexts();
    return Number.parseInt(health, 10) + Number.parseInt(armor[0] ?? '0', 10);
  };
  const durabilityBefore = await opponentDurability();
  await heroPowerBtn.click();

  // Hero Power is used, the opponent took plain 2 damage and both Type Burst charges remain
  await expect(heroPowerBtn).toHaveAttribute('data-used', 'true', { timeout: 10_000 });
  await expect(typeBurstBtn).toHaveAttribute('data-charges', '2');
  await expect.poll(opponentDurability).toBe(durabilityBefore - 2);

  // Advance one more turn & play a card so mid-combat board has rich live state for screenshot
  await endTurnBtn.click();
  await expect(endTurnBtn).toBeEnabled({ timeout: 10_000 });
  await tryPlayOnePlayableCard(page);
  await page.waitForTimeout(350);

  // Capture crisp 16:9 mid-combat screenshot
  await page.screenshot({ path: SCREENSHOT_PATH, fullPage: false });

  // 7. Trigger synthetic webglcontextlost mid-match and verify seamless 2D fallback without crash/desync
  await page.evaluate(() => {
    const canvas = document.querySelector('canvas');
    if (!canvas) throw new Error('Expected single shared canvas');
    canvas.dispatchEvent(new Event('webglcontextlost', { cancelable: true }));
  });
  await expect(page.getByTestId('battlefield-2d-fallback')).toBeVisible({ timeout: 5_000 });

  // Verify game remains 100% playable in 2D fallback mode: end turn and receive AI turn back cleanly
  await endTurnBtn.click();
  await expect(endTurnBtn).toBeEnabled({ timeout: 10_000 });
  const canvasCountMid = await page.evaluate(() => document.querySelectorAll('canvas').length);
  expect(canvasCountMid).toBe(1);

  // 8. Concede match -> verify Post-Match Reward Modal & clean Return to Lobby
  await page.getByTestId('match-concede-btn').click();
  await expect(page.getByTestId('post-match-modal')).toBeVisible({ timeout: 10_000 });
  await expect(page.getByTestId('post-match-banner')).toContainText(/Defeat|Victory|Draw/i);
  await page.getByTestId('post-match-return-lobby').click();
  await expect(page.getByTestId('lobby-page')).toBeVisible({ timeout: 10_000 });

  // Assert zero uncaught page errors
  expect(pageErrors).toEqual([]);
});
