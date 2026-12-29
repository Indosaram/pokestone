import rawCardCatalog from '../assets/cardCatalog.json';
import {
  type CardClass,
  type CardFinish,
  type HeroClass,
  type PokemonType,
  type Rarity,
} from '../assets/manifest';
import type { CardKind, CardViewData } from '../components/CardView';
import type { CardKeyword } from '../components/typeEffectiveness';
import { cardText, moveName, pokemonName, serverText, t } from '../i18n';
import {
  getApiBase,
  getAuthState,
  handleAccountSuspended,
  handleSessionExpired,
  type StarterClassSlug,
} from './authStore';

export type ApiCardFinish = 'normal' | 'golden';
export type PackType = 'welcome' | 'standard' | 'class';

export const PACK_COST_GOLD = 100;
export const CLASS_PACK_COST_GOLD = 120;
export const LEGENDARY_PITY_THRESHOLD = 40;
export const MAX_BULK_OPEN_PACKS = 40;
export const DECK_SIZE = 30;

export function craftCostDust(rarity: Rarity, finish: ApiCardFinish = 'normal'): number {
  if (finish === 'golden') {
    switch (rarity) {
      case 'Common':
        return 160;
      case 'Rare':
        return 400;
      case 'Epic':
        return 1200;
      case 'Legendary':
        return 2400;
    }
  }
  switch (rarity) {
    case 'Common':
      return 40;
    case 'Rare':
      return 100;
    case 'Epic':
      return 300;
    case 'Legendary':
      return 800;
  }
}

/** Percent chances per card, as rolled by the server's `gacha.rs`. */
export const PACK_RATES: ReadonlyArray<{ rarity: Rarity; chance: number; golden: number }> = [
  { rarity: 'Common', chance: 71.6, golden: 2 },
  { rarity: 'Rare', chance: 22.8, golden: 5 },
  { rarity: 'Epic', chance: 4.5, golden: 5 },
  { rarity: 'Legendary', chance: 1.1, golden: 5 },
];

export interface QuestSummary {
  id: number;
  quest_type: string;
  description: string;
  target_count: number;
  progress: number;
  reward_gold: number;
  reward_dust?: number;
  completed: boolean;
  claimed: boolean;
}

export interface PokedexMilestoneStatus {
  id: string;
  threshold: number;
  reward_gold: number;
  reward_dust: number;
  claimed: boolean;
  claimable: boolean;
}

export interface PokedexSummary {
  unique_owned: number;
  shiny_unique_owned: number;
  total_collectible: number;
  milestones: PokedexMilestoneStatus[];
}

export interface CollectionCardItem {
  card_id: string;
  normal_count: number;
  golden_count: number;
}

export interface CollectionResponse {
  cards: CollectionCardItem[];
  gold: number;
  dust?: number;
  welcome_packs_remaining: number;
  pity_counter: number;
  starter_class: string;
  class_pack_tickets?: Record<string, number>;
  quests: QuestSummary[];
  challenge_quests?: QuestSummary[];
  pokedex?: PokedexSummary | null;
}

export interface EconomyStatusResponse {
  gold: number;
  dust?: number;
  welcome_packs_remaining: number;
  pity_counter: number;
  pity_threshold: number;
  pack_cost_gold: number;
  class_pack_cost_gold?: number;
  class_pack_tickets?: Record<string, number>;
  quests: QuestSummary[];
  challenge_quests?: QuestSummary[];
}

export interface CraftCardResponse {
  card_id: string;
  finish: ApiCardFinish;
  dust_spent: number;
  dust_balance: number;
  normal_count: number;
  golden_count: number;
}

export interface ClaimPokedexMilestoneResponse {
  milestone_id: string;
  reward_gold: number;
  reward_dust: number;
  gold_balance: number;
  dust_balance: number;
  pokedex: PokedexSummary;
}

export interface RerollQuestResponse {
  challenge_quests: QuestSummary[];
}

export interface PulledCard {
  card_id: string;
  name: string;
  rarity: Rarity;
  finish: ApiCardFinish | 'Normal' | 'Golden';
  class: HeroClass | null;
  is_duplicate_refund: boolean;
  refunded_gold: number;
}

export interface PackCandyAward {
  card_id: string;
  name: string;
  amount: number;
}

export interface OpenPackResponse {
  pack_type: PackType;
  idempotency_key: string;
  idempotent_replay: boolean;
  cards: PulledCard[];
  gold_spent: number;
  gold_refunded: number;
  gold_balance: number;
  dust_earned?: number;
  dust_balance?: number;
  welcome_packs_remaining: number;
  pity_counter: number;
  target_class?: string | null;
  free_class_pack_used?: boolean;
  candy_earned?: PackCandyAward[];
}

export interface OpenBulkPacksResponse {
  pack_type: PackType;
  packs_opened: number;
  idempotency_key: string;
  idempotent_replay: boolean;
  cards: PulledCard[];
  gold_spent: number;
  gold_refunded: number;
  gold_balance: number;
  dust_earned?: number;
  dust_balance?: number;
  welcome_packs_remaining: number;
  pity_counter: number;
  target_class?: string | null;
  free_class_packs_used?: number;
  class_pack_tickets?: Record<string, number>;
  candy_earned?: PackCandyAward[];
}

export interface DeckCardDto {
  card_id: string;
  finish: ApiCardFinish;
}

export interface DeckResponse {
  id: number;
  name: string;
  hero_class: string;
  cards: DeckCardDto[];
  created_at: number;
  updated_at: number;
}

export interface ListDecksResponse {
  decks: DeckResponse[];
}

export interface DeleteDeckResponse {
  deleted: boolean;
  id: number;
}

export interface SaveDeckRequest {
  name: string;
  hero_class: string;
  cards: DeckCardDto[];
}

export type DeckArchetype = 'auto' | 'aggro' | 'midrange' | 'control';

export interface EvolutionPairDto {
  base_card_id: string;
  evolved_card_id: string;
}

export interface AutoDeckSummary {
  requested_archetype: DeckArchetype;
  resolved_archetype: DeckArchetype;
  score: number;
  average_cost: number;
  minion_count: number;
  spell_count: number;
  weapon_count: number;
  secret_count: number;
  class_card_count: number;
  neutral_card_count: number;
  evolution_pairs: EvolutionPairDto[];
  synergy_tags: string[];
}

export interface AutoStarterDeckRequest {
  hero_class?: string;
  name?: string;
  archetype?: DeckArchetype;
  locked_cards?: DeckCardDto[];
  prefer_golden?: boolean;
  seed?: number;
}

export interface AutoBuildDeckRequest {
  hero_class?: string;
  archetype?: DeckArchetype;
  locked_cards?: DeckCardDto[];
  prefer_golden?: boolean;
  seed?: number;
}

export interface AutoBuildDeckResponse {
  hero_class: string;
  cards: DeckCardDto[];
  summary: AutoDeckSummary;
}

export interface CatalogCard {
  cardId: string;
  name: string;
  dexId: number;
  heroClass: CardClass;
  pokemonType: PokemonType;
  rarity: Rarity;
  kind: CardKind;
  cost: number;
  attack?: number;
  health?: number;
  keywords: CardKeyword[];
  spellDamage?: number;
  text: string;
  /** Dex number of the earlier stage this minion can be played onto. */
  evolvesFrom?: number;
  /** Localized name of the earlier stage this minion evolves from, if any. */
  evolvesFromName?: string;
  /** Has an ability that keeps working while the minion is on the board. */
  ongoing?: boolean;
}

export interface OwnedCounts {
  normal: number;
  golden: number;
}

export class CollectionApiError extends Error {
  readonly status: number;
  readonly code: string;

  constructor(status: number, code: string, message: string) {
    super(serverText(message));
    this.name = 'CollectionApiError';
    this.status = status;
    this.code = code;
  }
}

const englishCatalog = rawCardCatalog as unknown as CatalogCard[];

function resolveEvolvesFromName(card: CatalogCard): string | undefined {
  if (!card.evolvesFrom) return undefined;
  const earlier = englishCatalog.find(
    (other) => other.kind === 'Minion' && other.dexId === card.evolvesFrom,
  );
  return earlier ? pokemonName(earlier.name, earlier.dexId) : undefined;
}

/** Rules text as shown on the card, with the earlier stage first when there is one. */
function shownText(card: CatalogCard, evolvesFromName?: string): string {
  const text = cardText(card.text);
  if (!evolvesFromName) return text;
  return `${t('Evolves from {0}.', evolvesFromName)} ${text}`;
}

export const CARD_CATALOG: readonly CatalogCard[] = englishCatalog.map((card) => {
  const evolvesFromName = resolveEvolvesFromName(card);
  return {
    ...card,
    name: card.kind === 'Minion' ? pokemonName(card.name, card.dexId) : moveName(card.name),
    evolvesFromName,
    text: shownText(card, evolvesFromName),
  };
});

const catalogById = new Map<string, CatalogCard>(
  CARD_CATALOG.map((card) => [card.cardId, card]),
);

export function getCatalogCard(cardId: string): CatalogCard | undefined {
  return catalogById.get(cardId);
}

export function normalizeFinish(raw: string | undefined): ApiCardFinish {
  return raw?.toLowerCase() === 'golden' ? 'golden' : 'normal';
}

export function maxCopiesForRarity(rarity: Rarity): number {
  return rarity === 'Legendary' ? 1 : 2;
}

const cardViewDataCache = new WeakMap<CatalogCard, Partial<Record<CardFinish, CardViewData>>>();

export function toCardViewData(card: CatalogCard, finish: CardFinish = 'normal'): CardViewData {
  let byFinish = cardViewDataCache.get(card);
  const cached = byFinish?.[finish];
  if (cached) return cached;
  const viewData: CardViewData = {
    cardId: card.cardId,
    name: card.name,
    dexId: card.dexId,
    heroClass: card.heroClass,
    pokemonType: card.pokemonType,
    kind: card.kind,
    rarity: card.rarity,
    finish,
    cost: card.cost,
    attack: card.attack,
    health: card.health,
    keywords: card.keywords,
    spellDamage: card.spellDamage,
    evolvesFromName: card.evolvesFromName,
    text: card.text,
  };
  if (!byFinish) {
    byFinish = {};
    cardViewDataCache.set(card, byFinish);
  }
  byFinish[finish] = viewData;
  return viewData;
}

export function pulledCardToCardViewData(pulled: PulledCard, slotIndex: number): CardViewData {
  const finish = normalizeFinish(pulled.finish);
  const catalog = getCatalogCard(pulled.card_id);
  if (catalog) {
    return {
      ...toCardViewData(catalog, finish),
      cardId: `${catalog.cardId}_slot_${slotIndex}`,
    };
  }
  return {
    cardId: `${pulled.card_id}_slot_${slotIndex}`,
    name: pulled.name,
    dexId: 25,
    heroClass: pulled.class ?? 'Neutral',
    pokemonType: 'Normal',
    kind: 'Minion',
    rarity: pulled.rarity,
    finish,
    cost: 2,
    attack: 2,
    health: 2,
    keywords: [],
    text: 'Collectible Pokestone card.',
  };
}

export function buildOwnedMap(items: readonly CollectionCardItem[]): Map<string, OwnedCounts> {
  const map = new Map<string, OwnedCounts>();
  for (const item of items) {
    map.set(item.card_id, {
      normal: Math.max(0, item.normal_count),
      golden: Math.max(0, item.golden_count),
    });
  }
  return map;
}

export function heroClassToSlug(heroClass: HeroClass): StarterClassSlug {
  switch (heroClass) {
    case 'Esper':
      return 'esper';
    case 'SteelRock':
      return 'steel_rock';
    case 'Fire':
      return 'fire';
    case 'Electric':
      return 'electric';
    case 'Fairy':
      return 'fairy';
    case 'DarkPoison':
      return 'dark_poison';
    case 'Water':
      return 'water';
    case 'Ghost':
      return 'ghost';
    case 'Grass':
      return 'grass';
  }
}

export function slugToHeroClass(slug: string): HeroClass {
  const normalized = slug.trim().toLowerCase().replace('-', '_');
  switch (normalized) {
    case 'esper':
      return 'Esper';
    case 'steel_rock':
    case 'steelrock':
      return 'SteelRock';
    case 'fire':
      return 'Fire';
    case 'electric':
      return 'Electric';
    case 'fairy':
      return 'Fairy';
    case 'dark_poison':
    case 'darkpoison':
      return 'DarkPoison';
    case 'water':
      return 'Water';
    case 'ghost':
      return 'Ghost';
    case 'grass':
      return 'Grass';
    default:
      return 'Esper';
  }
}

export function canAddCardToDeck(
  cardId: string,
  finish: ApiCardFinish,
  currentCards: readonly DeckCardDto[],
  ownedMap: ReadonlyMap<string, OwnedCounts>,
  heroClass: HeroClass,
): { allowed: boolean; reason?: string } {
  const card = getCatalogCard(cardId);
  if (!card) {
    return { allowed: false, reason: t('Unknown card.') };
  }
  if (card.heroClass !== 'Neutral' && card.heroClass !== heroClass) {
    return { allowed: false, reason: t('{0} belongs to {1}.', card.name, t(card.heroClass)) };
  }
  if (currentCards.length >= DECK_SIZE) {
    return { allowed: false, reason: t('Deck already has {0} cards.', DECK_SIZE) };
  }

  const owned = ownedMap.get(cardId) ?? { normal: 0, golden: 0 };
  const ownedForFinish = finish === 'golden' ? owned.golden : owned.normal;
  if (ownedForFinish <= 0) {
    return {
      allowed: false,
      reason:
        finish === 'golden'
          ? t('You do not own any Golden copies of {0}.', card.name)
          : t('You do not own any Normal copies of {0}.', card.name),
    };
  }

  let inDeckNormal = 0;
  let inDeckGolden = 0;
  for (const entry of currentCards) {
    if (entry.card_id !== cardId) continue;
    if (normalizeFinish(entry.finish) === 'golden') {
      inDeckGolden += 1;
    } else {
      inDeckNormal += 1;
    }
  }

  const maxCopies = maxCopiesForRarity(card.rarity);
  if (inDeckNormal + inDeckGolden >= maxCopies) {
    return {
      allowed: false,
      reason: t(maxCopies === 1 ? 'Maximum 1 copy of {0} allowed per deck.' : 'Maximum 2 copies of {0} allowed per deck.', card.name),
    };
  }

  const inDeckForFinish = finish === 'golden' ? inDeckGolden : inDeckNormal;
  if (inDeckForFinish >= ownedForFinish) {
    return {
      allowed: false,
      reason: t(finish === 'golden' ? 'All owned Golden copies of {0} are already in this deck.' : 'All owned Normal copies of {0} are already in this deck.', card.name),
    };
  }

  return { allowed: true };
}

export function computeManaCurve(cards: readonly DeckCardDto[]): number[] {
  const buckets = [0, 0, 0, 0, 0, 0, 0, 0];
  for (const entry of cards) {
    const card = getCatalogCard(entry.card_id);
    if (!card) continue;
    const idx = Math.min(7, Math.max(0, card.cost));
    buckets[idx] += 1;
  }
  return buckets;
}

export function generateIdempotencyKey(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID();
  }
  const randomPart = Math.random().toString(16).slice(2, 14);
  return `pkst-pack-${Date.now()}-${randomPart}`;
}

function buildUrl(path: string): string {
  const base = getApiBase();
  return base ? `${base}${path}` : path;
}

async function requestJson<T>(
  path: string,
  sessionToken: string,
  init: RequestInit = {},
  fetchImpl: typeof fetch = fetch,
): Promise<T> {
  const response = await fetchImpl(buildUrl(path), {
    ...init,
    headers: {
      Accept: 'application/json',
      ...(init.body ? { 'Content-Type': 'application/json' } : {}),
      Authorization: `Bearer ${sessionToken}`,
      ...(init.headers ?? {}),
    },
  });

  if (!response.ok) {
    let code = 'request_failed';
    let message = `Request failed (${response.status}).`;
    try {
      const body = (await response.json()) as { error?: string; message?: string };
      if (typeof body.error === 'string' && body.error.trim()) {
        code = body.error.trim();
      }
      if (typeof body.message === 'string' && body.message.trim()) {
        message = body.message.trim();
      }
    } catch {
      // Fall back to default message.
    }
    if (response.status === 401 && getAuthState().sessionToken === sessionToken) {
      handleSessionExpired(serverText(message));
    } else if (
      response.status === 403 &&
      code === 'account_suspended' &&
      getAuthState().sessionToken === sessionToken
    ) {
      handleAccountSuspended(serverText(message));
    }
    throw new CollectionApiError(response.status, code, message);
  }

  return (await response.json()) as T;
}

export async function fetchCollection(
  sessionToken: string,
  fetchImpl: typeof fetch = fetch,
): Promise<CollectionResponse> {
  return requestJson<CollectionResponse>('/api/collection', sessionToken, { method: 'GET' }, fetchImpl);
}

export async function fetchEconomyStatus(
  sessionToken: string,
  fetchImpl: typeof fetch = fetch,
): Promise<EconomyStatusResponse> {
  return requestJson<EconomyStatusResponse>(
    '/api/economy/status',
    sessionToken,
    { method: 'GET' },
    fetchImpl,
  );
}

export async function openGachaPack(
  sessionToken: string,
  packType: PackType,
  idempotencyKey: string,
  fetchImpl: typeof fetch = fetch,
  heroClass?: string,
): Promise<OpenPackResponse> {
  return requestJson<OpenPackResponse>(
    '/api/gacha/open',
    sessionToken,
    {
      method: 'POST',
      body: JSON.stringify({
        pack_type: packType,
        idempotency_key: idempotencyKey,
        ...(heroClass ? { hero_class: heroClass } : {}),
      }),
    },
    fetchImpl,
  );
}

export async function openBulkGachaPacks(
  sessionToken: string,
  packType: PackType,
  count: number,
  idempotencyKey: string,
  fetchImpl: typeof fetch = fetch,
  heroClass?: string,
): Promise<OpenBulkPacksResponse> {
  return requestJson<OpenBulkPacksResponse>(
    '/api/gacha/open-bulk',
    sessionToken,
    {
      method: 'POST',
      body: JSON.stringify({
        pack_type: packType,
        count,
        idempotency_key: idempotencyKey,
        ...(heroClass ? { hero_class: heroClass } : {}),
      }),
    },
    fetchImpl,
  );
}

export async function craftCard(
  sessionToken: string,
  cardId: string,
  finish: ApiCardFinish = 'normal',
  fetchImpl: typeof fetch = fetch,
): Promise<CraftCardResponse> {
  return requestJson<CraftCardResponse>(
    '/api/collection/craft',
    sessionToken,
    {
      method: 'POST',
      body: JSON.stringify({ card_id: cardId, finish }),
    },
    fetchImpl,
  );
}

export async function claimPokedexMilestone(
  sessionToken: string,
  milestoneId: string,
  fetchImpl: typeof fetch = fetch,
): Promise<ClaimPokedexMilestoneResponse> {
  return requestJson<ClaimPokedexMilestoneResponse>(
    '/api/pokedex/claim',
    sessionToken,
    {
      method: 'POST',
      body: JSON.stringify({ milestone_id: milestoneId }),
    },
    fetchImpl,
  );
}

export async function rerollChallengeQuest(
  sessionToken: string,
  questId: number,
  fetchImpl: typeof fetch = fetch,
): Promise<RerollQuestResponse> {
  return requestJson<RerollQuestResponse>(
    '/api/economy/quests/reroll',
    sessionToken,
    {
      method: 'POST',
      body: JSON.stringify({ quest_id: questId }),
    },
    fetchImpl,
  );
}

export async function fetchDecks(
  sessionToken: string,
  fetchImpl: typeof fetch = fetch,
): Promise<DeckResponse[]> {
  const res = await requestJson<ListDecksResponse>(
    '/api/decks',
    sessionToken,
    { method: 'GET' },
    fetchImpl,
  );
  return res.decks;
}

export async function createDeck(
  sessionToken: string,
  payload: SaveDeckRequest,
  fetchImpl: typeof fetch = fetch,
): Promise<DeckResponse> {
  return requestJson<DeckResponse>(
    '/api/decks',
    sessionToken,
    {
      method: 'POST',
      body: JSON.stringify(payload),
    },
    fetchImpl,
  );
}

export async function updateDeck(
  sessionToken: string,
  deckId: number,
  payload: SaveDeckRequest,
  fetchImpl: typeof fetch = fetch,
): Promise<DeckResponse> {
  return requestJson<DeckResponse>(
    `/api/decks/${deckId}`,
    sessionToken,
    {
      method: 'PUT',
      body: JSON.stringify(payload),
    },
    fetchImpl,
  );
}

export async function deleteDeck(
  sessionToken: string,
  deckId: number,
  fetchImpl: typeof fetch = fetch,
): Promise<DeleteDeckResponse> {
  return requestJson<DeleteDeckResponse>(
    `/api/decks/${deckId}`,
    sessionToken,
    { method: 'DELETE' },
    fetchImpl,
  );
}

export async function autoBuildDeck(
  sessionToken: string,
  payload: AutoBuildDeckRequest = {},
  fetchImpl: typeof fetch = fetch,
): Promise<AutoBuildDeckResponse> {
  return requestJson<AutoBuildDeckResponse>(
    '/api/decks/auto-build',
    sessionToken,
    {
      method: 'POST',
      body: JSON.stringify(payload),
    },
    fetchImpl,
  );
}

export async function autoBuildStarterDeck(
  sessionToken: string,
  payload: AutoStarterDeckRequest = {},
  fetchImpl: typeof fetch = fetch,
): Promise<DeckResponse> {
  return requestJson<DeckResponse>(
    '/api/decks/auto-starter',
    sessionToken,
    {
      method: 'POST',
      body: JSON.stringify(payload),
    },
    fetchImpl,
  );
}
