import fs from 'node:fs';
import path from 'node:path';
import { expect, test } from '@playwright/test';

const EVIDENCE_DIR =
  process.env.E2E_EVIDENCE_DIR ??
  (process.env.CI
    ? path.resolve(process.cwd(), 'test-results', 'evidence')
    : '/Users/indo/code/project/.omo/evidence/pokemon-hearthstone');
const SCREENSHOT_PATH = path.join(EVIDENCE_DIR, 'task-4-pokemon-hearthstone.png');
const LOG_PATH = path.join(EVIDENCE_DIR, 'task-4-pokemon-hearthstone.txt');

if (process.env.PLAYWRIGHT_CHANNEL) {
  test.use({ channel: process.env.PLAYWRIGHT_CHANNEL });
} else if (!process.env.CI) {
  test.use({ channel: 'chrome' });
}

test('Todo 4: Normal vs Golden (Shiny) cards, sculpted tokens, targeting arrow & 2-charge Type Burst', async ({
  page,
}) => {
  fs.mkdirSync(EVIDENCE_DIR, { recursive: true });
  const logs: string[] = [];
  const pageErrors: string[] = [];

  page.on('pageerror', (err) => {
    pageErrors.push(err.message);
  });

  await page.setViewportSize({ width: 1280, height: 720 });
  const targetUrl = process.env.PREVIEW_URL ?? 'http://127.0.0.1:5174/?preview=cards';
  await page.goto(targetUrl, { waitUntil: 'networkidle' });

  await expect(page.getByTestId('cards-showcase')).toBeVisible();
  logs.push('Loaded 16:9 CardsShowcase at 1280x720.');

  // Verify zero WebGL canvases per card
  const canvasCount = await page.locator('canvas').count();
  expect(canvasCount).toBe(0);
  logs.push(`Verified canvas count === ${canvasCount} (pure GPU-accelerated 2D CSS/SVG layers).`);

  // Verify Normal and Golden (Shiny) cards in HandArc
  const normalCards = await page.locator('[data-testid^="card-view-"][data-finish="normal"]').count();
  const goldenCards = await page.locator('[data-testid^="card-view-"][data-finish="golden"]').count();
  expect(normalCards).toBeGreaterThanOrEqual(3);
  expect(goldenCards).toBeGreaterThanOrEqual(2);
  logs.push(`Rendered ${normalCards} Normal cards and ${goldenCards} Golden (Shiny) cards in HandArc.`);

  // Verify sculpted Taunt shield & Golden Divine Shield dome on board minions
  await expect(page.getByTestId('taunt-shield')).toBeVisible();
  await expect(page.getByTestId('divine-shield-dome')).toBeVisible();
  logs.push('Verified sculpted SVG Taunt shield (Venusaur) and Golden Divine Shield dome (Blastoise).');

  // Toggle Type Burst ON (2/2 charges)
  const toggleBtn = page.getByTestId('type-burst-toggle');
  await expect(toggleBtn).toBeEnabled();
  await expect(toggleBtn).toHaveAttribute('data-charges', '2');
  await toggleBtn.click();
  await expect(toggleBtn).toHaveAttribute('data-active', 'true');
  logs.push('Armed Type Burst ON with 2/2 charges.');

  // Hover enemy Venusaur (Grass) with active striker Charizard (Fire, 6 ATK) -> x2 Super Effective (12 DMG)
  const enemyVenusaur = page.getByTestId('minion-token-enemy-venusaur');
  await enemyVenusaur.hover();

  const badge = page.getByTestId('damage-preview-badge');
  await expect(badge).toBeVisible();
  await expect(badge).toHaveAttribute('data-effectiveness', 'SuperEffective');
  await expect(badge).toHaveAttribute('data-multiplier', 'x2');
  await expect(badge).toContainText('12 DMG');
  await expect(page.getByTestId('targeting-arrow-overlay')).toBeVisible();
  logs.push('Hovered enemy Venusaur: verified x2 Super Effective (12 DMG) preview badge + curved SVG targeting arrow.');

  // Capture 16:9 screenshot evidence
  await page.screenshot({ path: SCREENSHOT_PATH, fullPage: false });
  logs.push(`Captured screenshot to ${SCREENSHOT_PATH}.`);

  // Consume charge 2 -> 1 by clicking enemy Venusaur
  await enemyVenusaur.click();
  await expect(toggleBtn).toHaveAttribute('data-charges', '1');
  await expect(toggleBtn).toHaveAttribute('data-active', 'false');
  await expect(toggleBtn).toBeEnabled();
  logs.push('Consumed 1st charge: 2 -> 1.');

  // Re-arm and consume charge 1 -> 0
  await toggleBtn.click();
  await expect(toggleBtn).toHaveAttribute('data-active', 'true');
  await enemyVenusaur.click();
  await expect(toggleBtn).toHaveAttribute('data-charges', '0');
  await expect(toggleBtn).toHaveAttribute('data-active', 'false');
  await expect(toggleBtn).toBeDisabled();
  logs.push('Consumed 2nd charge: 1 -> 0 -> strictly disabled.');

  // Attempt to toggle at 0 charges (force click) -> must remain disabled & inactive
  await toggleBtn.click({ force: true });
  await expect(toggleBtn).toBeDisabled();
  await expect(toggleBtn).toHaveAttribute('data-active', 'false');
  logs.push('Attempted toggle at 0 charges: stayed strictly disabled and inactive.');

  expect(pageErrors).toEqual([]);
  logs.push('Zero uncaught page errors.');

  fs.writeFileSync(LOG_PATH, `${logs.join('\n')}\n`, 'utf-8');
});
