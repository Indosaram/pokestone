import fs from 'node:fs';
import path from 'node:path';
import { expect, test, type Page, type WebSocket } from '@playwright/test';

const EVIDENCE_DIR =
  process.env.E2E_EVIDENCE_DIR ?? path.resolve(process.cwd(), 'test-results', 'evidence');
const SCREENSHOT_PATH = path.join(EVIDENCE_DIR, 'task-20-pokemon-hearthstone.png');
const PERF_JSON_PATH = path.join(EVIDENCE_DIR, 'task-20-perf-report.json');

const BASE_URL = process.env.E2E_BASE_URL ?? 'http://127.0.0.1:5173';

if (process.env.PLAYWRIGHT_CHANNEL) {
  test.use({ channel: process.env.PLAYWRIGHT_CHANNEL });
} else if (!process.env.CI) {
  test.use({ channel: 'chrome' });
}

interface ParsedRedactedPlayer {
  id: 'P1' | 'P2';
  mana?: number;
  max_mana?: number;
  hero?: {
    hp?: number;
    max_hp?: number;
    type_burst_charges?: number;
  };
  hand?: Array<{ card_id: string }>;
  board?: Array<{ card_id: string }>;
  secrets?: Array<{ card_id: string }>;
  hand_count?: number;
  secret_count?: number;
}

interface ParsedServerStateMessage {
  type: string;
  your_player_id?: 'P1' | 'P2';
  state?: {
    viewer?: 'P1' | 'P2';
    turn_number?: number;
    active_player?: 'P1' | 'P2';
    players?: ParsedRedactedPlayer[];
  };
  events?: Array<Record<string, unknown>>;
}

interface WsRecorder {
  rawIncomingFrames: string[];
  parsedMessages: ParsedServerStateMessage[];
  ownHandCardIds: Set<string>;
  ownSecretCardIds: Set<string>;
  publiclyRevealedCardIds: Set<string>;
  opponentLeakedFields: string[];
  sentMatchActionCount: number;
  receivedActionResponseCount: number;
  latestAuthoritativeState: {
    viewerId: 'P1' | 'P2';
    players: ParsedRedactedPlayer[];
  } | null;
}

function attachWsRecorder(page: Page): WsRecorder {
  const recorder: WsRecorder = {
    rawIncomingFrames: [],
    parsedMessages: [],
    ownHandCardIds: new Set<string>(),
    ownSecretCardIds: new Set<string>(),
    publiclyRevealedCardIds: new Set<string>(),
    opponentLeakedFields: [],
    sentMatchActionCount: 0,
    receivedActionResponseCount: 0,
    latestAuthoritativeState: null,
  };

  page.on('websocket', (ws: WebSocket) => {
    ws.on('framesent', (frame) => {
      const payload =
        typeof frame.payload === 'string'
          ? frame.payload
          : frame.payload.toString('utf-8');
      try {
        const msg = JSON.parse(payload) as { type?: string };
        if (msg.type === 'match_action') {
          recorder.sentMatchActionCount += 1;
        }
      } catch {
        // ignore non-JSON frames
      }
    });

    ws.on('framereceived', (frame) => {
      const payload =
        typeof frame.payload === 'string'
          ? frame.payload
          : frame.payload.toString('utf-8');
      recorder.rawIncomingFrames.push(payload);

      try {
        const msg = JSON.parse(payload) as ParsedServerStateMessage;
        recorder.parsedMessages.push(msg);

        if (
          msg.type === 'match_update' ||
          msg.type === 'match_error' ||
          msg.type === 'match_ended'
        ) {
          recorder.receivedActionResponseCount += 1;
        }

        if (
          (msg.type === 'match_started' ||
            msg.type === 'match_update' ||
            msg.type === 'match_reconnected') &&
          msg.state?.players
        ) {
          const viewerId = msg.your_player_id ?? msg.state.viewer;
          if (viewerId === 'P1' || viewerId === 'P2') {
            recorder.latestAuthoritativeState = {
              viewerId,
              players: msg.state.players,
            };
          }
          for (const p of msg.state.players) {
            if (p.id === viewerId) {
              for (const c of p.hand ?? []) {
                if (c.card_id) recorder.ownHandCardIds.add(c.card_id);
              }
              for (const s of p.secrets ?? []) {
                if (s.card_id) recorder.ownSecretCardIds.add(s.card_id);
              }
            } else {
              // Opponent private fields MUST be redacted
              if (Array.isArray(p.hand) && p.hand.length > 0) {
                recorder.opponentLeakedFields.push(
                  `${msg.type}: opponent.hand leaked (${p.hand.length} cards)`,
                );
              }
              if (Array.isArray(p.secrets) && p.secrets.length > 0) {
                recorder.opponentLeakedFields.push(
                  `${msg.type}: opponent.secrets leaked (${p.secrets.length} secrets)`,
                );
              }
            }

            // Board cards are public for both players
            for (const m of p.board ?? []) {
              if (m.card_id) recorder.publiclyRevealedCardIds.add(m.card_id);
            }
          }

          // Collect any card_ids revealed in public match events (e.g. CardPlayed, MinionSummoned)
          for (const ev of msg.events ?? []) {
            for (const val of Object.values(ev)) {
              if (val && typeof val === 'object' && 'card_id' in val) {
                const cid = (val as { card_id?: unknown }).card_id;
                if (typeof cid === 'string' && cid.length > 0) {
                  recorder.publiclyRevealedCardIds.add(cid);
                }
              }
            }
          }
        }
      } catch {
        // ignore non-JSON frames
      }
    });
  });

  return recorder;
}

async function registerOpenPacksAndBuildDeck(
  page: Page,
  starterSlug: string,
  nickname: string,
): Promise<string> {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto(`${BASE_URL}/`, { waitUntil: 'domcontentloaded' });

  await expect(page.getByTestId('auth-page')).toBeVisible({ timeout: 15_000 });
  await page.getByTestId('onboarding-start-btn').click();
  await page.getByTestId(`starter-class-${starterSlug}`).click();
  await page.getByTestId('onboarding-next-btn').click();
  await page.getByTestId('nickname-input').fill(nickname);
  await page.getByTestId('register-submit').click();

  await expect(page.getByTestId('issued-secret-key')).toBeVisible({ timeout: 10_000 });
  const secretKey = ((await page.getByTestId('issued-secret-key').textContent()) ?? '').trim();
  expect(secretKey).toMatch(/^pkst_/);

  await page.getByTestId('ack-saved-key-checkbox').check();
  await page.getByTestId('continue-after-key').click();

  await expect(page.getByTestId('lobby-page')).toBeVisible({ timeout: 10_000 });
  await expect(page.getByTestId('lobby-connection-status')).toContainText('Pokémon Center Online', {
    timeout: 10_000,
  });

  // Open all 8 welcome packs & build legal 30-card starter deck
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
          idempotency_key: `e2e-todo20-${cls}-${i}-${Date.now()}-${Math.random()}`,
        }),
      });
      if (!res.ok) {
        throw new Error(`Welcome pack ${i + 1} failed: ${res.status} ${await res.text()}`);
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

  return secretKey;
}

async function tryPlayOnePlayableCard(page: Page, recorder?: WsRecorder): Promise<boolean> {
  const playableCards = page.locator('[data-testid="hand-arc"] [data-playable="true"]');
  const count = await playableCards.count();
  if (count === 0) return false;

  const sentBefore = recorder?.sentMatchActionCount ?? 0;
  const responsesBefore = recorder?.receivedActionResponseCount ?? 0;

  // Use last() (topmost z-order in fanned HandArc) with force to avoid fan-overlap hit-test stalls
  await playableCards.last().click({ force: true, timeout: 5_000 });
  await page.waitForTimeout(150);

  const chooseOne = page.getByTestId('choose-one-overlay');
  if (await chooseOne.isVisible().catch(() => false)) {
    await page.getByTestId('choose-one-option-0').click({ timeout: 5_000 });
    await page.waitForTimeout(150);
  }

  const targetable = page.locator('[data-targetable="true"]').first();
  if (await targetable.isVisible().catch(() => false)) {
    await targetable.click({ force: true, timeout: 5_000 });
  } else {
    const dropZone = page.getByTestId('player-board-row');
    if ((await dropZone.getAttribute('data-drop-active')) === 'true') {
      await dropZone.click({ force: true, timeout: 5_000 });
    }
  }

  await page.waitForTimeout(150);
  const discover = page.getByTestId('discover-overlay');
  if (await discover.isVisible().catch(() => false)) {
    await page.getByTestId('discover-option-0').click({ timeout: 5_000 });
    await page.waitForTimeout(150);
  }

  if (recorder && recorder.sentMatchActionCount > sentBefore) {
    const expectedResponses = responsesBefore + (recorder.sentMatchActionCount - sentBefore);
    await expect
      .poll(() => recorder.receivedActionResponseCount, { timeout: 10_000 })
      .toBeGreaterThanOrEqual(expectedResponses);
  }

  return true;
}

async function readSettledMatchSnapshot(page: Page, recorder: WsRecorder) {
  await expect(page.getByTestId('active-match-stage')).toHaveAttribute('data-catching-up', 'false', {
    timeout: 10_000,
  });

  await expect
    .poll(
      async () => {
        const auth = recorder.latestAuthoritativeState;
        if (!auth) return true;
        const viewer = auth.players.find((p) => p.id === auth.viewerId);
        const opponent = auth.players.find((p) => p.id !== auth.viewerId);
        if (!viewer || !opponent) return true;
        const dom = await readMatchSnapshot(page);
        const expectedMana = `${viewer.mana}/${viewer.max_mana}`;
        const expectedPlayerHp = `${viewer.hero?.hp}/${viewer.hero?.max_hp}`;
        const expectedOpponentHp = `${opponent.hero?.hp}/${opponent.hero?.max_hp}`;
        const expectedHandCount = viewer.hand?.length ?? viewer.hand_count ?? 0;
        const expectedPlayerBoardCount = viewer.board?.length ?? 0;
        const expectedOpponentBoardCount = opponent.board?.length ?? 0;
        return (
          dom.manaReadout === expectedMana &&
          dom.playerHp === expectedPlayerHp &&
          dom.opponentHp === expectedOpponentHp &&
          dom.handCount === expectedHandCount &&
          dom.playerBoardCount === expectedPlayerBoardCount &&
          dom.opponentBoardCount === expectedOpponentBoardCount
        );
      },
      { timeout: 10_000 },
    )
    .toBe(true);

  return readMatchSnapshot(page);
}

async function readMatchSnapshot(page: Page) {
  const matchId = ((await page.getByTestId('active-match-id').textContent()) ?? '').trim();
  const turnBadge = ((await page.getByTestId('match-turn-badge').textContent()) ?? '').trim();
  const playerHp = ((await page.getByTestId('player-hero-medallion-hp').textContent()) ?? '').trim();
  const opponentHp = (
    (await page.getByTestId('opponent-hero-medallion-hp').textContent()) ?? ''
  ).trim();
  const manaReadout = ((await page.getByTestId('mana-readout').textContent()) ?? '').trim();
  const typeBurstCharges =
    (await page.getByTestId('type-burst-toggle').getAttribute('data-charges')) ?? '';
  const handCount = await page.locator('[data-testid="hand-arc"] [data-testid^="card-view-"]').count();
  const playerBoardCount = await page
    .locator('[data-testid="player-board-row"] [data-testid^="minion-token-"]')
    .count();
  const opponentBoardCount = await page
    .locator('[data-testid="opponent-board-row"] [data-testid^="minion-token-"]')
    .count();

  return {
    matchId,
    turnBadge,
    playerHp,
    opponentHp,
    manaReadout,
    typeBurstCharges,
    handCount,
    playerBoardCount,
    opponentBoardCount,
  };
}

function parseTurnNumber(turnBadge: string): number {
  const m = turnBadge.match(/(\d+)/);
  return m ? Number.parseInt(m[1], 10) : 0;
}

function parseCurrentMana(manaReadout: string): number {
  const m = manaReadout.match(/(\d+)\s*\/\s*(\d+)/);
  return m ? Number.parseInt(m[1], 10) : 0;
}

async function waitForActivePlayer(
  pageA: Page,
  pageB: Page,
  timeoutMs = 15_000,
): Promise<'A' | 'B'> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await pageA.getByTestId('end-turn-button').isEnabled().catch(() => false)) {
      return 'A';
    }
    if (await pageB.getByTestId('end-turn-button').isEnabled().catch(() => false)) {
      return 'B';
    }
    await pageA.waitForTimeout(100);
  }
  throw new Error('Timed out waiting for either Client A or Client B to become active player');
}

function assertZeroHiddenInfoLeak(
  recorderA: WsRecorder,
  recorderB: WsRecorder,
  label: string,
): { checkedOpponentCards: string[]; totalFramesA: number } {
  expect(
    recorderA.opponentLeakedFields,
    `${label}: opponent private fields leaked in parsed state`,
  ).toEqual([]);

  const opponentOnlyHandCardIds = [...recorderB.ownHandCardIds].filter(
    (cid) =>
      !recorderA.ownHandCardIds.has(cid) &&
      !recorderA.publiclyRevealedCardIds.has(cid) &&
      !recorderB.publiclyRevealedCardIds.has(cid),
  );
  const opponentOnlySecretIds = [...recorderB.ownSecretCardIds].filter(
    (cid) =>
      !recorderA.ownSecretCardIds.has(cid) &&
      !recorderA.publiclyRevealedCardIds.has(cid) &&
      !recorderB.publiclyRevealedCardIds.has(cid),
  );

  expect(
    opponentOnlyHandCardIds.length,
    `${label}: expected at least 1 opponent-only hand card ID to validate redaction`,
  ).toBeGreaterThan(0);

  const leaks: string[] = [];
  for (let i = 0; i < recorderA.rawIncomingFrames.length; i += 1) {
    const frame = recorderA.rawIncomingFrames[i];
    for (const cid of opponentOnlyHandCardIds) {
      if (frame.includes(cid)) {
        leaks.push(`frame[${i}] leaked opponent hand card_id "${cid}"`);
      }
    }
    for (const sid of opponentOnlySecretIds) {
      if (frame.includes(sid)) {
        leaks.push(`frame[${i}] leaked opponent secret card_id "${sid}"`);
      }
    }
  }

  expect(leaks, `${label}: zero hidden-info leak violated`).toEqual([]);
  return {
    checkedOpponentCards: opponentOnlyHandCardIds,
    totalFramesA: recorderA.rawIncomingFrames.length,
  };
}

test.describe.serial('Todo 20: Full-Stack PokeStone E2E & 9-Board Performance QA Suite', () => {
  test('Test 1: Full 2-Client Online PvP Room Code + Gacha + 2x Type Burst + Reconnect + Zero Hidden-Info Leak + Rewards', async ({
    browser,
  }) => {
    test.setTimeout(process.env.CI ? 150_000 : 90_000);
    fs.mkdirSync(EVIDENCE_DIR, { recursive: true });

    const contextA = await browser.newContext();
    const contextB = await browser.newContext();
    const pageA = await contextA.newPage();
    const pageB = await contextB.newPage();

    const pageErrors: string[] = [];
    pageA.on('pageerror', (err) => pageErrors.push(`ClientA: ${err.message}`));
    pageB.on('pageerror', (err) => pageErrors.push(`ClientB: ${err.message}`));

    // Attach WS frame recorders BEFORE navigating so every frame (including reconnect) is captured
    const recorderA = attachWsRecorder(pageA);
    const recorderB = attachWsRecorder(pageB);

    try {
      // 1. Register unique pkst_... accounts, open all 8 welcome packs & build 30-card starter decks
      const [keyA, keyB] = await Promise.all([
        registerOpenPacksAndBuildDeck(pageA, 'esper', 'PvpMindHost'),
        registerOpenPacksAndBuildDeck(pageB, 'grass', 'PvpLeafGuest'),
      ]);
      expect(keyA).not.toBe(keyB);

      // 2. Client A creates a 6-char Room Code (server assigns a random arena)
      await pageA.getByTestId('lobby-create-room-button').click();
      await expect(pageA.getByTestId('lobby-room-waiting')).toBeVisible({ timeout: 10_000 });
      const roomCode = ((await pageA.getByTestId('lobby-room-code').textContent()) ?? '').trim();
      expect(roomCode).toMatch(/^[A-Z0-9]{6}$/);

      // 3. Client B joins with the 6-char Room Code -> both enter live MatchPage
      await pageB.getByTestId('lobby-join-code-input').fill(roomCode);
      await pageB.getByTestId('lobby-join-room-button').click();

      await expect(pageA.getByTestId('active-match-stage')).toBeVisible({ timeout: 15_000 });
      await expect(pageB.getByTestId('active-match-stage')).toBeVisible({ timeout: 15_000 });

      const matchIdA = ((await pageA.getByTestId('active-match-id').textContent()) ?? '').trim();
      const matchIdB = ((await pageB.getByTestId('active-match-id').textContent()) ?? '').trim();
      expect(matchIdA).toBe(matchIdB);

      // Verify single shared WebGL2 canvas on both clients
      expect(await pageA.locator('canvas').count()).toBe(1);
      expect(await pageB.locator('canvas').count()).toBe(1);

      // 4. Both clients complete Mulligan
      await expect(pageA.getByTestId('mulligan-overlay')).toBeVisible({ timeout: 10_000 });
      await expect(pageB.getByTestId('mulligan-overlay')).toBeVisible({ timeout: 10_000 });
      await Promise.all([
        pageA.getByTestId('mulligan-confirm-button').click(),
        pageB.getByTestId('mulligan-confirm-button').click(),
      ]);
      await expect(pageA.getByTestId('mulligan-overlay')).toBeHidden({ timeout: 10_000 });
      await expect(pageB.getByTestId('mulligan-overlay')).toBeHidden({ timeout: 10_000 });

      // 5. Verify ZERO hidden-info leak right after Mulligan
      const leakCheckPostMulligan = assertZeroHiddenInfoLeak(
        recorderA,
        recorderB,
        'Post-Mulligan',
      );
      console.log(
        `[Test 1] Post-Mulligan redaction OK: verified ${leakCheckPostMulligan.checkedOpponentCards.length} opponent-only card_ids absent from ${leakCheckPostMulligan.totalFramesA} raw WS frames.`,
      );

      // 6. Play turns: summon minions/spells, activate Type Burst TWICE on Client A, assert 3rd blocked
      let clientATypeBurstActivations = 0;
      let screenshotCaptured = false;
      let safetyLoop = 0;

      while (safetyLoop < 18) {
        safetyLoop += 1;
        const active = await waitForActivePlayer(pageA, pageB);
        const activePage = active === 'A' ? pageA : pageB;
        const snap = await readMatchSnapshot(activePage);
        const turnNum = parseTurnNumber(snap.turnBadge);

        if (active === 'A') {
          const mana = parseCurrentMana(snap.manaReadout);
          const heroPowerBtn = pageA.getByTestId('hero-power-button');
          const typeBurstBtn = pageA.getByTestId('type-burst-toggle');

          // Type Burst only counts against targetable (non-Stealthed) enemy minions
          const anyEnemyMinion = pageA
            .locator('[data-testid="opponent-board-row"] [data-testid^="minion-token-"]')
            .first();
          if (
            (await anyEnemyMinion.isVisible()) &&
            clientATypeBurstActivations < 2 &&
            mana >= 2 &&
            (await heroPowerBtn.isEnabled().catch(() => false))
          ) {
            const expectedBefore = String(2 - clientATypeBurstActivations);
            const expectedAfter = String(1 - clientATypeBurstActivations);
            await expect(typeBurstBtn).toBeEnabled();
            await expect(typeBurstBtn).toHaveAttribute('data-charges', expectedBefore);

            await typeBurstBtn.click();
            await expect(typeBurstBtn).toHaveAttribute('data-active', 'true');

            await heroPowerBtn.click();
            const targetableEnemyMinion = pageA
              .locator('[data-testid="opponent-board-row"] [data-targetable="true"]')
              .first();
            if (await targetableEnemyMinion.isVisible().catch(() => false)) {
              await targetableEnemyMinion.click();

              await expect(heroPowerBtn).toHaveAttribute('data-used', 'true', { timeout: 10_000 });
              await expect(typeBurstBtn).toHaveAttribute('data-charges', expectedAfter, {
                timeout: 10_000,
              });
              clientATypeBurstActivations += 1;
            } else {
              // All enemy minions are currently Stealthed; cancel Hero Power targeting and disarm Type Burst
              await heroPowerBtn.click();
              await typeBurstBtn.click();
            }
          }

          // Play a card if any is playable with remaining mana
          await tryPlayOnePlayableCard(pageA, recorderA);

          // Capture 16:9 PvP mid-combat screenshot once we're in active combat
          if (!screenshotCaptured && clientATypeBurstActivations >= 1) {
            await pageA.waitForTimeout(300);
            await pageA.screenshot({ path: SCREENSHOT_PATH, fullPage: false });
            screenshotCaptured = true;
          }

          // Once both charges are spent, assert 3rd activation is strictly blocked
          if (clientATypeBurstActivations === 2) {
            await expect(typeBurstBtn).toHaveAttribute('data-charges', '0');
            await expect(typeBurstBtn).toBeDisabled();
            await typeBurstBtn.click({ force: true });
            await expect(typeBurstBtn).toHaveAttribute('data-active', 'false');
            break;
          }

          await pageA.getByTestId('end-turn-button').click();
          await expect(pageA.getByTestId('end-turn-button')).toBeDisabled({ timeout: 10_000 });
        } else {
          // Client B plays a card if possible and ends turn
          await tryPlayOnePlayableCard(pageB, recorderB);
          await pageB.getByTestId('end-turn-button').click();
          await expect(pageB.getByTestId('end-turn-button')).toBeDisabled({ timeout: 10_000 });
        }

        // Guard against unexpected early match end
        if (await pageA.getByTestId('post-match-modal').isVisible().catch(() => false)) {
          break;
        }
        if (turnNum >= 14) break;
      }

      expect(clientATypeBurstActivations).toBe(2);
      expect(screenshotCaptured).toBe(true);

      // 7. Simulate Client A disconnect & reconnect within the 60s grace window
      const preReloadStateA = await readSettledMatchSnapshot(pageA, recorderA);
      const reconnectedCountBefore = recorderA.parsedMessages.filter(
        (m) => m.type === 'match_reconnected',
      ).length;

      await pageA.reload({ waitUntil: 'domcontentloaded' });

      // Client A auto-reconnects (or presents Resume Match button if not auto-rejoined)
      const activeStageA = pageA.getByTestId('active-match-stage');
      const resumeBtnA = pageA.getByTestId('lobby-resume-match-button');
      await Promise.race([
        activeStageA.waitFor({ state: 'visible', timeout: 15_000 }),
        resumeBtnA.waitFor({ state: 'visible', timeout: 15_000 }),
      ]);
      if (await resumeBtnA.isVisible().catch(() => false)) {
        await resumeBtnA.click();
      }

      await expect(activeStageA).toBeVisible({ timeout: 15_000 });
      await expect(pageB.getByTestId('match-opponent-disconnected')).toBeHidden({
        timeout: 10_000,
      });

      await expect
        .poll(() =>
          recorderA.parsedMessages.filter((m) => m.type === 'match_reconnected').length,
        )
        .toBeGreaterThan(reconnectedCountBefore);

      const postReloadStateA = await readSettledMatchSnapshot(pageA, recorderA);
      expect(postReloadStateA).toEqual(preReloadStateA);
      console.log(
        `[Test 1] Reconnect state parity verified (match_reconnected received): ${JSON.stringify(postReloadStateA)}`,
      );

      // Re-verify ZERO hidden-info leak after reconnect frame!
      const leakCheckPostReconnect = assertZeroHiddenInfoLeak(
        recorderA,
        recorderB,
        'Post-Reconnect',
      );
      console.log(
        `[Test 1] Post-Reconnect redaction OK: ${leakCheckPostReconnect.checkedOpponentCards.length} opponent-only card_ids absent from ${leakCheckPostReconnect.totalFramesA} raw WS frames.`,
      );

      // 8. Ensure turn floor >= 4 turns for reward eligibility, then concede from Client B so Client A wins
      let curTurn = parseTurnNumber((await readMatchSnapshot(pageA)).turnBadge);
      while (curTurn < 4) {
        const active = await waitForActivePlayer(pageA, pageB);
        const turnPage = active === 'A' ? pageA : pageB;
        await turnPage.getByTestId('end-turn-button').click();
        await expect(turnPage.getByTestId('end-turn-button')).toBeDisabled({ timeout: 10_000 });
        curTurn = parseTurnNumber((await readMatchSnapshot(pageA)).turnBadge);
      }

      // Client B concedes -> both clients see Post-Match Reward Modal & Client A receives gold coins
      await pageB.getByTestId('match-concede-btn').click();

      await expect(pageA.getByTestId('post-match-modal')).toBeVisible({ timeout: 15_000 });
      await expect(pageB.getByTestId('post-match-modal')).toBeVisible({ timeout: 15_000 });
      await expect(pageA.getByTestId('post-match-banner')).toContainText(/Victory/i);
      await expect(pageB.getByTestId('post-match-banner')).toContainText(/Defeat/i);

      await expect(pageA.getByTestId('post-match-reward-summary')).toBeVisible();
      const goldEarnedText = (
        (await pageA.getByTestId('post-match-gold-earned').textContent()) ?? ''
      ).trim();
      const goldEarnedMatch = goldEarnedText.match(/\+(\d+)/);
      const goldEarned = goldEarnedMatch ? Number.parseInt(goldEarnedMatch[1], 10) : 0;
      expect(goldEarned).toBeGreaterThan(0);

      const goldBalanceText = (
        (await pageA.getByTestId('post-match-gold-balance').textContent()) ?? ''
      ).trim();
      const goldBalanceMatch = goldBalanceText.match(/(\d+)/);
      const goldBalance = goldBalanceMatch ? Number.parseInt(goldBalanceMatch[1], 10) : 0;
      expect(goldBalance).toBeGreaterThanOrEqual(goldEarned);

      console.log(
        `[Test 1] Post-match reward modal verified: Client A earned +${goldEarned} G (new balance: ${goldBalance} G).`,
      );

      expect(pageErrors).toEqual([]);
    } finally {
      await contextA.close();
      await contextB.close();
    }
  });

  test('Test 2: AI Match Smoke — Mulligan, Turn Progression, Canvas === 1, Zero Page Errors', async ({
    page,
  }) => {
    test.setTimeout(60_000);
    const pageErrors: string[] = [];
    page.on('pageerror', (err) => pageErrors.push(err.message));

    await registerOpenPacksAndBuildDeck(page, 'water', 'AiSmokeMisty');

    await page.getByTestId('lobby-mode-ai').click();
    await page.getByTestId('lobby-ai-class-select').selectOption('fire');
    await page.getByTestId('lobby-start-ai-button').click();

    await expect(page.getByTestId('active-match-stage')).toBeVisible({ timeout: 15_000 });
    expect(await page.locator('canvas').count()).toBe(1);

    // Complete Mulligan
    await expect(page.getByTestId('mulligan-overlay')).toBeVisible({ timeout: 10_000 });
    await page.getByTestId('mulligan-confirm-button').click();
    await expect(page.getByTestId('mulligan-overlay')).toBeHidden({ timeout: 10_000 });

    // Turn 1 -> End Turn -> wait for AI turn to complete and turn number to advance
    const endTurnBtn = page.getByTestId('end-turn-button');
    await expect(endTurnBtn).toBeEnabled({ timeout: 15_000 });
    const initialTurnNum = parseTurnNumber(
      ((await page.getByTestId('match-turn-badge').textContent()) ?? '').trim(),
    );
    await tryPlayOnePlayableCard(page);
    await endTurnBtn.click();

    await expect
      .poll(
        async () =>
          parseTurnNumber(
            ((await page.getByTestId('match-turn-badge').textContent()) ?? '').trim(),
          ),
        { timeout: 15_000 },
      )
      .toBeGreaterThan(initialTurnNum);
    await expect(endTurnBtn).toBeEnabled({ timeout: 15_000 });
    expect(await page.locator('canvas').count()).toBe(1);

    // Concede cleanly and return to lobby
    await page.getByTestId('match-concede-btn').click();
    await expect(page.getByTestId('post-match-modal')).toBeVisible({ timeout: 10_000 });
    await page.getByTestId('post-match-return-lobby').click();
    await expect(page.getByTestId('lobby-page')).toBeVisible({ timeout: 10_000 });

    expect(pageErrors).toEqual([]);
  });

  test('Test 3: 9-Board 14-Minion Performance, Draw-Call & 20-Switch GPU Leak Benchmark', async ({
    page,
  }) => {
    test.setTimeout(90_000);
    fs.mkdirSync(EVIDENCE_DIR, { recursive: true });

    const pageErrors: string[] = [];
    page.on('pageerror', (err) => pageErrors.push(err.message));

    await page.setViewportSize({ width: 1280, height: 720 });
    await page.goto(`${BASE_URL}/mockup?stress=14&perf=1`, { waitUntil: 'domcontentloaded' });

    await expect(page.getByTestId('mockup-page')).toBeVisible({ timeout: 15_000 });
    await expect(page.getByTestId('perf-hud')).toBeVisible({ timeout: 10_000 });

    // Verify 14 active minions (7 enemy + 7 friendly) and strictly 1 canvas
    const enemyCount = await page
      .locator('[data-testid="enemy-board-row"] [data-testid^="minion-token-"]')
      .count();
    const friendlyCount = await page
      .locator('[data-testid="board-drop-zone"] [data-testid^="minion-token-"]')
      .count();
    expect(enemyCount).toBe(7);
    expect(friendlyCount).toBe(7);
    expect(await page.locator('canvas').count()).toBe(1);

    // Allow initial 16 rigs (14 minions + 2 heroes) to finish syncing into BoardManager
    await page.waitForTimeout(600);

    async function readPerfHud() {
      const hud = page.getByTestId('perf-hud');
      const boardId = (await hud.getAttribute('data-board-id')) ?? '';
      const fps = Number(await hud.getAttribute('data-fps'));
      const drawCalls = Number(await hud.getAttribute('data-draw-calls'));
      const activeRigs = Number(await hud.getAttribute('data-active-rigs'));
      const geometries = Number(await hud.getAttribute('data-geometries'));
      const textures = Number(await hud.getAttribute('data-textures'));
      const canvasCount = await page.locator('canvas').count();
      return { boardId, fps, drawCalls, activeRigs, geometries, textures, canvasCount };
    }

    async function sampleFrameTimings(frames = 20) {
      return page.evaluate(async (targetFrames) => {
        const deltas: number[] = [];
        let last = performance.now();
        await new Promise<void>((resolve) => {
          let count = 0;
          const step = (now: number) => {
            const dt = now - last;
            last = now;
            if (count > 0 && dt > 0) {
              deltas.push(dt);
            }
            count += 1;
            if (count >= targetFrames + 1) {
              resolve();
            } else {
              requestAnimationFrame(step);
            }
          };
          requestAnimationFrame(step);
        });
        const sorted = [...deltas].sort((a, b) => a - b);
        const medianFrameMs = sorted[Math.floor(sorted.length / 2)] ?? 16.67;
        const p95FrameMs = sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * 0.95))] ?? medianFrameMs;
        const avgFrameMs =
          deltas.reduce((sum, v) => sum + v, 0) / Math.max(1, deltas.length);
        const round2 = (n: number) => Math.round(n * 100) / 100;
        return {
          samples: deltas.length,
          medianFrameMs: round2(medianFrameMs),
          p95FrameMs: round2(p95FrameMs),
          avgFps: round2(1000 / Math.max(0.1, avgFrameMs)),
          p95Fps: round2(1000 / Math.max(0.1, p95FrameMs)),
        };
      }, frames);
    }

    const boardResults: Array<{
      index: number;
      boardId: string;
      name: string;
      canvasCount: number;
      drawCalls: number;
      activeRigs: number;
      geometries: number;
      textures: number;
      hudFps: number;
      medianFrameMs: number;
      p95FrameMs: number;
      avgFps: number;
      p95Fps: number;
    }> = [];

    const boardTabs = page.locator('[data-testid^="board-tab-"]');
    await expect(boardTabs).toHaveCount(9);
    const boardIds = await boardTabs.evaluateAll((tabs) =>
      tabs.map((tab) => (tab as HTMLElement).dataset.testid!.replace('board-tab-', '')),
    );

    for (const [index, boardId] of boardIds.entries()) {
      await page.getByTestId(`board-tab-${boardId}`).click();
      await expect(page.getByTestId('perf-hud')).toHaveAttribute('data-board-id', boardId, {
        timeout: 10_000,
      });
      await page.waitForTimeout(300);

      const timing = await sampleFrameTimings(20);
      const hud = await readPerfHud();

      expect(hud.canvasCount, `${boardId}: canvasCount must be 1`).toBe(1);
      expect(hud.drawCalls, `${boardId}: drawCalls must be <= 100`).toBeLessThanOrEqual(100);
      expect(hud.activeRigs, `${boardId}: activeRigs must be <= 16`).toBeLessThanOrEqual(16);

      boardResults.push({
        index,
        boardId,
        name: (await page.getByTestId(`board-tab-${boardId}`).innerText()).trim(),
        canvasCount: hud.canvasCount,
        drawCalls: hud.drawCalls,
        activeRigs: hud.activeRigs,
        geometries: hud.geometries,
        textures: hud.textures,
        hudFps: hud.fps,
        medianFrameMs: timing.medianFrameMs,
        p95FrameMs: timing.p95FrameMs,
        avgFps: timing.avgFps,
        p95Fps: timing.p95Fps,
      });
    }

    // 20 rapid board switches GPU leak test (start & end on board 0 for apples-to-apples delta)
    const baseBoardId = boardIds[0];
    await page.getByTestId(`board-tab-${baseBoardId}`).click();
    await expect(page.getByTestId('perf-hud')).toHaveAttribute('data-board-id', baseBoardId);
    await page.waitForTimeout(300);
    const baseline = await readPerfHud();

    let maxGeometries = baseline.geometries;
    let maxTextures = baseline.textures;
    let maxDrawCalls = baseline.drawCalls;

    for (let i = 1; i <= 20; i += 1) {
      const targetBoardId = i === 20 ? baseBoardId : boardIds[i % boardIds.length];
      await page.getByTestId(`board-tab-${targetBoardId}`).click();
      await expect(page.getByTestId('perf-hud')).toHaveAttribute('data-board-id', targetBoardId);
      const snap = await readPerfHud();
      if (snap.geometries > maxGeometries) maxGeometries = snap.geometries;
      if (snap.textures > maxTextures) maxTextures = snap.textures;
      if (snap.drawCalls > maxDrawCalls) maxDrawCalls = snap.drawCalls;
    }

    await page.waitForTimeout(300);
    const finalSnap = await readPerfHud();
    const geometriesDelta = finalSnap.geometries - baseline.geometries;
    const texturesDelta = finalSnap.textures - baseline.textures;

    expect(finalSnap.canvasCount).toBe(1);
    expect(maxDrawCalls).toBeLessThanOrEqual(100);
    expect(geometriesDelta, '20-switch GPU geometry leak detected').toBeLessThanOrEqual(0);
    expect(texturesDelta, '20-switch GPU texture leak detected').toBeLessThanOrEqual(0);
    expect(pageErrors).toEqual([]);

    const perfReport = {
      timestamp: new Date().toISOString(),
      viewport: '1280x720',
      minionsActive: enemyCount + friendlyCount,
      boardsTested: boardResults.length,
      allCanvasCountEq1: boardResults.every((b) => b.canvasCount === 1) && finalSnap.canvasCount === 1,
      maxDrawCallsAcrossAllBoards: Math.max(...boardResults.map((b) => b.drawCalls), maxDrawCalls),
      maxActiveRigsAcrossAllBoards: Math.max(...boardResults.map((b) => b.activeRigs)),
      boards: boardResults,
      rapidSwitchGpuLeakBenchmark: {
        switches: 20,
        baselineBoardId: baseBoardId,
        baselineGeometries: baseline.geometries,
        finalGeometries: finalSnap.geometries,
        geometriesDelta,
        maxGeometriesObserved: maxGeometries,
        baselineTextures: baseline.textures,
        finalTextures: finalSnap.textures,
        texturesDelta,
        maxTexturesObserved: maxTextures,
        leakDetected: geometriesDelta > 0 || texturesDelta > 0,
      },
      pageErrorsCount: pageErrors.length,
    };

    fs.writeFileSync(PERF_JSON_PATH, `${JSON.stringify(perfReport, null, 2)}\n`, 'utf-8');
    console.log('=== PERF_REPORT_JSON_START ===');
    console.log(JSON.stringify(perfReport, null, 2));
    console.log('=== PERF_REPORT_JSON_END ===');
  });
});
