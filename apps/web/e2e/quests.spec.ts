import { expect, test } from '@playwright/test';

if (process.env.PLAYWRIGHT_CHANNEL) {
  test.use({ channel: process.env.PLAYWRIGHT_CHANNEL });
} else if (!process.env.CI) {
  test.use({ channel: 'chrome' });
}

test('Meta Quest Hub: inspect 4 tabs, claim Trainer Journey reward after welcome pack, and verify weekly reroll cap', async ({
  page,
}) => {
  test.setTimeout(process.env.CI ? 90_000 : 45_000);
  const pageErrors: string[] = [];
  page.on('pageerror', (err) => pageErrors.push(err.message));

  await page.setViewportSize({ width: 1280, height: 720 });
  const targetUrl = process.env.SHOP_E2E_URL ?? 'http://127.0.0.1:5173/';
  await page.goto(targetUrl, { waitUntil: 'domcontentloaded' });

  // 1. Register fresh trainer
  await expect(page.getByTestId('auth-page')).toBeVisible();
  await page.getByTestId('onboarding-start-btn').click();
  await page.getByTestId('starter-class-water').click();
  await page.getByTestId('onboarding-next-btn').click();
  await page.getByTestId('nickname-input').fill('QuestMisty');
  await page.getByTestId('register-submit').click();

  await expect(page.getByTestId('issued-secret-key')).toBeVisible();
  await page.getByTestId('ack-saved-key-checkbox').check();
  await page.getByTestId('continue-after-key').click();
  await expect(page.getByTestId('trainer-hall')).toBeVisible();

  // 2. Open Quests tab and verify all 4 sub-tabs render cleanly
  await page.getByTestId('nav-tab-quests').click();
  await expect(page.getByTestId('quest-hub-page')).toBeVisible();
  await expect(page.getByTestId('quest-panel-daily')).toBeVisible();

  await page.getByTestId('quest-tab-weekly').click();
  await expect(page.getByTestId('quest-panel-weekly')).toBeVisible();
  await expect(page.getByTestId('weekly-chest-banner')).toBeVisible();

  // Exercise weekly reroll twice (cap = 2/week)
  const firstWeeklyReroll = page.locator('[data-testid^="reroll-weekly-"]').first();
  await expect(firstWeeklyReroll).toBeEnabled();
  await firstWeeklyReroll.click();
  await expect(page.getByTestId('weekly-rerolls-remaining')).toContainText('1/2');
  await page.locator('[data-testid^="reroll-weekly-"]').first().click();
  await expect(page.getByTestId('weekly-rerolls-remaining')).toContainText('0/2');
  await expect(page.locator('[data-testid^="reroll-weekly-"]').first()).toBeDisabled();

  // 3. Jump to Shop via Trainer Journey Step 1 ("Go") and open 1 Welcome Pack
  await page.getByTestId('quest-tab-story').click();
  await expect(page.getByTestId('quest-panel-story')).toBeVisible();
  await page.getByTestId('go-story-journey_open_welcome').click();
  await expect(page.getByTestId('shop-page')).toBeVisible();

  await page.getByTestId('open-welcome-pack-button').click();
  await expect(page.getByTestId('shop-pack-opener-stage')).toBeVisible();
  await page.getByTestId('sealed-pack').click({ force: true });
  for (let slot = 0; slot < 5; slot += 1) {
    await page.getByTestId(`pack-card-back-${slot}`).click({ force: true });
  }
  await page.getByTestId('pack-done-button').click();
  await expect(page.getByTestId('shop-pack-opener-stage')).toHaveCount(0);

  // 4. Return to Quests via Shop link, claim Journey Step 1, and verify gold + toast
  await page.getByTestId('shop-view-all-quests').click();
  await expect(page.getByTestId('quest-hub-page')).toBeVisible();
  await page.getByTestId('quest-tab-story').click();
  await expect(page.getByTestId('claim-story-journey_open_welcome')).toBeEnabled();
  await page.getByTestId('claim-story-journey_open_welcome').click();
  await expect(page.getByTestId('quest-reward-toast')).toBeVisible();
  await expect(page.getByTestId('header-gold-badge')).not.toContainText(/^0 G$/);

  // 5. Inspect Achievements & Collection Pokédex integration on landscape mobile viewport
  await page.setViewportSize({ width: 844, height: 390 });
  await page.getByTestId('quest-tab-achievements').click();
  await expect(page.getByTestId('quest-panel-achievements')).toBeVisible();
  await page.getByTestId('ach-filter-collection').click();
  await expect(page.getByTestId('quest-pokedex-dex_30')).toBeVisible();

  expect(pageErrors).toEqual([]);
});
