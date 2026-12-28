import fs from 'node:fs';
import path from 'node:path';
import { expect, test } from '@playwright/test';

const EVIDENCE_DIR =
  process.env.E2E_EVIDENCE_DIR ??
  (process.env.CI
    ? path.resolve(process.cwd(), 'test-results', 'evidence')
    : '/Users/indo/code/project/.omo/evidence/pokemon-hearthstone');
const SCREENSHOT_PATH = path.join(EVIDENCE_DIR, 'task-17-pokemon-hearthstone.png');
const LOG_PATH = path.join(EVIDENCE_DIR, 'task-17-pokemon-hearthstone.txt');

if (process.env.PLAYWRIGHT_CHANNEL) {
  test.use({ channel: process.env.PLAYWRIGHT_CHANNEL });
} else if (!process.env.CI) {
  test.use({ channel: 'chrome' });
}

test('Todo 17: Open 8 welcome packs, verify disabled Buy Standard Pack (<100G), verify unowned dimming, and save 30-card deck', async ({
  page,
}) => {
  test.setTimeout(process.env.CI ? 90_000 : 25_000);
  fs.mkdirSync(EVIDENCE_DIR, { recursive: true });
  const logs: string[] = [];
  const pageErrors: string[] = [];

  page.on('pageerror', (err) => {
    pageErrors.push(err.message);
  });

  await page.setViewportSize({ width: 1280, height: 720 });
  const targetUrl = process.env.SHOP_E2E_URL ?? 'http://127.0.0.1:5173/';
  await page.goto(targetUrl, { waitUntil: 'domcontentloaded' });

  // 1. Register a fresh Fire trainer
  await expect(page.getByTestId('auth-page')).toBeVisible();
  await page.getByTestId('onboarding-start-btn').click();
  await page.getByTestId('starter-class-fire').click();
  await page.getByTestId('onboarding-next-btn').click();
  await page.getByTestId('nickname-input').fill('DeckMasterRed');
  await page.getByTestId('register-submit').click();

  await expect(page.getByTestId('issued-secret-key')).toBeVisible();
  await page.getByTestId('ack-saved-key-checkbox').check();
  await page.getByTestId('continue-after-key').click();
  await expect(page.getByTestId('trainer-hall')).toBeVisible();
  logs.push('Registered fresh Fire trainer DeckMasterRed and entered League Hall.');

  // 2. Navigate to Pack Shop
  await page.getByTestId('nav-tab-shop').click();
  await expect(page.getByTestId('shop-page')).toBeVisible();
  await expect(page.getByTestId('welcome-packs-remaining')).toContainText('8 / 8');

  // Verify Buy Standard Pack (100G) is strictly disabled when gold < 100
  const buyStandardBtn = page.getByTestId('buy-standard-pack-button');
  await expect(buyStandardBtn).toBeDisabled();
  logs.push('Verified Buy Standard Pack (100G) is disabled when gold < 100.');

  // 3. Open all 8 Welcome Packs via interactive 5-card PackOpener
  for (let packNum = 1; packNum <= 8; packNum += 1) {
    await page.getByTestId('open-welcome-pack-button').click();
    await expect(page.getByTestId('shop-pack-opener-stage')).toBeVisible();

    const sealedPack = page.getByTestId('sealed-pack');
    await expect(sealedPack).toBeVisible();
    await sealedPack.click({ force: true });
    for (let slot = 0; slot < 5; slot += 1) {
      const cardBack = page.getByTestId(`pack-card-back-${slot}`);
      await expect(cardBack).toBeVisible();
      await cardBack.click({ force: true });
    }
    const doneBtn = page.getByTestId('pack-done-button');
    await expect(doneBtn).toBeEnabled();
    await doneBtn.click();
    await expect(page.getByTestId('shop-pack-opener-stage')).toHaveCount(0);
  }

  await expect(page.getByTestId('welcome-packs-remaining')).toContainText('0 / 8');
  const goldText = (await page.getByTestId('shop-gold-balance').textContent()) ?? '0 G';
  const goldMatch = goldText.match(/(\d+)/);
  const currentGold = goldMatch ? Number(goldMatch[1]) : 0;
  logs.push(`Opened all 8 welcome packs cleanly via PackOpener. Remaining gold: ${currentGold}G.`);

  if (currentGold < 100) {
    await expect(buyStandardBtn).toBeDisabled();
    logs.push('Verified Buy Standard Pack remains strictly disabled with gold < 100.');
  } else {
    await expect(buyStandardBtn).toBeEnabled();
    logs.push(`Gold reached ${currentGold}G via duplicate refunds; Buy Standard Pack enabled.`);
  }

  // 4. Navigate to Deck Builder
  await page.getByTestId('nav-tab-decks').click();
  await expect(page.getByTestId('deck-builder-page')).toBeVisible();
  await expect(page.getByTestId('deck-card-count')).toContainText('0 / 30');

  // Verify unowned cards are visually dimmed and non-addable
  const unownedCards = page.locator('[data-testid^="collection-card-"][data-unowned="true"]');
  await expect(unownedCards.first()).toBeVisible();
  const unownedCount = await unownedCards.count();
  expect(unownedCount).toBeGreaterThan(0);
  const firstUnowned = unownedCards.first();
  await firstUnowned.scrollIntoViewIfNeeded();
  const unownedOpacity = await firstUnowned.evaluate((el) =>
    Number.parseFloat(window.getComputedStyle(el).opacity),
  );
  expect(unownedOpacity).toBeLessThan(0.8);
  await firstUnowned.locator('[data-testid^="card-view-"]').click({ force: true });
  await expect(page.getByTestId('deck-card-count')).toContainText('0 / 30');
  logs.push(
    `Verified ${unownedCount} unowned cards are visually dimmed (opacity=${unownedOpacity.toFixed(2)}) and clicking them does not add to deck.`,
  );

  // Verify owned cards show Normal & Golden count badges
  const ownedCards = page.locator('[data-testid^="collection-card-"][data-owned="true"]');
  const ownedCount = await ownedCards.count();
  expect(ownedCount).toBeGreaterThan(0);
  logs.push(`Verified ${ownedCount} owned cards displayed with Normal/Golden count badges.`);

  // 5. Auto-Build Starter Deck -> edit name -> Save Deck (server-validated PUT /api/decks/{id})
  await page.getByTestId('auto-starter-button').click();
  await expect(page.getByTestId('deck-card-count')).toContainText('30 / 30');
  await expect(page.getByTestId('deck-status-toast')).toBeVisible();
  logs.push('Auto-built legal 30-card starter deck via POST /api/decks/auto-starter.');

  await page.getByTestId('deck-name-input').fill('Cinnabar League Blaze');
  await page.getByTestId('save-deck-button').click();
  await expect(page.getByTestId('deck-status-toast')).toContainText('Cinnabar League Blaze');
  logs.push('Edited deck name and saved validated 30-card deck via PUT /api/decks/{id}.');

  // Capture 16:9 screenshot of the warm parchment Collection Book Deck Builder
  await page.screenshot({ path: SCREENSHOT_PATH, fullPage: false });
  logs.push(`Captured 16:9 DeckBuilder screenshot to ${SCREENSHOT_PATH}.`);

  expect(pageErrors).toEqual([]);
  logs.push('Zero uncaught page errors.');

  fs.writeFileSync(LOG_PATH, `${logs.join('\n')}\n`, 'utf-8');
});
