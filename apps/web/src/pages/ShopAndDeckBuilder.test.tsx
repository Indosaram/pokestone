import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  SESSION_TOKEN_STORAGE_KEY,
  STARTER_CLASS_OPTIONS,
  hydrateSession,
  resetAuthStore,
} from '../state/authStore';
import {
  buildOwnedMap,
  canAddCardToDeck,
  computeManaCurve,
  type CollectionResponse,
  type OpenBulkPacksResponse,
  type OpenPackResponse,
  type PulledCard,
} from '../state/collectionApi';
import { DeckBuilderPage } from './DeckBuilderPage';
import { ShopPage } from './ShopPage';

const MOCK_SESSION_TOKEN =
  'pksess_111122223333444455556666777788889999aaaabbbbccccddddeeeeffff';

const MOCK_ACCOUNT = {
  id: 12,
  public_id: 'abc123def456',
  nickname: 'AshKetchum',
  starter_class: 'fire' as const,
  gold: 40,
  welcome_packs_remaining: 8,
  pity_counter: 5,
  created_at: 1735200000,
};

function mockJson(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

async function seedAuthenticatedUser(overrides: Partial<typeof MOCK_ACCOUNT> = {}) {
  window.localStorage.setItem(SESSION_TOKEN_STORAGE_KEY, MOCK_SESSION_TOKEN);
  const authFetch = vi
    .fn()
    .mockResolvedValueOnce(mockJson(200, { ...MOCK_ACCOUNT, ...overrides }));
  await hydrateSession(authFetch as unknown as typeof fetch);
}

describe('ShopPage & DeckBuilderPage', () => {
  beforeEach(() => {
    resetAuthStore();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('ShopPage disables Buy Standard Pack when gold < 100, opens welcome pack with UUID idempotency_key, and shows duplicate refund toast', async () => {
    await seedAuthenticatedUser({ gold: 40, welcome_packs_remaining: 8, pity_counter: 5 });

    const initialCollection: CollectionResponse = {
      cards: [{ card_id: 'fire_01', normal_count: 2, golden_count: 0 }],
      gold: 40,
      welcome_packs_remaining: 8,
      pity_counter: 5,
      starter_class: 'fire',
      quests: [
        {
          id: 1,
          quest_type: 'play_matches',
          description: 'Play 3 legitimate matches',
          target_count: 3,
          progress: 1,
          reward_gold: 100,
          completed: false,
          claimed: false,
        },
      ],
    };

    const openResponse: OpenPackResponse = {
      pack_type: 'welcome',
      idempotency_key: 'test-key',
      idempotent_replay: false,
      cards: [
        {
          card_id: 'fire_01',
          name: 'Charmander',
          rarity: 'Common',
          finish: 'Normal',
          class: 'Fire',
          is_duplicate_refund: true,
          refunded_gold: 5,
        },
        {
          card_id: 'fire_02',
          name: 'Charmeleon',
          rarity: 'Common',
          finish: 'Normal',
          class: 'Fire',
          is_duplicate_refund: false,
          refunded_gold: 0,
        },
        {
          card_id: 'fire_07',
          name: 'Ninetales',
          rarity: 'Rare',
          finish: 'Golden',
          class: 'Fire',
          is_duplicate_refund: false,
          refunded_gold: 0,
        },
        {
          card_id: 'neutral_01',
          name: 'Caterpie',
          rarity: 'Common',
          finish: 'Normal',
          class: null,
          is_duplicate_refund: false,
          refunded_gold: 0,
        },
        {
          card_id: 'neutral_02',
          name: 'Metapod',
          rarity: 'Common',
          finish: 'Normal',
          class: null,
          is_duplicate_refund: false,
          refunded_gold: 0,
        },
      ],
      gold_spent: 0,
      gold_refunded: 5,
      gold_balance: 45,
      welcome_packs_remaining: 7,
      pity_counter: 6,
    };

    const refreshedCollection: CollectionResponse = {
      ...initialCollection,
      gold: 45,
      welcome_packs_remaining: 7,
      pity_counter: 6,
    };

    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(mockJson(200, initialCollection))
      .mockResolvedValueOnce(mockJson(200, openResponse))
      .mockResolvedValueOnce(mockJson(200, refreshedCollection));

    render(<ShopPage fetchImpl={fetchMock as unknown as typeof fetch} burstDurationMs={0} />);

    // Wait for initial collection load
    await waitFor(() => {
      expect(screen.getByTestId('shop-gold-balance').textContent).toContain('40 G');
    });
    expect(screen.getByTestId('welcome-packs-remaining').textContent).toContain('8 / 8');
    expect(screen.getByTestId('shop-pity-counter').textContent).toContain('5 / 40');

    // Buy Standard Pack MUST be strictly disabled when gold < 100
    const buyBtn = screen.getByTestId('buy-standard-pack-button') as HTMLButtonElement;
    expect(buyBtn.disabled).toBe(true);

    // Open Welcome Pack
    fireEvent.click(screen.getByTestId('open-welcome-pack-button'));

    await waitFor(() => {
      expect(screen.getByTestId('shop-pack-opener-stage')).toBeTruthy();
    });

    // Verify POST /api/gacha/open payload includes UUID idempotency_key
    const postCall = fetchMock.mock.calls.find((c) => c[0] === '/api/gacha/open');
    expect(postCall).toBeTruthy();
    const sentBody = JSON.parse(String((postCall?.[1] as RequestInit)?.body ?? '{}')) as {
      pack_type: string;
      idempotency_key: string;
    };
    expect(sentBody.pack_type).toBe('welcome');
    expect(sentBody.idempotency_key.length).toBeGreaterThan(8);

    // Duplicate auto-refund toast is shown
    expect(screen.getByTestId('duplicate-refund-toast').textContent).toContain('+5G');
    expect(screen.getByTestId('shop-gold-balance').textContent).toContain('45 G');
    expect(screen.getByTestId('shop-pity-counter').textContent).toContain('6 / 40');

    // Open sealed pack, flip all 5 cards, and claim
    fireEvent.click(screen.getByTestId('sealed-pack'));
    for (let i = 0; i < 5; i += 1) {
      fireEvent.click(screen.getByTestId(`pack-card-back-${i}`));
    }
    fireEvent.click(screen.getByTestId('pack-done-button'));

    await waitFor(() => {
      expect(screen.getByTestId('pack-claimed-notice')).toBeTruthy();
    });
  });

  it('ShopPage handles server error gracefully when purchasing a standard pack', async () => {
    await seedAuthenticatedUser({ gold: 100, welcome_packs_remaining: 0, pity_counter: 10 });

    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        mockJson(200, {
          cards: [],
          gold: 100,
          welcome_packs_remaining: 0,
          pity_counter: 10,
          starter_class: 'fire',
          quests: [],
        }),
      )
      .mockResolvedValueOnce(
        mockJson(400, {
          error: 'insufficient_gold',
          message: 'At least 100 coins are required to open a pack.',
        }),
      );

    render(<ShopPage fetchImpl={fetchMock as unknown as typeof fetch} />);

    const buyBtn = (await screen.findByTestId('buy-standard-pack-button')) as HTMLButtonElement;
    await waitFor(() => expect(buyBtn.disabled).toBe(false));

    fireEvent.click(buyBtn);

    const errBanner = await screen.findByTestId('shop-error');
    expect(errBanner.textContent).toContain('At least 100 coins');
  });

  it('ShopPage opens all 8 Welcome Packs in one bulk call and supports Standard & Class bulk steppers', async () => {
    await seedAuthenticatedUser({ gold: 600, welcome_packs_remaining: 8, pity_counter: 2 });

    const initialCollection: CollectionResponse = {
      cards: [],
      gold: 600,
      dust: 20,
      welcome_packs_remaining: 8,
      pity_counter: 2,
      starter_class: 'fire',
      class_pack_tickets: { fire: 2 },
      quests: [],
    };

    const makeCards = (count: number): PulledCard[] =>
      Array.from({ length: count * 5 }, (_, idx) => ({
        card_id: idx === 0 ? 'fire_14' : idx % 5 === 1 ? 'fire_07' : 'fire_01',
        name: idx === 0 ? 'Charizard' : idx % 5 === 1 ? 'Ninetales' : 'Charmander',
        rarity: idx === 0 ? 'Legendary' : idx % 5 === 1 ? 'Rare' : 'Common',
        finish: idx === 0 ? 'Golden' : 'Normal',
        class: 'Fire',
        is_duplicate_refund: idx >= 10,
        refunded_gold: idx >= 10 ? 5 : 0,
      }));

    const welcomeBulkResp: OpenBulkPacksResponse = {
      pack_type: 'welcome',
      packs_opened: 8,
      idempotency_key: 'bulk-w-1',
      idempotent_replay: false,
      cards: makeCards(8),
      gold_spent: 0,
      gold_refunded: 150,
      gold_balance: 750,
      dust_earned: 380,
      dust_balance: 400,
      welcome_packs_remaining: 0,
      pity_counter: 0,
      class_pack_tickets: { fire: 2 },
    };

    const afterWelcomeCollection: CollectionResponse = {
      ...initialCollection,
      gold: 750,
      dust: 400,
      welcome_packs_remaining: 0,
      pity_counter: 0,
    };

    const stdBulkResp: OpenBulkPacksResponse = {
      pack_type: 'standard',
      packs_opened: 7,
      idempotency_key: 'bulk-s-1',
      idempotent_replay: false,
      cards: makeCards(7),
      gold_spent: 700,
      gold_refunded: 0,
      gold_balance: 50,
      dust_earned: 70,
      dust_balance: 470,
      welcome_packs_remaining: 0,
      pity_counter: 7,
      class_pack_tickets: { fire: 2 },
    };

    const afterStdCollection: CollectionResponse = {
      ...afterWelcomeCollection,
      gold: 50,
      dust: 470,
      pity_counter: 7,
    };

    const classBulkResp: OpenBulkPacksResponse = {
      pack_type: 'class',
      packs_opened: 2,
      idempotency_key: 'bulk-c-1',
      idempotent_replay: false,
      cards: makeCards(2),
      gold_spent: 0,
      gold_refunded: 0,
      gold_balance: 50,
      dust_earned: 20,
      dust_balance: 490,
      welcome_packs_remaining: 0,
      pity_counter: 9,
      target_class: 'fire',
      free_class_packs_used: 2,
      class_pack_tickets: {},
    };

    const afterClassCollection: CollectionResponse = {
      ...afterStdCollection,
      dust: 490,
      pity_counter: 9,
      class_pack_tickets: {},
    };

    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(mockJson(200, initialCollection))
      .mockResolvedValueOnce(mockJson(200, welcomeBulkResp))
      .mockResolvedValueOnce(mockJson(200, afterWelcomeCollection))
      .mockResolvedValueOnce(mockJson(200, stdBulkResp))
      .mockResolvedValueOnce(mockJson(200, afterStdCollection))
      .mockResolvedValueOnce(mockJson(200, classBulkResp))
      .mockResolvedValueOnce(mockJson(200, afterClassCollection));

    render(<ShopPage fetchImpl={fetchMock as unknown as typeof fetch} burstDurationMs={0} />);

    // 1. Open all 8 Welcome Packs in one bulk action
    const openAllWelcomeBtn = await screen.findByTestId('open-all-welcome-packs-button');
    expect(openAllWelcomeBtn.textContent).toContain('8');
    fireEvent.click(openAllWelcomeBtn);

    await waitFor(() => {
      expect(screen.getByTestId('mass-pack-count-badge').textContent).toBe('×8');
    });

    const welcomePost = fetchMock.mock.calls.find((c) => c[0] === '/api/gacha/open-bulk');
    expect(welcomePost).toBeTruthy();
    const welcomeBody = JSON.parse(String((welcomePost?.[1] as RequestInit)?.body ?? '{}')) as {
      pack_type: string;
      count: number;
      idempotency_key: string;
    };
    expect(welcomeBody.pack_type).toBe('welcome');
    expect(welcomeBody.count).toBe(8);
    expect(welcomeBody.idempotency_key.length).toBeGreaterThan(8);

    fireEvent.click(screen.getByTestId('sealed-pack'));
    expect(screen.getByTestId('mass-pack-results')).toBeTruthy();
    fireEvent.click(screen.getByTestId('pack-done-button'));

    await waitFor(() => {
      expect(screen.getByTestId('welcome-packs-remaining').textContent).toContain('0 / 8');
    });
    expect(screen.getByTestId('pack-claimed-notice').textContent).toContain('8');

    // 2. Standard pack stepper -> click Max (750G -> 7 packs) and bulk open
    fireEvent.click(screen.getByTestId('standard-bulk-max'));
    expect(screen.getByTestId('standard-bulk-count').textContent).toContain('7');
    fireEvent.click(screen.getByTestId('bulk-standard-pack-button'));

    await waitFor(() => {
      expect(screen.getByTestId('mass-pack-count-badge').textContent).toBe('×7');
    });
    fireEvent.click(screen.getByTestId('sealed-pack'));
    fireEvent.click(screen.getByTestId('pack-done-button'));

    // 3. Class pack defaults to 2 free tickets (0G) and opens both free tickets at once
    await waitFor(() => {
      expect(screen.getByTestId('class-bulk-count').textContent).toContain('2');
    });
    fireEvent.click(screen.getByTestId('bulk-class-pack-button'));
    await waitFor(() => {
      expect(screen.getByTestId('mass-pack-count-badge').textContent).toBe('×2');
    });
    const classPost = fetchMock.mock.calls.filter((c) => c[0] === '/api/gacha/open-bulk')[2];
    const classBody = JSON.parse(String((classPost?.[1] as RequestInit)?.body ?? '{}')) as {
      pack_type: string;
      count: number;
      hero_class: string;
    };
    expect(classBody.pack_type).toBe('class');
    expect(classBody.count).toBe(2);
    expect(classBody.hero_class).toBe('fire');
  });

  it('enforces strict ownership, finish, and rarity copy caps in canAddCardToDeck & mana curve', () => {
    const owned = buildOwnedMap([
      { card_id: 'fire_01', normal_count: 1, golden_count: 1 }, // Common, max 2 combined
      { card_id: 'fire_14', normal_count: 1, golden_count: 1 }, // Legendary, max 1 combined
    ]);

    // Unowned card cannot be added
    expect(canAddCardToDeck('fire_02', 'normal', [], owned, 'Fire').allowed).toBe(false);
    // Cannot add more Normal copies than owned (owns 1 Normal)
    expect(
      canAddCardToDeck('fire_01', 'normal', [{ card_id: 'fire_01', finish: 'normal' }], owned, 'Fire')
        .allowed,
    ).toBe(false);
    // Can add 1 Golden alongside 1 Normal for non-Legendary (total 2)
    expect(
      canAddCardToDeck('fire_01', 'golden', [{ card_id: 'fire_01', finish: 'normal' }], owned, 'Fire')
        .allowed,
    ).toBe(true);
    // Legendary strictly capped at 1 combined copy even if both Normal & Golden are owned
    expect(
      canAddCardToDeck('fire_14', 'golden', [{ card_id: 'fire_14', finish: 'normal' }], owned, 'Fire')
        .allowed,
    ).toBe(false);

    const curve = computeManaCurve([
      { card_id: 'fire_01', finish: 'normal' }, // cost 1
      { card_id: 'fire_14', finish: 'golden' }, // cost 8 -> bucket 7+
    ]);
    expect(curve[1]).toBe(1);
    expect(curve[7]).toBe(1);
  });

  it('DeckBuilderPage dims unowned cards, blocks adding unowned cards, and supports smart Auto-Build with locked cards and archetypes', async () => {
    await seedAuthenticatedUser({ gold: 0, welcome_packs_remaining: 0, pity_counter: 8 });

    // Build owned cards sample
    const ownedCards = [
      { card_id: 'fire_01', normal_count: 1, golden_count: 1 },
      { card_id: 'fire_02', normal_count: 2, golden_count: 0 },
      { card_id: 'neutral_01', normal_count: 2, golden_count: 0 },
    ];

    const autoDeckCards = [
      { card_id: 'fire_01', finish: 'normal' as const },
      { card_id: 'fire_01', finish: 'golden' as const },
      ...Array.from({ length: 28 }, (_, i) => ({
        card_id: i < 14 ? 'fire_02' : 'neutral_01',
        finish: 'normal' as const,
      })),
    ];

    const autoBuildResponse = {
      hero_class: 'fire',
      cards: autoDeckCards,
      summary: {
        requested_archetype: 'aggro',
        resolved_archetype: 'aggro',
        score: 88,
        average_cost: 2.9,
        minion_count: 22,
        spell_count: 6,
        weapon_count: 2,
        secret_count: 0,
        class_card_count: 18,
        neutral_card_count: 12,
        evolution_pairs: [{ base_card_id: 'fire_01', evolved_card_id: 'fire_02' }],
        synergy_tags: ['Evolution', 'Aggro Pressure'],
      },
    };

    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        mockJson(200, {
          cards: ownedCards,
          gold: 0,
          welcome_packs_remaining: 0,
          pity_counter: 8,
          starter_class: 'fire',
          quests: [],
        }),
      )
      .mockResolvedValueOnce(mockJson(200, { decks: [] }))
      .mockResolvedValueOnce(mockJson(200, autoBuildResponse));

    render(<DeckBuilderPage fetchImpl={fetchMock as unknown as typeof fetch} />);

    // All 9 class tabs rendered
    expect(STARTER_CLASS_OPTIONS).toHaveLength(9);
    await waitFor(() => {
      expect(screen.getByTestId('collection-card-fire_01')).toBeTruthy();
    });

    // Owned card displays Normal & Golden counts and showcases Golden finish when owned
    expect(screen.getByTestId('owned-normal-fire_01').textContent).toContain('1');
    expect(screen.getByTestId('owned-golden-fire_01').textContent).toContain('1');
    expect(screen.getByTestId('card-view-fire_01').getAttribute('data-finish')).toBe('golden');
    expect(screen.getByTestId('card-view-fire_02').getAttribute('data-finish')).toBe('normal');

    // Unowned card (fire_03) is dimmed and strictly non-addable
    const unownedCard = screen.getByTestId('collection-card-fire_03');
    expect(unownedCard.getAttribute('data-unowned')).toBe('true');
    expect(screen.getByTestId('unowned-badge-fire_03')).toBeTruthy();
    fireEvent.click(unownedCard.querySelector('[data-testid="card-view-fire_03"]')!);
    expect(screen.getByTestId('deck-card-count').textContent).toBe('0 / 30');

    // Add owned Normal + Golden of fire_01 (partial deck -> button becomes Complete & locks cards)
    fireEvent.click(screen.getByTestId('add-normal-fire_01'));
    expect(screen.getByTestId('deck-card-count').textContent).toBe('1 / 30');
    expect((screen.getByTestId('add-normal-fire_01') as HTMLButtonElement).disabled).toBe(true);

    fireEvent.click(screen.getByTestId('add-golden-fire_01'));
    expect(screen.getByTestId('deck-card-count').textContent).toBe('2 / 30');
    expect((screen.getByTestId('add-golden-fire_01') as HTMLButtonElement).disabled).toBe(true);

    // Switch archetype to Aggro and click Complete (auto-starter-button) -> sends locked_cards to /api/decks/auto-build
    fireEvent.click(screen.getByTestId('archetype-tab-aggro'));
    fireEvent.click(screen.getByTestId('auto-starter-button'));
    await waitFor(() => {
      expect(screen.getByTestId('deck-card-count').textContent).toBe('30 / 30');
    });

    const autoCall = fetchMock.mock.calls[2];
    expect(String(autoCall[0])).toContain('/api/decks/auto-build');
    const reqBody = JSON.parse(String((autoCall[1] as RequestInit).body));
    expect(reqBody.archetype).toBe('aggro');
    expect(reqBody.locked_cards).toEqual([
      { card_id: 'fire_01', finish: 'normal' },
      { card_id: 'fire_01', finish: 'golden' },
    ]);

    expect(screen.getByTestId('deck-analysis-bar').textContent).toContain('Aggro');
    expect(screen.getByTestId('deck-analysis-bar').textContent).toContain('1.9');
    expect(screen.getByTestId('deck-analysis-bar').textContent).toContain('Evo ×1');
    expect(screen.getByTestId('deck-status-toast').textContent).toContain('2');
    expect((screen.getByTestId('save-deck-button') as HTMLButtonElement).disabled).toBe(false);
  });
});
