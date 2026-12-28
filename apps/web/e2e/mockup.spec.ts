import fs from 'node:fs';
import path from 'node:path';
import { expect, test } from '@playwright/test';

const EVIDENCE_DIR =
  process.env.E2E_EVIDENCE_DIR ??
  (process.env.CI
    ? path.resolve(process.cwd(), 'test-results', 'evidence')
    : '/Users/indo/code/project/.omo/evidence/pokemon-hearthstone');
const SCREENSHOT_PATH = path.join(EVIDENCE_DIR, 'task-5-pokemon-hearthstone.png');
const LOG_PATH = path.join(EVIDENCE_DIR, 'task-5-pokemon-hearthstone.txt');

if (process.env.PLAYWRIGHT_CHANNEL) {
  test.use({ channel: process.env.PLAYWRIGHT_CHANNEL });
} else if (!process.env.CI) {
  test.use({ channel: 'chrome' });
}

test('Todo 5: Integrated /mockup playground (9 boards, drag-to-play, Type Burst, 5-card PackOpener)', async ({
  page,
}) => {
  fs.mkdirSync(EVIDENCE_DIR, { recursive: true });
  const logs: string[] = [];
  const consoleErrors: string[] = [];
  const pageErrors: string[] = [];

  page.on('console', (msg) => {
    if (msg.type() === 'error') {
      consoleErrors.push(msg.text());
    }
  });
  page.on('pageerror', (err) => {
    pageErrors.push(err.message);
  });

  await page.setViewportSize({ width: 1280, height: 720 });
  const targetUrl = process.env.MOCKUP_URL ?? 'http://127.0.0.1:5175/mockup';
  await page.goto(targetUrl, { waitUntil: 'networkidle' });

  await expect(page.getByTestId('mockup-page')).toBeVisible();
  await expect(page.getByTestId('non-commercial-badge')).toBeVisible();
  logs.push('Loaded /mockup at 1280x720 with visible Non-Commercial Fan-Game badge.');

  // Strictly 1 shared WebGL2 canvas
  const initialCanvasCount = await page.locator('canvas').count();
  expect(initialCanvasCount).toBe(1);
  logs.push(`Verified single shared WebGL2 canvas (count === ${initialCanvasCount}).`);

  // Switch between themed battlefields (e.g., Cinnabar Volcano Caldera & Viridian Ancient Forest)
  await page.getByTestId('board-tab-cinnabar-volcano-caldera').click();
  await expect(page.getByTestId('battlefield-stage')).toHaveAttribute(
    'data-theme-id',
    'cinnabar-volcano-caldera',
  );
  await page.getByTestId('board-tab-viridian-ancient-forest').click();
  await expect(page.getByTestId('battlefield-stage')).toHaveAttribute(
    'data-theme-id',
    'viridian-ancient-forest',
  );
  logs.push('Switched battlefields cleanly across themed arenas.');

  // Drag a card from HandArc onto the 3D board drop zone
  const cardToPlay = page.getByTestId('card-view-fire_charmander');
  const dropZone = page.getByTestId('board-drop-zone');
  const cardBox = await cardToPlay.boundingBox();
  const dropBox = await dropZone.boundingBox();
  expect(cardBox).not.toBeNull();
  expect(dropBox).not.toBeNull();

  const initialFriendlyCount = await dropZone
    .locator('[data-testid^="minion-token-"]')
    .count();

  await page.mouse.move(
    cardBox!.x + cardBox!.width / 2,
    cardBox!.y + cardBox!.height / 2,
  );
  await page.mouse.down();
  await page.mouse.move(
    dropBox!.x + dropBox!.width / 2,
    dropBox!.y + dropBox!.height / 2,
    { steps: 10 },
  );
  await page.mouse.up();

  await expect(dropZone.locator('[data-testid^="minion-token-"]')).toHaveCount(
    initialFriendlyCount + 1,
  );
  logs.push(
    `Dragged Charmander onto 3D board (friendly minions: ${initialFriendlyCount} -> ${initialFriendlyCount + 1}).`,
  );

  // Toggle Type Burst ON and hover enemy Venusaur (Grass) with Fire striker -> x2 Super Effective badge
  const typeBurstBtn = page.getByTestId('type-burst-toggle');
  await typeBurstBtn.click();
  await expect(typeBurstBtn).toHaveAttribute('data-active', 'true');
  await page.getByTestId('minion-token-enemy-venusaur').hover();
  const previewBadge = page.getByTestId('damage-preview-badge').first();
  await expect(previewBadge).toBeVisible();
  await expect(previewBadge).toHaveAttribute('data-multiplier', 'x2');
  logs.push('Armed Type Burst ON and verified live x2 Super Effective damage preview badge.');

  // Capture main 16:9 tabletop screenshot before opening pack modal
  await page.screenshot({ path: SCREENSHOT_PATH, fullPage: false });
  logs.push(`Captured 16:9 /mockup tabletop screenshot to ${SCREENSHOT_PATH}.`);

  // Open Demo 5-Card Gacha Pack Opener modal
  await page.getByTestId('open-pack-modal-btn').click();
  await expect(page.getByTestId('pack-opener-modal')).toBeVisible();
  await expect(page.getByTestId('pack-opener')).toHaveAttribute('data-stage', 'sealed');

  // Done button must be disabled before opening
  const doneBtn = page.getByTestId('pack-done-button');
  await expect(doneBtn).toBeDisabled();

  // Click sealed pack to unseal onto brass pedestal
  await page.getByTestId('sealed-pack').click();
  await expect(page.getByTestId('pack-cards-grid')).toBeVisible();

  // Failure-mode check: verify clicking "Done" before all 5 cards are flipped is blocked
  for (let i = 0; i < 4; i++) {
    await page.getByTestId(`pack-card-back-${i}`).click();
    await expect(page.getByTestId(`pack-slot-${i}`)).toHaveAttribute('data-revealed', 'true');
    await expect(doneBtn).toBeDisabled();
    await doneBtn.click({ force: true });
    await expect(page.getByTestId('pack-opener-modal')).toBeVisible();
  }
  logs.push('Verified Done button stays strictly blocked after 1, 2, 3, and 4 flipped cards.');

  // Flip the 5th card -> Done unlocks and closes modal cleanly
  await page.getByTestId('pack-card-back-4').click();
  await expect(page.getByTestId('pack-slot-4')).toHaveAttribute('data-revealed', 'true');
  await expect(doneBtn).toBeEnabled();
  await doneBtn.click();
  await expect(page.getByTestId('pack-opener-modal')).toBeHidden();
  logs.push('Flipped 5th card, unlocked Done, and closed PackOpener cleanly.');

  // Verify canvas count is still strictly 1 and zero console/page errors
  const finalCanvasCount = await page.locator('canvas').count();
  expect(finalCanvasCount).toBe(1);
  expect(consoleErrors).toEqual([]);
  expect(pageErrors).toEqual([]);
  logs.push(`Verified final canvas count === ${finalCanvasCount}, 0 console errors, 0 page errors.`);

  fs.writeFileSync(LOG_PATH, `${logs.join('\n')}\n`, 'utf-8');
});
