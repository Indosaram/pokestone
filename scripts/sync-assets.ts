#!/usr/bin/env bun
/**
 * Pokestone Asset Manifest Generator & Local Self-Host Sync Script.
 *
 * Downloads all runtime Pokemon 3D models (.glb), 2D official artworks (.png),
 * Showdown sprites (.gif), type icons, badges, and item icons into
 * `apps/web/public/assets/` so the web client serves them from `/assets/...`
 * with zero runtime dependency on external GitHub raw URLs.
 *
 * Usage:
 *   bun scripts/sync-assets.ts --generate-manifest
 *   bun scripts/sync-assets.ts --sync-core          # Heroes + types/badges/items
 *   bun scripts/sync-assets.ts --sync-all           # All 183 species (3D + 2D) + UI icons
 *   bun scripts/sync-assets.ts --sync-all --force   # Re-download even if files already exist
 *
 * Open asset attribution:
 *   - 3D Models (Draco + WebP GLB): https://github.com/Pokemon-3D-api/assets
 *   - 2D Artwork, Showdown GIFs, Items, Types, Badges: https://github.com/PokeAPI/sprites
 */

import { mkdir, writeFile, readFile, stat } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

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

const REMOTE_GLB_BASE = 'https://raw.githubusercontent.com/Pokemon-3D-api/assets/refs/heads/main/models/opt';
const REMOTE_SPRITE_BASE = 'https://raw.githubusercontent.com/PokeAPI/sprites/master/sprites';
const LOCAL_GLB_BASE = '/assets/models';
const LOCAL_SPRITE_BASE = '/assets/sprites';

function buildPokemonAssets(dexId: number): PokemonAssetUrls {
  return {
    localGlbRegular: `${LOCAL_GLB_BASE}/regular/${dexId}.glb`,
    localGlbShiny: `${LOCAL_GLB_BASE}/shiny/${dexId}.glb`,
    remoteGlbRegular: `${LOCAL_GLB_BASE}/regular/${dexId}.glb`,
    remoteGlbShiny: `${LOCAL_GLB_BASE}/shiny/${dexId}.glb`,
    officialArtworkRegular: `${LOCAL_SPRITE_BASE}/pokemon/other/official-artwork/${dexId}.png`,
    officialArtworkShiny: `${LOCAL_SPRITE_BASE}/pokemon/other/official-artwork/shiny/${dexId}.png`,
    showdownGifRegular: `${LOCAL_SPRITE_BASE}/pokemon/other/showdown/${dexId}.gif`,
    showdownGifShiny: `${LOCAL_SPRITE_BASE}/pokemon/other/showdown/shiny/${dexId}.gif`,
  };
}

function buildMoveAssets(cardId: string): PokemonAssetUrls {
  const artwork = `/ui/moves/${cardId}.webp`;
  return {
    localGlbRegular: '',
    localGlbShiny: '',
    remoteGlbRegular: '',
    remoteGlbShiny: '',
    officialArtworkRegular: artwork,
    officialArtworkShiny: artwork,
    showdownGifRegular: artwork,
    showdownGifShiny: artwork,
  };
}

interface RawHero {
  heroId: string;
  heroClass: HeroClass;
  hsArchetype: string;
  trainerName: string;
  pokemonName: string;
  dexId: number;
  primaryType: PokemonType;
  heroPowerName: string;
  boardThemeId: string;
}

const HEROES: RawHero[] = [
  {
    heroId: 'hero_esper',
    heroClass: 'Esper',
    hsArchetype: 'Mage',
    trainerName: 'Sabrina',
    pokemonName: 'Mewtwo',
    dexId: 150,
    primaryType: 'Psychic',
    heroPowerName: 'Psybeam',
    boardThemeId: 'saffron-psychic-gym',
  },
  {
    heroId: 'hero_steel_rock',
    heroClass: 'SteelRock',
    hsArchetype: 'Warrior',
    trainerName: 'Steven',
    pokemonName: 'Metagross',
    dexId: 376,
    primaryType: 'Steel',
    heroPowerName: 'Iron Defense',
    boardThemeId: 'pewter-rock-arena',
  },
  {
    heroId: 'hero_fire',
    heroClass: 'Fire',
    hsArchetype: 'Hunter',
    trainerName: 'Red',
    pokemonName: 'Charizard',
    dexId: 6,
    primaryType: 'Fire',
    heroPowerName: 'Ember Shot',
    boardThemeId: 'cinnabar-volcano-caldera',
  },
  {
    heroId: 'hero_electric',
    heroClass: 'Electric',
    hsArchetype: 'Paladin',
    trainerName: 'Surge',
    pokemonName: 'Pikachu',
    dexId: 25,
    primaryType: 'Electric',
    heroPowerName: 'Call Pichu',
    boardThemeId: 'vermilion-power-plant',
  },
  {
    heroId: 'hero_fairy',
    heroClass: 'Fairy',
    hsArchetype: 'Priest',
    trainerName: 'Valerie',
    pokemonName: 'Sylveon',
    dexId: 700,
    primaryType: 'Fairy',
    heroPowerName: 'Wish Heal',
    boardThemeId: 'laverre-fairy-garden',
  },
  {
    heroId: 'hero_dark_poison',
    heroClass: 'DarkPoison',
    hsArchetype: 'Rogue',
    trainerName: 'Giovanni',
    pokemonName: 'Greninja',
    dexId: 658,
    primaryType: 'Dark',
    heroPowerName: 'Shadow Kunai',
    boardThemeId: 'celadon-rocket-hideout',
  },
  {
    heroId: 'hero_water',
    heroClass: 'Water',
    hsArchetype: 'Shaman',
    trainerName: 'Misty',
    pokemonName: 'Gyarados',
    dexId: 130,
    primaryType: 'Water',
    heroPowerName: 'Water Totem',
    boardThemeId: 'cerulean-water-stadium',
  },
  {
    heroId: 'hero_ghost',
    heroClass: 'Ghost',
    hsArchetype: 'Warlock',
    trainerName: 'Agatha',
    pokemonName: 'Gengar',
    dexId: 94,
    primaryType: 'Ghost',
    heroPowerName: 'Life Drain',
    boardThemeId: 'lavender-pokemon-tower',
  },
  {
    heroId: 'hero_grass',
    heroClass: 'Grass',
    hsArchetype: 'Druid',
    trainerName: 'Erika',
    pokemonName: 'Venusaur',
    dexId: 3,
    primaryType: 'Grass',
    heroPowerName: 'Vine Shift',
    boardThemeId: 'viridian-ancient-forest',
  },
];

// [dexId (0 for non-minion Spells/Secrets/Weapons), name, primaryType, rarity]
type RawCardTuple = [number, string, PokemonType, Rarity];

const CLASS_CARDS: Record<HeroClass, RawCardTuple[]> = {
  // 1. Esper (Psychic / Mage) — 18 cards
  Esper: [
    [63, 'Abra', 'Psychic', 'Common'],
    [64, 'Kadabra', 'Psychic', 'Common'],
    [0, 'Ice Beam', 'Ice', 'Common'],
    [97, 'Hypno', 'Psychic', 'Common'],
    [0, 'Calm Mind', 'Psychic', 'Common'],
    [280, 'Ralts', 'Psychic', 'Common'],
    [0, 'Reflect', 'Psychic', 'Rare'],
    [0, 'Focus Blast', 'Fighting', 'Rare'],
    [196, 'Espeon', 'Psychic', 'Rare'],
    [0, 'Hypnosis', 'Psychic', 'Rare'],
    [65, 'Alakazam', 'Psychic', 'Epic'],
    [0, 'Psystrike', 'Psychic', 'Epic'],
    [579, 'Reuniclus', 'Psychic', 'Epic'],
    [151, 'Mew', 'Psychic', 'Legendary'],
    [386, 'Deoxys', 'Psychic', 'Legendary'],
    [0, 'Psyshock', 'Psychic', 'Common'],
    [0, 'Magic Coat', 'Psychic', 'Rare'],
    [0, 'Future Sight', 'Psychic', 'Epic'],
  ],

  // 2. SteelRock (Steel & Rock / Warrior) — 18 cards
  SteelRock: [
    [74, 'Geodude', 'Rock', 'Common'],
    [75, 'Graveler', 'Rock', 'Common'],
    [95, 'Onix', 'Rock', 'Common'],
    [0, 'Rock Throw', 'Rock', 'Common'],
    [0, 'Iron Blade', 'Steel', 'Common'],
    [0, 'Harden', 'Steel', 'Common'],
    [76, 'Golem', 'Ground', 'Rare'],
    [227, 'Skarmory', 'Steel', 'Rare'],
    [0, 'Meteor Hammer', 'Steel', 'Rare'],
    [526, 'Gigalith', 'Rock', 'Rare'],
    [208, 'Steelix', 'Steel', 'Epic'],
    [0, 'Heavy Slam', 'Steel', 'Epic'],
    [248, 'Tyranitar', 'Rock', 'Epic'],
    [379, 'Registeel', 'Steel', 'Legendary'],
    [385, 'Jirachi', 'Steel', 'Legendary'],
    [0, 'Stone Edge', 'Rock', 'Common'],
    [0, 'Iron Head', 'Steel', 'Rare'],
    [0, 'Rock Wrecker', 'Rock', 'Epic'],
  ],

  // 3. Fire (Fire / Hunter) — 18 cards
  Fire: [
    [4, 'Charmander', 'Fire', 'Common'],
    [5, 'Charmeleon', 'Fire', 'Common'],
    [0, 'Ember', 'Fire', 'Common'],
    [58, 'Growlithe', 'Fire', 'Common'],
    [77, 'Ponyta', 'Fire', 'Common'],
    [0, 'Flamethrower', 'Fire', 'Common'],
    [0, 'Fire Spin', 'Fire', 'Rare'],
    [78, 'Rapidash', 'Fire', 'Rare'],
    [126, 'Magmar', 'Fire', 'Rare'],
    [0, 'Flame Fang', 'Fire', 'Rare'],
    [59, 'Arcanine', 'Fire', 'Epic'],
    [0, 'Heat Wave', 'Fire', 'Epic'],
    [257, 'Blaziken', 'Fighting', 'Epic'],
    [146, 'Moltres', 'Fire', 'Legendary'],
    [244, 'Entei', 'Fire', 'Legendary'],
    [0, 'Flame Charge', 'Fire', 'Common'],
    [0, 'Mirror Move', 'Flying', 'Rare'],
    [0, 'Draco Meteor', 'Dragon', 'Epic'],
  ],

  // 4. Electric (Electric / Paladin) — 18 cards
  Electric: [
    [81, 'Magnemite', 'Electric', 'Common'],
    [0, 'Charge', 'Electric', 'Common'],
    [179, 'Mareep', 'Electric', 'Common'],
    [0, 'Helping Hand', 'Electric', 'Common'],
    [309, 'Electrike', 'Electric', 'Common'],
    [403, 'Shinx', 'Electric', 'Common'],
    [0, 'Volt Blade', 'Electric', 'Rare'],
    [0, 'Magnetic Flux', 'Electric', 'Rare'],
    [0, 'Volt Switch', 'Electric', 'Rare'],
    [125, 'Electabuzz', 'Electric', 'Rare'],
    [135, 'Jolteon', 'Electric', 'Epic'],
    [0, 'Electric Terrain', 'Electric', 'Epic'],
    [405, 'Luxray', 'Electric', 'Epic'],
    [145, 'Zapdos', 'Flying', 'Legendary'],
    [243, 'Raikou', 'Electric', 'Legendary'],
    [0, 'Thunderbolt', 'Electric', 'Common'],
    [0, 'Thunder Wave', 'Electric', 'Rare'],
    [0, 'Discharge', 'Electric', 'Epic'],
  ],

  // 5. Fairy (Fairy / Priest) — 18 cards
  Fairy: [
    [35, 'Clefairy', 'Fairy', 'Common'],
    [0, 'Baby-Doll Eyes', 'Fairy', 'Common'],
    [173, 'Cleffa', 'Fairy', 'Common'],
    [0, 'Sweet Kiss', 'Fairy', 'Common'],
    [175, 'Togepi', 'Fairy', 'Common'],
    [209, 'Snubbull', 'Fairy', 'Common'],
    [0, 'Moonblast', 'Fairy', 'Rare'],
    [40, 'Wigglytuff', 'Fairy', 'Rare'],
    [176, 'Togetic', 'Fairy', 'Rare'],
    [0, 'Dazzling Gleam', 'Fairy', 'Rare'],
    [468, 'Togekiss', 'Fairy', 'Epic'],
    [0, 'Floral Healing', 'Fairy', 'Epic'],
    [778, 'Mimikyu', 'Ghost', 'Epic'],
    [716, 'Xerneas', 'Fairy', 'Legendary'],
    [719, 'Diancie', 'Fairy', 'Legendary'],
    [0, 'Charm', 'Fairy', 'Common'],
    [0, 'Draining Kiss', 'Fairy', 'Rare'],
    [0, 'Moonlight', 'Fairy', 'Epic'],
  ],

  // 6. DarkPoison (Dark & Poison / Rogue) — 18 cards
  DarkPoison: [
    [0, 'Poison Sting', 'Poison', 'Common'],
    [41, 'Zubat', 'Poison', 'Common'],
    [88, 'Grimer', 'Poison', 'Common'],
    [0, 'Smog', 'Poison', 'Common'],
    [198, 'Murkrow', 'Dark', 'Common'],
    [215, 'Sneasel', 'Dark', 'Common'],
    [24, 'Arbok', 'Poison', 'Rare'],
    [89, 'Muk', 'Poison', 'Rare'],
    [0, 'Sludge Bomb', 'Poison', 'Rare'],
    [0, 'Night Blade', 'Dark', 'Rare'],
    [169, 'Crobat', 'Poison', 'Epic'],
    [359, 'Absol', 'Dark', 'Epic'],
    [461, 'Weavile', 'Dark', 'Epic'],
    [491, 'Darkrai', 'Dark', 'Legendary'],
    [717, 'Yveltal', 'Dark', 'Legendary'],
    [0, 'Sucker Punch', 'Dark', 'Common'],
    [0, 'U-turn', 'Bug', 'Rare'],
    [0, 'Dark Pulse', 'Dark', 'Epic'],
  ],

  // 7. Water (Water / Shaman) — 18 cards
  Water: [
    [7, 'Squirtle', 'Water', 'Common'],
    [8, 'Wartortle', 'Water', 'Common'],
    [54, 'Psyduck', 'Water', 'Common'],
    [120, 'Staryu', 'Water', 'Common'],
    [129, 'Magikarp', 'Water', 'Common'],
    [0, 'Water Gun', 'Water', 'Common'],
    [0, 'Surf', 'Water', 'Rare'],
    [121, 'Starmie', 'Water', 'Rare'],
    [131, 'Lapras', 'Ice', 'Rare'],
    [0, 'Life Dew', 'Water', 'Rare'],
    [9, 'Blastoise', 'Water', 'Epic'],
    [0, 'Hydro Hammer', 'Water', 'Epic'],
    [350, 'Milotic', 'Water', 'Epic'],
    [245, 'Suicune', 'Water', 'Legendary'],
    [382, 'Kyogre', 'Water', 'Legendary'],
    [0, 'Aqua Jet', 'Water', 'Common'],
    [0, 'Scald', 'Water', 'Rare'],
    [0, 'Hydro Pump', 'Water', 'Epic'],
  ],

  // 8. Ghost (Ghost / Warlock) — 18 cards
  Ghost: [
    [92, 'Gastly', 'Ghost', 'Common'],
    [93, 'Haunter', 'Ghost', 'Common'],
    [0, 'Astonish', 'Ghost', 'Common'],
    [353, 'Shuppet', 'Ghost', 'Common'],
    [355, 'Duskull', 'Ghost', 'Common'],
    [0, 'Will-O-Wisp', 'Fire', 'Common'],
    [354, 'Banette', 'Ghost', 'Rare'],
    [356, 'Dusclops', 'Ghost', 'Rare'],
    [426, 'Drifblim', 'Ghost', 'Rare'],
    [0, 'Curse', 'Ghost', 'Rare'],
    [0, 'Destiny Bond', 'Ghost', 'Epic'],
    [477, 'Dusknoir', 'Ghost', 'Epic'],
    [609, 'Chandelure', 'Ghost', 'Epic'],
    [487, 'Giratina', 'Ghost', 'Legendary'],
    [802, 'Marshadow', 'Ghost', 'Legendary'],
    [0, 'Shadow Sneak', 'Ghost', 'Common'],
    [0, 'Night Shade', 'Ghost', 'Rare'],
    [0, 'Perish Song', 'Ghost', 'Epic'],
  ],

  // 9. Grass (Grass / Druid) — 18 cards
  Grass: [
    [0, 'Growth', 'Grass', 'Common'],
    [0, 'Ingrain', 'Grass', 'Common'],
    [43, 'Oddish', 'Grass', 'Common'],
    [0, 'Razor Leaf', 'Grass', 'Common'],
    [69, 'Bellsprout', 'Grass', 'Common'],
    [152, 'Chikorita', 'Grass', 'Common'],
    [0, 'Earth Power', 'Ground', 'Rare'],
    [71, 'Victreebel', 'Grass', 'Rare'],
    [103, 'Exeggutor', 'Grass', 'Rare'],
    [114, 'Tangela', 'Grass', 'Rare'],
    [154, 'Meganium', 'Grass', 'Epic'],
    [254, 'Sceptile', 'Grass', 'Epic'],
    [0, 'Grassy Terrain', 'Grass', 'Epic'],
    [251, 'Celebi', 'Grass', 'Legendary'],
    [492, 'Shaymin', 'Grass', 'Legendary'],
    [0, 'Leech Seed', 'Grass', 'Common'],
    [0, 'Giga Drain', 'Grass', 'Rare'],
    [0, 'Solar Beam', 'Grass', 'Epic'],
  ],
};

// 75 Neutral Collectible Cards — diverse Normal, Fighting, Flying, Ground, Ice, Bug, Dragon, etc.
const NEUTRAL_CARDS: RawCardTuple[] = [
  // Common (32)
  [10, 'Caterpie', 'Bug', 'Common'],
  [11, 'Metapod', 'Bug', 'Common'],
  [13, 'Weedle', 'Bug', 'Common'],
  [16, 'Pidgey', 'Flying', 'Common'],
  [17, 'Pidgeotto', 'Flying', 'Common'],
  [19, 'Rattata', 'Normal', 'Common'],
  [20, 'Raticate', 'Normal', 'Common'],
  [21, 'Spearow', 'Flying', 'Common'],
  [27, 'Sandshrew', 'Ground', 'Common'],
  [29, 'Nidoran-F', 'Poison', 'Common'],
  [32, 'Nidoran-M', 'Poison', 'Common'],
  [46, 'Paras', 'Bug', 'Common'],
  [48, 'Venonat', 'Bug', 'Common'],
  [50, 'Diglett', 'Ground', 'Common'],
  [52, 'Meowth', 'Normal', 'Common'],
  [56, 'Mankey', 'Fighting', 'Common'],
  [66, 'Machop', 'Fighting', 'Common'],
  [67, 'Machoke', 'Fighting', 'Common'],
  [83, 'Farfetchd', 'Normal', 'Common'],
  [84, 'Doduo', 'Normal', 'Common'],
  [86, 'Seel', 'Water', 'Common'],
  [104, 'Cubone', 'Ground', 'Common'],
  [111, 'Rhyhorn', 'Ground', 'Common'],
  [118, 'Goldeen', 'Water', 'Common'],
  [133, 'Eevee', 'Normal', 'Common'],
  [147, 'Dratini', 'Dragon', 'Common'],
  [161, 'Sentret', 'Normal', 'Common'],
  [163, 'Hoothoot', 'Normal', 'Common'],
  [220, 'Swinub', 'Ice', 'Common'],
  [231, 'Phanpy', 'Ground', 'Common'],
  [371, 'Bagon', 'Dragon', 'Common'],
  [443, 'Gible', 'Dragon', 'Common'],

  // Rare (20)
  [12, 'Butterfree', 'Bug', 'Rare'],
  [15, 'Beedrill', 'Bug', 'Rare'],
  [18, 'Pidgeot', 'Flying', 'Rare'],
  [22, 'Fearow', 'Flying', 'Rare'],
  [28, 'Sandslash', 'Ground', 'Rare'],
  [51, 'Dugtrio', 'Ground', 'Rare'],
  [53, 'Persian', 'Normal', 'Rare'],
  [57, 'Primeape', 'Fighting', 'Rare'],
  [85, 'Dodrio', 'Normal', 'Rare'],
  [87, 'Dewgong', 'Ice', 'Rare'],
  [105, 'Marowak', 'Ground', 'Rare'],
  [106, 'Hitmonlee', 'Fighting', 'Rare'],
  [107, 'Hitmonchan', 'Fighting', 'Rare'],
  [113, 'Chansey', 'Normal', 'Rare'],
  [115, 'Kangaskhan', 'Normal', 'Rare'],
  [123, 'Scyther', 'Bug', 'Rare'],
  [127, 'Pinsir', 'Bug', 'Rare'],
  [128, 'Tauros', 'Normal', 'Rare'],
  [132, 'Ditto', 'Normal', 'Rare'],
  [148, 'Dragonair', 'Dragon', 'Rare'],

  // Epic (13)
  [31, 'Nidoqueen', 'Ground', 'Epic'],
  [34, 'Nidoking', 'Ground', 'Epic'],
  [68, 'Machamp', 'Fighting', 'Epic'],
  [112, 'Rhydon', 'Ground', 'Epic'],
  [137, 'Porygon', 'Normal', 'Epic'],
  [142, 'Aerodactyl', 'Rock', 'Epic'],
  [143, 'Snorlax', 'Normal', 'Epic'],
  [212, 'Scizor', 'Bug', 'Epic'],
  [214, 'Heracross', 'Bug', 'Epic'],
  [330, 'Flygon', 'Dragon', 'Epic'],
  [445, 'Garchomp', 'Dragon', 'Epic'],
  [448, 'Lucario', 'Fighting', 'Epic'],
  [473, 'Mamoswine', 'Ice', 'Epic'],

  // Legendary (10)
  [144, 'Articuno', 'Ice', 'Legendary'],
  [149, 'Dragonite', 'Dragon', 'Legendary'],
  [249, 'Lugia', 'Psychic', 'Legendary'],
  [250, 'Ho-Oh', 'Fire', 'Legendary'],
  [373, 'Salamence', 'Dragon', 'Legendary'],
  [380, 'Latias', 'Dragon', 'Legendary'],
  [381, 'Latios', 'Dragon', 'Legendary'],
  [383, 'Groudon', 'Ground', 'Legendary'],
  [384, 'Rayquaza', 'Dragon', 'Legendary'],
  [493, 'Arceus', 'Normal', 'Legendary'],

  // Type Counterplay, Manipulation & Universal Utility (10)
  [0, 'Resist Berry', 'Normal', 'Common'],
  [0, 'Weakness Policy', 'Psychic', 'Rare'],
  [0, 'Soak', 'Water', 'Common'],
  [0, 'Conversion', 'Normal', 'Rare'],
  [0, 'Wide Guard', 'Water', 'Common'],
  [0, 'Inverse Room', 'Psychic', 'Epic'],
  [464, 'Rhyperior', 'Ground', 'Epic'],
  [442, 'Spiritomb', 'Ghost', 'Rare'],
  [0, 'Evolution Stone', 'Normal', 'Rare'],
  [0, 'Tailwind', 'Flying', 'Common'],
];

const TOKENS: Array<{
  tokenId: string;
  dexId: number;
  name: string;
  primaryType: PokemonType;
  heroClass: CardClass;
  role: string;
}> = [
  {
    tokenId: 'token_pichu',
    dexId: 172,
    name: 'Pichu',
    primaryType: 'Electric',
    heroClass: 'Electric',
    role: 'Electric Hero Power 1/1 Silver Hand Token',
  },
  {
    tokenId: 'token_water_totem',
    dexId: 183,
    name: 'Marill Totem',
    primaryType: 'Water',
    heroClass: 'Water',
    role: 'Water Hero Power Totem (1/1)',
  },
  {
    tokenId: 'token_water_totem_healing',
    dexId: 60,
    name: 'Poliwag Totem',
    primaryType: 'Water',
    heroClass: 'Water',
    role: 'Water Hero Power Healing Totem (0/2)',
  },
  {
    tokenId: 'token_water_totem_taunt',
    dexId: 90,
    name: 'Shellder Totem',
    primaryType: 'Water',
    heroClass: 'Water',
    role: 'Water Hero Power Taunt Totem (0/2 Taunt)',
  },
  {
    tokenId: 'token_water_totem_spell',
    dexId: 116,
    name: 'Horsea Totem',
    primaryType: 'Water',
    heroClass: 'Water',
    role: 'Water Hero Power Spell Damage Totem (0/2 Spell Damage +1)',
  },
  {
    tokenId: 'token_water_totem_searing',
    dexId: 98,
    name: 'Krabby Totem',
    primaryType: 'Water',
    heroClass: 'Water',
    role: 'Water Hero Power Searing Totem (1/1)',
  },
];

const TYPE_IDS: Record<PokemonType, number> = {
  Normal: 1,
  Fighting: 2,
  Flying: 3,
  Poison: 4,
  Ground: 5,
  Rock: 6,
  Bug: 7,
  Ghost: 8,
  Steel: 9,
  Fire: 10,
  Water: 11,
  Grass: 12,
  Electric: 13,
  Psychic: 14,
  Ice: 15,
  Dragon: 16,
  Dark: 17,
  Fairy: 18,
};

const BADGES: Array<{ key: string; badgeId: number; name: string }> = [
  { key: 'boulder', badgeId: 1, name: 'Boulder Badge' },
  { key: 'cascade', badgeId: 2, name: 'Cascade Badge' },
  { key: 'thunder', badgeId: 3, name: 'Thunder Badge' },
  { key: 'rainbow', badgeId: 4, name: 'Rainbow Badge' },
  { key: 'soul', badgeId: 5, name: 'Soul Badge' },
  { key: 'marsh', badgeId: 6, name: 'Marsh Badge' },
  { key: 'volcano', badgeId: 7, name: 'Volcano Badge' },
  { key: 'earth', badgeId: 8, name: 'Earth Badge' },
];

const ITEMS: Array<{ key: string; slug: string; name: string }> = [
  { key: 'poke_ball', slug: 'poke-ball', name: 'Poke Ball' },
  { key: 'great_ball', slug: 'great-ball', name: 'Great Ball' },
  { key: 'ultra_ball', slug: 'ultra-ball', name: 'Ultra Ball' },
  { key: 'master_ball', slug: 'master-ball', name: 'Master Ball' },
  { key: 'premier_ball', slug: 'premier-ball', name: 'Premier Ball' },
  { key: 'rare_candy', slug: 'rare-candy', name: 'Rare Candy' },
  { key: 'potion', slug: 'potion', name: 'Potion' },
  { key: 'super_potion', slug: 'super-potion', name: 'Super Potion' },
  { key: 'max_revive', slug: 'max-revive', name: 'Max Revive' },
  { key: 'leftovers', slug: 'leftovers', name: 'Leftovers' },
  { key: 'focus_sash', slug: 'focus-sash', name: 'Focus Sash' },
  { key: 'choice_band', slug: 'choice-band', name: 'Choice Band' },
];

function classPrefix(heroClass: HeroClass): string {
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

export function buildManifest(): AssetManifest {
  const heroes: HeroManifestEntry[] = HEROES.map((hero) => ({
    ...hero,
    assets: buildPokemonAssets(hero.dexId),
  }));

  const cards: CardManifestEntry[] = [];
  const seenCardIds = new Set<string>();
  const seenDexIds = new Set<number>();

  for (const hero of HEROES) {
    const rawList = CLASS_CARDS[hero.heroClass];
    if (rawList.length !== 18) {
      throw new Error(`Expected 18 class cards for ${hero.heroClass}, got ${rawList.length}`);
    }
    const prefix = classPrefix(hero.heroClass);
    rawList.forEach(([dexId, name, primaryType, rarity], idx) => {
      const cardId = `${prefix}_${String(idx + 1).padStart(2, '0')}`;
      if (seenCardIds.has(cardId)) {
        throw new Error(`Duplicate cardId: ${cardId}`);
      }
      if (dexId > 0) {
        if (seenDexIds.has(dexId)) {
          throw new Error(`Duplicate dexId across minion card slots: ${dexId} (${name})`);
        }
        seenDexIds.add(dexId);
      }
      seenCardIds.add(cardId);
      cards.push({
        cardId,
        dexId,
        name,
        primaryType,
        heroClass: hero.heroClass,
        rarity,
        assets: dexId > 0 ? buildPokemonAssets(dexId) : buildMoveAssets(cardId),
      });
    });
  }

  if (NEUTRAL_CARDS.length !== 85) {
    throw new Error(`Expected 85 neutral cards, got ${NEUTRAL_CARDS.length}`);
  }
  NEUTRAL_CARDS.forEach(([dexId, name, primaryType, rarity], idx) => {
    const cardId = `neutral_${String(idx + 1).padStart(2, '0')}`;
    if (seenCardIds.has(cardId)) {
      throw new Error(`Duplicate cardId: ${cardId}`);
    }
    if (dexId > 0) {
      if (seenDexIds.has(dexId)) {
        throw new Error(`Duplicate dexId across minion card slots: ${dexId} (${name})`);
      }
      seenDexIds.add(dexId);
    }
    seenCardIds.add(cardId);
    cards.push({
      cardId,
      dexId,
      name,
      primaryType,
      heroClass: 'Neutral',
      rarity,
      assets: dexId > 0 ? buildPokemonAssets(dexId) : buildMoveAssets(cardId),
    });
  });

  if (heroes.length !== 9) {
    throw new Error(`Expected 9 heroes, got ${heroes.length}`);
  }
  if (cards.length !== 247) {
    throw new Error(`Expected 247 collectible cards, got ${cards.length}`);
  }

  const tokens: TokenManifestEntry[] = TOKENS.map((token) => ({
    ...token,
    assets: buildPokemonAssets(token.dexId),
  }));

  const types = {} as AssetManifest['types'];
  for (const [typeName, typeId] of Object.entries(TYPE_IDS) as [PokemonType, number][]) {
    const localPath = `/assets/types/${typeId}.png`;
    types[typeName] = {
      typeId,
      iconUrl: localPath,
      localIconUrl: localPath,
    };
  }

  const badges: AssetManifest['badges'] = {};
  for (const badge of BADGES) {
    const localPath = `/assets/badges/${badge.badgeId}.png`;
    badges[badge.key] = {
      badgeId: badge.badgeId,
      name: badge.name,
      iconUrl: localPath,
      localIconUrl: localPath,
    };
  }

  const items: AssetManifest['items'] = {};
  for (const item of ITEMS) {
    const localPath = `/assets/items/${item.slug}.png`;
    items[item.key] = {
      slug: item.slug,
      name: item.name,
      iconUrl: localPath,
      localIconUrl: localPath,
    };
  }

  return {
    version: '1.0.0',
    generatedBy: 'scripts/sync-assets.ts',
    attribution: {
      models3d: 'https://github.com/Pokemon-3D-api/assets',
      sprites2d: 'https://github.com/PokeAPI/sprites',
    },
    dracoDecoderPath: '/draco/',
    heroes,
    cards,
    tokens,
    types,
    badges,
    items,
  };
}

interface CacheIndexEntry {
  url: string;
  localPath: string;
  etag: string | null;
  sha256: string;
  bytes: number;
  syncedAt: string;
}

interface SyncTarget {
  remote: string;
  local: string;
  /** True for optional upstream assets (e.g. shiny GLBs that fall back to Tier 2 golden shader). */
  optional?: boolean;
}

type DownloadOutcome =
  | { kind: 'downloaded'; entry: CacheIndexEntry }
  | { kind: 'skipped'; bytes: number; entry?: CacheIndexEntry }
  | { kind: 'optional_missing'; url: string; status: number }
  | { kind: 'failed'; url: string; reason: string };

const DOWNLOAD_CONCURRENCY = 16;
const MAX_RETRIES = 3;

async function fileSizeIfExists(filePath: string): Promise<number | null> {
  try {
    const info = await stat(filePath);
    return info.isFile() && info.size > 0 ? info.size : null;
  } catch {
    return null;
  }
}

async function downloadToLocal(
  target: SyncTarget,
  prevIndex: Record<string, CacheIndexEntry>,
  force: boolean,
): Promise<DownloadOutcome> {
  const existing = prevIndex[target.local];
  if (!force) {
    const existingBytes = await fileSizeIfExists(target.local);
    if (existingBytes !== null) {
      return { kind: 'skipped', bytes: existingBytes, entry: existing };
    }
  }

  const headers: Record<string, string> = { 'User-Agent': 'pokestone-sync-assets' };
  if (existing?.etag && !force) {
    headers['If-None-Match'] = existing.etag;
  }

  let lastReason = 'unknown error';
  for (let attempt = 1; attempt <= MAX_RETRIES; attempt += 1) {
    try {
      const res = await fetch(target.remote, { headers });
      if (res.status === 304 && existing) {
        const size = (await fileSizeIfExists(target.local)) ?? existing.bytes;
        return { kind: 'skipped', bytes: size, entry: existing };
      }
      if (res.status === 404 && target.optional) {
        return { kind: 'optional_missing', url: target.remote, status: 404 };
      }
      if (!res.ok) {
        lastReason = `HTTP ${res.status}`;
        if ((res.status === 429 || res.status >= 500) && attempt < MAX_RETRIES) {
          await new Promise((r) => setTimeout(r, 400 * attempt));
          continue;
        }
        return { kind: 'failed', url: target.remote, reason: lastReason };
      }
      const buf = Buffer.from(await res.arrayBuffer());
      if (buf.byteLength === 0) {
        lastReason = 'empty response body';
        if (attempt < MAX_RETRIES) {
          await new Promise((r) => setTimeout(r, 300 * attempt));
          continue;
        }
        return { kind: 'failed', url: target.remote, reason: lastReason };
      }
      await mkdir(dirname(target.local), { recursive: true });
      await writeFile(target.local, buf);
      const sha256 = createHash('sha256').update(buf).digest('hex');
      return {
        kind: 'downloaded',
        entry: {
          url: target.remote,
          localPath: target.local,
          etag: res.headers.get('etag'),
          sha256,
          bytes: buf.byteLength,
          syncedAt: new Date().toISOString(),
        },
      };
    } catch (err) {
      lastReason = (err as Error).message;
      if (attempt < MAX_RETRIES) {
        await new Promise((r) => setTimeout(r, 400 * attempt));
        continue;
      }
    }
  }
  return { kind: 'failed', url: target.remote, reason: lastReason };
}

function buildSyncTargets(
  manifest: AssetManifest,
  publicDir: string,
  syncAll: boolean,
): SyncTarget[] {
  const targets: SyncTarget[] = [];
  const dexList = syncAll
    ? Array.from(
        new Set(
          [
            ...manifest.heroes.map((h) => h.dexId),
            ...manifest.cards.map((c) => c.dexId),
            ...manifest.tokens.map((t) => t.dexId),
          ].filter((dexId) => dexId > 0),
        ),
      )
    : manifest.heroes.map((h) => h.dexId);

  for (const dexId of dexList) {
    const a = buildPokemonAssets(dexId);
    targets.push({
      remote: `${REMOTE_GLB_BASE}/regular/${dexId}.glb`,
      local: resolve(publicDir, a.localGlbRegular.slice(1)),
    });
    targets.push({
      remote: `${REMOTE_GLB_BASE}/shiny/${dexId}.glb`,
      local: resolve(publicDir, a.localGlbShiny.slice(1)),
      optional: true,
    });
    targets.push({
      remote: `${REMOTE_SPRITE_BASE}/pokemon/other/official-artwork/${dexId}.png`,
      local: resolve(publicDir, a.officialArtworkRegular.slice(1)),
    });
    targets.push({
      remote: `${REMOTE_SPRITE_BASE}/pokemon/other/official-artwork/shiny/${dexId}.png`,
      local: resolve(publicDir, a.officialArtworkShiny.slice(1)),
    });
    targets.push({
      remote: `${REMOTE_SPRITE_BASE}/pokemon/other/showdown/${dexId}.gif`,
      local: resolve(publicDir, a.showdownGifRegular.slice(1)),
    });
    targets.push({
      remote: `${REMOTE_SPRITE_BASE}/pokemon/other/showdown/shiny/${dexId}.gif`,
      local: resolve(publicDir, a.showdownGifShiny.slice(1)),
    });
  }

  for (const typeInfo of Object.values(manifest.types)) {
    targets.push({
      remote: `${REMOTE_SPRITE_BASE}/types/generation-viii/sword-shield/${typeInfo.typeId}.png`,
      local: resolve(publicDir, typeInfo.localIconUrl.slice(1)),
    });
  }
  for (const badgeInfo of Object.values(manifest.badges)) {
    targets.push({
      remote: `${REMOTE_SPRITE_BASE}/badges/${badgeInfo.badgeId}.png`,
      local: resolve(publicDir, badgeInfo.localIconUrl.slice(1)),
    });
  }
  for (const itemInfo of Object.values(manifest.items)) {
    targets.push({
      remote: `${REMOTE_SPRITE_BASE}/items/${itemInfo.slug}.png`,
      local: resolve(publicDir, itemInfo.localIconUrl.slice(1)),
    });
  }

  return targets;
}

async function runPool<T, R>(
  items: readonly T[],
  concurrency: number,
  worker: (item: T) => Promise<R>,
): Promise<R[]> {
  const results = new Array<R>(items.length);
  let cursor = 0;
  const runners = Array.from({ length: Math.min(concurrency, items.length) }, async () => {
    while (true) {
      const idx = cursor;
      cursor += 1;
      if (idx >= items.length) break;
      results[idx] = await worker(items[idx]);
    }
  });
  await Promise.all(runners);
  return results;
}

async function main() {
  const args = new Set(process.argv.slice(2));
  const scriptDir = dirname(fileURLToPath(import.meta.url));
  const repoRoot = resolve(scriptDir, '..');
  const manifestPath = resolve(repoRoot, 'apps/web/src/assets/manifest.json');
  const publicDir = resolve(repoRoot, 'apps/web/public');
  const indexPath = resolve(publicDir, 'assets/cache-index.json');

  const manifest = buildManifest();

  if (args.size === 0 || args.has('--generate-manifest')) {
    await mkdir(dirname(manifestPath), { recursive: true });
    await writeFile(manifestPath, JSON.stringify(manifest, null, 2) + '\n', 'utf8');
    console.log(
      `[sync-assets] wrote ${manifestPath} (${manifest.heroes.length} heroes, ${manifest.cards.length} cards, ${manifest.tokens.length} tokens)`,
    );
  }

  if (args.has('--sync-core') || args.has('--sync-all')) {
    const force = args.has('--force');
    let prevIndex: Record<string, CacheIndexEntry> = {};
    try {
      prevIndex = JSON.parse(await readFile(indexPath, 'utf8')) as Record<string, CacheIndexEntry>;
    } catch {
      prevIndex = {};
    }

    const targets = buildSyncTargets(manifest, publicDir, args.has('--sync-all'));
    const nextIndex: Record<string, CacheIndexEntry> = { ...prevIndex };

    const outcomes = await runPool(targets, DOWNLOAD_CONCURRENCY, (target) =>
      downloadToLocal(target, prevIndex, force),
    );

    let downloaded = 0;
    let skipped = 0;
    let optionalMissing = 0;
    let totalBytes = 0;
    const failed: Array<{ url: string; reason: string }> = [];

    for (const outcome of outcomes) {
      if (outcome.kind === 'downloaded') {
        downloaded += 1;
        totalBytes += outcome.entry.bytes;
        nextIndex[outcome.entry.localPath] = outcome.entry;
      } else if (outcome.kind === 'skipped') {
        skipped += 1;
        totalBytes += outcome.bytes;
        if (outcome.entry) {
          nextIndex[outcome.entry.localPath] = outcome.entry;
        }
      } else if (outcome.kind === 'optional_missing') {
        optionalMissing += 1;
      } else {
        failed.push({ url: outcome.url, reason: outcome.reason });
      }
    }

    await mkdir(dirname(indexPath), { recursive: true });
    await writeFile(indexPath, JSON.stringify(nextIndex, null, 2) + '\n', 'utf8');

    const totalMb = (totalBytes / (1024 * 1024)).toFixed(2);
    console.log(
      `[sync-assets] ready ${downloaded + skipped}/${targets.length} assets ` +
        `(downloaded=${downloaded}, skipped=${skipped}, optional404=${optionalMissing}, failed=${failed.length}, total=${totalMb} MB) ` +
        `into ${resolve(publicDir, 'assets')}`,
    );

    if (failed.length > 0) {
      for (const item of failed) {
        console.error(`[sync-assets] FAILED ${item.url}: ${item.reason}`);
      }
      process.exit(1);
    }
  }
}

if (import.meta.main) {
  main().catch((err) => {
    console.error(err);
    process.exit(1);
  });
}
