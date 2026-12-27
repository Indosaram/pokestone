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
import { getApiBase, type StarterClassSlug } from './authStore';

export type ApiCardFinish = 'normal' | 'golden';
export type PackType = 'welcome' | 'standard';

export const PACK_COST_GOLD = 100;
export const LEGENDARY_PITY_THRESHOLD = 40;
export const DECK_SIZE = 30;

export interface QuestSummary {
  id: number;
  quest_type: string;
  description: string;
  target_count: number;
  progress: number;
  reward_gold: number;
  completed: boolean;
  claimed: boolean;
}

export interface CollectionCardItem {
  card_id: string;
  normal_count: number;
  golden_count: number;
}

export interface CollectionResponse {
  cards: CollectionCardItem[];
  gold: number;
  welcome_packs_remaining: number;
  pity_counter: number;
  starter_class: string;
  quests: QuestSummary[];
}

export interface EconomyStatusResponse {
  gold: number;
  welcome_packs_remaining: number;
  pity_counter: number;
  pity_threshold: number;
  pack_cost_gold: number;
  quests: QuestSummary[];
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

export interface OpenPackResponse {
  pack_type: PackType;
  idempotency_key: string;
  idempotent_replay: boolean;
  cards: PulledCard[];
  gold_spent: number;
  gold_refunded: number;
  gold_balance: number;
  welcome_packs_remaining: number;
  pity_counter: number;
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

export interface AutoStarterDeckRequest {
  hero_class?: string;
  name?: string;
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
}

export interface OwnedCounts {
  normal: number;
  golden: number;
}

export class CollectionApiError extends Error {
  readonly status: number;
  readonly code: string;

  constructor(status: number, code: string, message: string) {
    super(message);
    this.name = 'CollectionApiError';
    this.status = status;
    this.code = code;
  }
}

export const CARD_CATALOG: readonly CatalogCard[] = rawCardCatalog as unknown as CatalogCard[];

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

export function toCardViewData(card: CatalogCard, finish: CardFinish = 'normal'): CardViewData {
  return {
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
    text: card.text,
  };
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
    return { allowed: false, reason: 'Unknown card.' };
  }
  if (card.heroClass !== 'Neutral' && card.heroClass !== heroClass) {
    return { allowed: false, reason: `${card.name} belongs to ${card.heroClass}.` };
  }
  if (currentCards.length >= DECK_SIZE) {
    return { allowed: false, reason: `Deck already has ${DECK_SIZE} cards.` };
  }

  const owned = ownedMap.get(cardId) ?? { normal: 0, golden: 0 };
  const ownedForFinish = finish === 'golden' ? owned.golden : owned.normal;
  if (ownedForFinish <= 0) {
    return {
      allowed: false,
      reason:
        finish === 'golden'
          ? `You do not own any Golden copies of ${card.name}.`
          : `You do not own any Normal copies of ${card.name}.`,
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
      reason: `Maximum ${maxCopies} ${maxCopies === 1 ? 'copy' : 'copies'} of ${card.name} allowed per deck.`,
    };
  }

  const inDeckForFinish = finish === 'golden' ? inDeckGolden : inDeckNormal;
  if (inDeckForFinish >= ownedForFinish) {
    return {
      allowed: false,
      reason: `All owned ${finish === 'golden' ? 'Golden' : 'Normal'} copies of ${card.name} are already in this deck.`,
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
): Promise<OpenPackResponse> {
  return requestJson<OpenPackResponse>(
    '/api/gacha/open',
    sessionToken,
    {
      method: 'POST',
      body: JSON.stringify({
        pack_type: packType,
        idempotency_key: idempotencyKey,
      }),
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
