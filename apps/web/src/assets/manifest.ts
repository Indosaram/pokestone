import { moveName, pokemonName, t } from '../i18n';
import rawManifest from './manifest.json';

export type PokemonType =
  | 'Normal'
  | 'Fire'
  | 'Water'
  | 'Electric'
  | 'Grass'
  | 'Ice'
  | 'Fighting'
  | 'Poison'
  | 'Ground'
  | 'Flying'
  | 'Psychic'
  | 'Bug'
  | 'Rock'
  | 'Ghost'
  | 'Dragon'
  | 'Dark'
  | 'Steel'
  | 'Fairy';

export type HeroClass =
  | 'Esper'
  | 'SteelRock'
  | 'Fire'
  | 'Electric'
  | 'Fairy'
  | 'DarkPoison'
  | 'Water'
  | 'Ghost'
  | 'Grass';

export type CardClass = HeroClass | 'Neutral';
export type Rarity = 'Common' | 'Rare' | 'Epic' | 'Legendary';
export type CardFinish = 'normal' | 'golden';

export interface PokemonAssetUrls {
  localGlbRegular: string;
  localGlbShiny: string;
  remoteGlbRegular: string;
  remoteGlbShiny: string;
  officialArtworkRegular: string;
  officialArtworkShiny: string;
  showdownGifRegular: string;
  showdownGifShiny: string;
}

export interface HeroManifestEntry {
  heroId: string;
  heroClass: HeroClass;
  hsArchetype: string;
  trainerName: string;
  /** Painted bust of the trainer, the hero shown everywhere. */
  trainerPortrait: string;
  pokemonName: string;
  dexId: number;
  primaryType: PokemonType;
  heroPowerName: string;
  boardThemeId: string;
  assets: PokemonAssetUrls;
}

export interface CardManifestEntry {
  cardId: string;
  dexId: number;
  name: string;
  primaryType: PokemonType;
  heroClass: CardClass;
  rarity: Rarity;
  assets: PokemonAssetUrls;
}

export interface TokenManifestEntry {
  tokenId: string;
  dexId: number;
  name: string;
  primaryType: PokemonType;
  heroClass: CardClass;
  role: string;
  assets: PokemonAssetUrls;
}

export interface AssetManifest {
  version: string;
  generatedBy: string;
  attribution: {
    models3d: string;
    sprites2d: string;
  };
  dracoDecoderPath: string;
  heroes: HeroManifestEntry[];
  cards: CardManifestEntry[];
  tokens: TokenManifestEntry[];
  types: Record<PokemonType, { typeId: number; iconUrl: string; localIconUrl: string }>;
  badges: Record<string, { badgeId: number; name: string; iconUrl: string; localIconUrl: string }>;
  items: Record<string, { slug: string; name: string; iconUrl: string; localIconUrl: string }>;
}

const englishManifest = rawManifest as unknown as AssetManifest;

/** Bump when replacing files under `/ui/trainers/*.webp` to bust browser/proxy caches. */
export const TRAINER_PORTRAIT_VERSION = '2';

function trainerPortraitUrl(fileName: string): string {
  return `/ui/trainers/${fileName}.webp?v=${TRAINER_PORTRAIT_VERSION}`;
}

export const assetManifest: AssetManifest = {
  ...englishManifest,
  heroes: englishManifest.heroes.map((hero) => ({
    ...hero,
    trainerName: t(hero.trainerName),
    trainerPortrait: trainerPortraitUrl(hero.heroClass),
    pokemonName: pokemonName(hero.pokemonName, hero.dexId),
    heroPowerName: t(hero.heroPowerName),
  })),
  cards: englishManifest.cards.map((card) => ({
    ...card,
    name: card.dexId > 0 ? pokemonName(card.name, card.dexId) : moveName(card.name),
  })),
  tokens: englishManifest.tokens.map((token) => ({
    ...token,
    name: token.name.endsWith('Totem') ? t(token.name) : pokemonName(token.name, token.dexId),
  })),
};

const heroByClassMap = new Map<HeroClass, HeroManifestEntry>(
  assetManifest.heroes.map((hero) => [hero.heroClass, hero]),
);
const heroByIdMap = new Map<string, HeroManifestEntry>(
  assetManifest.heroes.map((hero) => [hero.heroId, hero]),
);
const cardByIdMap = new Map<string, CardManifestEntry>(
  assetManifest.cards.map((card) => [card.cardId, card]),
);
const cardByDexIdMap = new Map<number, CardManifestEntry>(
  assetManifest.cards
    .filter((card) => card.dexId > 0)
    .map((card) => [card.dexId, card]),
);
const tokenByIdMap = new Map<string, TokenManifestEntry>(
  assetManifest.tokens.map((token) => [token.tokenId, token]),
);
const assetsByDexIdMap = new Map<number, PokemonAssetUrls>();

for (const hero of assetManifest.heroes) {
  if (hero.dexId > 0) assetsByDexIdMap.set(hero.dexId, hero.assets);
}
for (const card of assetManifest.cards) {
  if (card.dexId > 0) assetsByDexIdMap.set(card.dexId, card.assets);
}
for (const token of assetManifest.tokens) {
  if (token.dexId > 0) assetsByDexIdMap.set(token.dexId, token.assets);
}

const GLB_BASE = 'https://raw.githubusercontent.com/Pokemon-3D-api/assets/refs/heads/main/models/opt';
const SPRITE_BASE = 'https://raw.githubusercontent.com/PokeAPI/sprites/master/sprites';

export function getHeroByClass(heroClass: HeroClass): HeroManifestEntry | undefined {
  return heroByClassMap.get(heroClass);
}

export function getHeroById(heroId: string): HeroManifestEntry | undefined {
  return heroByIdMap.get(heroId);
}

export function getCardById(cardId: string): CardManifestEntry | undefined {
  return cardByIdMap.get(cardId);
}

export function getCardByDexId(dexId: number): CardManifestEntry | undefined {
  if (dexId <= 0) return undefined;
  return cardByDexIdMap.get(dexId);
}

export function getTokenById(tokenId: string): TokenManifestEntry | undefined {
  return tokenByIdMap.get(tokenId);
}

export function getCardsByClass(heroClass: CardClass): CardManifestEntry[] {
  return assetManifest.cards.filter((card) => card.heroClass === heroClass);
}

export function getAssetsByDexId(dexId: number): PokemonAssetUrls {
  if (dexId <= 0) {
    return {
      localGlbRegular: '',
      localGlbShiny: '',
      remoteGlbRegular: '',
      remoteGlbShiny: '',
      officialArtworkRegular: '',
      officialArtworkShiny: '',
      showdownGifRegular: '',
      showdownGifShiny: '',
    };
  }
  const existing = assetsByDexIdMap.get(dexId);
  if (existing) {
    return existing;
  }
  return {
    localGlbRegular: `/assets/models/regular/${dexId}.glb`,
    localGlbShiny: `/assets/models/shiny/${dexId}.glb`,
    remoteGlbRegular: `${GLB_BASE}/regular/${dexId}.glb`,
    remoteGlbShiny: `${GLB_BASE}/shiny/${dexId}.glb`,
    officialArtworkRegular: `${SPRITE_BASE}/pokemon/other/official-artwork/${dexId}.png`,
    officialArtworkShiny: `${SPRITE_BASE}/pokemon/other/official-artwork/shiny/${dexId}.png`,
    showdownGifRegular: `${SPRITE_BASE}/pokemon/other/showdown/${dexId}.gif`,
    showdownGifShiny: `${SPRITE_BASE}/pokemon/other/showdown/shiny/${dexId}.gif`,
  };
}

export function getTypeIcon(type: PokemonType): { typeId: number; iconUrl: string; localIconUrl: string } {
  return assetManifest.types[type];
}

export function getBadgeIcon(key: string): { badgeId: number; name: string; iconUrl: string; localIconUrl: string } | undefined {
  return assetManifest.badges[key];
}

export function getItemIcon(key: string): { slug: string; name: string; iconUrl: string; localIconUrl: string } | undefined {
  return assetManifest.items[key];
}

/** Painted art of a spell, secret, or weapon card. Minions use their species art instead. */
export function moveArtwork(cardId: string): string {
  const canonicalId = cardId.replace(/_slot_\d+$/, '');
  return `/ui/moves/${canonicalId}.webp`;
}

const LEAGUE_BOSS_PORTRAITS: Record<string, string> = {
  e4_1_lorelei: trainerPortraitUrl('Lorelei'),
  lorelei: trainerPortraitUrl('Lorelei'),
  칸나: trainerPortraitUrl('Lorelei'),
  e4_2_bruno: trainerPortraitUrl('Bruno'),
  bruno: trainerPortraitUrl('Bruno'),
  시바: trainerPortraitUrl('Bruno'),
  e4_3_lance: trainerPortraitUrl('Lance'),
  lance: trainerPortraitUrl('Lance'),
  목호: trainerPortraitUrl('Lance'),
  e4_4_blue: trainerPortraitUrl('Blue'),
  'master blue': trainerPortraitUrl('Blue'),
  '그랜드마스터 그린': trainerPortraitUrl('Blue'),
};

/** Dedicated trainer portrait for Indigo Elite Four bosses, if distinct from the 9 class heroes. */
export function getLeagueBossPortrait(bossIdOrName: string): string | undefined {
  const key = bossIdOrName
    .trim()
    .replace(/^Elite\s+/i, '')
    .replace(/^엘리트\s+/, '')
    .toLowerCase();
  return LEAGUE_BOSS_PORTRAITS[key];
}
