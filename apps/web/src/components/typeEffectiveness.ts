import type { CardClass, PokemonType } from '../assets/manifest';

export type Effectiveness =
  | 'SuperEffective'
  | 'Neutral'
  | 'NotVeryEffective'
  | 'Immune';

export type CardKeyword =
  | 'Taunt'
  | 'Battlecry'
  | 'Deathrattle'
  | 'DivineShield'
  | 'Charge'
  | 'Rush'
  | 'Windfury'
  | 'Stealth'
  | 'Lifesteal'
  | 'Poisonous'
  | 'Freeze'
  | 'Silence'
  | 'Discover'
  | 'Overload'
  | 'Combo'
  | 'ChooseOne'
  | 'SpellDamage'
  | 'Secret';

export interface TypeDamagePreview {
  baseDamage: number;
  spellDamage: number;
  finalDamage: number;
  effectiveness: Effectiveness;
  multiplier: 2 | 1 | 0.5 | 0;
  multiplierLabel: 'x2' | 'x1' | 'x0.5' | 'x0';
  label: string;
  attackType: PokemonType;
  defenderType: PokemonType;
}

/**
 * Canonical 18 Pokemon types in exact `pokestone-core` TYPE_CHART index order.
 */
export const POKEMON_TYPES: readonly PokemonType[] = [
  'Normal',
  'Fire',
  'Water',
  'Electric',
  'Grass',
  'Ice',
  'Fighting',
  'Poison',
  'Ground',
  'Flying',
  'Psychic',
  'Bug',
  'Rock',
  'Ghost',
  'Dragon',
  'Dark',
  'Steel',
  'Fairy',
] as const;

const TYPE_INDEX: Record<PokemonType, number> = {
  Normal: 0,
  Fire: 1,
  Water: 2,
  Electric: 3,
  Grass: 4,
  Ice: 5,
  Fighting: 6,
  Poison: 7,
  Ground: 8,
  Flying: 9,
  Psychic: 10,
  Bug: 11,
  Rock: 12,
  Ghost: 13,
  Dragon: 14,
  Dark: 15,
  Steel: 16,
  Fairy: 17,
};

const N: Effectiveness = 'Neutral';
const S: Effectiveness = 'SuperEffective';
const R: Effectiveness = 'NotVeryEffective';
const I: Effectiveness = 'Immune';

/**
 * Complete Gen 6+ 18x18 Pokemon single-primary-type effectiveness matrix.
 * Mirrors `crates/pokestone-core/src/type_chart.rs` 1:1.
 * Indexed by `[TYPE_INDEX[attackType]][TYPE_INDEX[defenderType]]`.
 */
export const TYPE_CHART_MATRIX: readonly (readonly Effectiveness[])[] = [
  // Def:  Nor Fir Wat Ele Gra Ice Fig Poi Gro Fly Psy Bug Roc Gho Dra Dar Ste Fai
  /*Nor*/ [N,  N,  N,  N,  N,  N,  N,  N,  N,  N,  N,  N,  R,  I,  N,  N,  R,  N],
  /*Fir*/ [N,  R,  R,  N,  S,  S,  N,  N,  N,  N,  N,  S,  R,  N,  R,  N,  S,  N],
  /*Wat*/ [N,  S,  R,  N,  R,  N,  N,  N,  S,  N,  N,  N,  S,  N,  R,  N,  N,  N],
  /*Ele*/ [N,  N,  S,  R,  R,  N,  N,  N,  I,  S,  N,  N,  N,  N,  R,  N,  N,  N],
  /*Gra*/ [N,  R,  S,  N,  R,  N,  N,  R,  S,  R,  N,  R,  S,  N,  R,  N,  R,  N],
  /*Ice*/ [N,  R,  R,  N,  S,  R,  N,  N,  S,  S,  N,  N,  N,  N,  S,  N,  R,  N],
  /*Fig*/ [S,  N,  N,  N,  N,  S,  N,  R,  N,  R,  R,  R,  S,  I,  N,  S,  S,  R],
  /*Poi*/ [N,  N,  N,  N,  S,  N,  N,  R,  R,  N,  N,  N,  R,  R,  N,  N,  I,  S],
  /*Gro*/ [N,  S,  N,  S,  R,  N,  N,  S,  N,  I,  N,  R,  S,  N,  N,  N,  S,  N],
  /*Fly*/ [N,  N,  N,  R,  S,  N,  S,  N,  N,  N,  N,  S,  R,  N,  N,  N,  R,  N],
  /*Psy*/ [N,  N,  N,  N,  N,  N,  S,  S,  N,  N,  R,  N,  N,  N,  N,  I,  R,  N],
  /*Bug*/ [N,  R,  N,  N,  S,  N,  R,  R,  N,  R,  S,  N,  N,  R,  N,  S,  R,  R],
  /*Roc*/ [N,  S,  N,  N,  N,  S,  R,  N,  R,  S,  N,  S,  N,  N,  N,  N,  R,  N],
  /*Gho*/ [I,  N,  N,  N,  N,  N,  N,  N,  N,  N,  S,  N,  N,  S,  N,  R,  N,  N],
  /*Dra*/ [N,  N,  N,  N,  N,  N,  N,  N,  N,  N,  N,  N,  N,  N,  S,  N,  R,  I],
  /*Dar*/ [N,  N,  N,  N,  N,  N,  R,  N,  N,  N,  S,  N,  N,  S,  N,  R,  N,  R],
  /*Ste*/ [N,  R,  R,  R,  N,  S,  N,  N,  N,  N,  N,  N,  S,  N,  N,  N,  R,  S],
  /*Fai*/ [N,  R,  N,  N,  N,  N,  S,  R,  N,  N,  N,  N,  N,  N,  S,  S,  R,  N],
];

export function getEffectiveness(
  attackType: PokemonType,
  defenderType: PokemonType,
): Effectiveness {
  return TYPE_CHART_MATRIX[TYPE_INDEX[attackType]][TYPE_INDEX[defenderType]];
}

export function getMultiplier(eff: Effectiveness): 2 | 1 | 0.5 | 0 {
  switch (eff) {
    case 'SuperEffective':
      return 2;
    case 'Neutral':
      return 1;
    case 'NotVeryEffective':
      return 0.5;
    case 'Immune':
      return 0;
  }
}

export function getMultiplierLabel(eff: Effectiveness): 'x2' | 'x1' | 'x0.5' | 'x0' {
  switch (eff) {
    case 'SuperEffective':
      return 'x2';
    case 'Neutral':
      return 'x1';
    case 'NotVeryEffective':
      return 'x0.5';
    case 'Immune':
      return 'x0';
  }
}

export function getEffectivenessLabel(eff: Effectiveness): string {
  switch (eff) {
    case 'SuperEffective':
      return 'Super Effective!';
    case 'Neutral':
      return 'Neutral';
    case 'NotVeryEffective':
      return 'Not Very Effective';
    case 'Immune':
      return 'Immune';
  }
}

/**
 * Computes exact damage under 2-charge Type Effectiveness activation.
 * Matches `pokestone-core::type_chart::apply_type_damage`:
 * - total = Math.max(0, baseDamage + spellDamage)
 * - If total === 0 => finalDamage = 0
 * - SuperEffective => total * 2
 * - Neutral => total
 * - NotVeryEffective => Math.max(1, Math.floor(total / 2)) (floor min 1)
 * - Immune => 0
 */
export function calculateTypeDamage(
  baseDamage: number,
  attackType: PokemonType,
  defenderType: PokemonType,
  spellDamage = 0,
): TypeDamagePreview {
  const effectiveness = getEffectiveness(attackType, defenderType);
  const multiplier = getMultiplier(effectiveness);
  const multiplierLabel = getMultiplierLabel(effectiveness);
  const label = getEffectivenessLabel(effectiveness);
  const total = Math.max(0, Math.trunc(baseDamage) + Math.trunc(spellDamage));

  let finalDamage: number;
  if (total <= 0) {
    finalDamage = 0;
  } else {
    switch (effectiveness) {
      case 'SuperEffective':
        finalDamage = total * 2;
        break;
      case 'Neutral':
        finalDamage = total;
        break;
      case 'NotVeryEffective':
        finalDamage = Math.max(1, Math.floor(total / 2));
        break;
      case 'Immune':
        finalDamage = 0;
        break;
    }
  }

  return {
    baseDamage,
    spellDamage,
    finalDamage,
    effectiveness,
    multiplier,
    multiplierLabel,
    label,
    attackType,
    defenderType,
  };
}

/**
 * Warm, tactile enamel & mineral badge palette for each of the 18 Pokemon types.
 */
export const POKEMON_TYPE_META: Record<
  PokemonType,
  { label: string; bg: string; border: string; text: string; crest: string }
> = {
  Normal: { label: 'Normal', bg: '#7d7463', border: '#c4b89f', text: '#fffaf0', crest: '◎' },
  Fire: { label: 'Fire', bg: '#b83b1d', border: '#f2a65a', text: '#fff7ed', crest: '🔥' },
  Water: { label: 'Water', bg: '#1e5f99', border: '#8cc4eb', text: '#f0f8ff', crest: '💧' },
  Electric: { label: 'Electric', bg: '#b58110', border: '#f7d96f', text: '#fffbeb', crest: '⚡' },
  Grass: { label: 'Grass', bg: '#2f7038', border: '#95c97a', text: '#f4fbf2', crest: '🍃' },
  Ice: { label: 'Ice', bg: '#377f94', border: '#b3e3ee', text: '#f0fbfd', crest: '❄' },
  Fighting: { label: 'Fighting', bg: '#8f2d24', border: '#d98a73', text: '#fff5f2', crest: '✊' },
  Poison: { label: 'Poison', bg: '#6e3575', border: '#c28ec9', text: '#fbf4fc', crest: '☠' },
  Ground: { label: 'Ground', bg: '#916734', border: '#dbbe86', text: '#fffaf0', crest: '⛰' },
  Flying: { label: 'Flying', bg: '#4e6f9c', border: '#b6cce8', text: '#f5f9ff', crest: '🪶' },
  Psychic: { label: 'Psychic', bg: '#9c3667', border: '#e69cbe', text: '#fff3f8', crest: '✦' },
  Bug: { label: 'Bug', bg: '#617a26', border: '#bdd177', text: '#f8fced', crest: '❖' },
  Rock: { label: 'Rock', bg: '#786240', border: '#c7b28b', text: '#fcf8f0', crest: '◆' },
  Ghost: { label: 'Ghost', bg: '#4d3b6e', border: '#a994cc', text: '#f6f2fc', crest: '☽' },
  Dragon: { label: 'Dragon', bg: '#3d4c8c', border: '#99a9e6', text: '#f2f5ff', crest: '⚜' },
  Dark: { label: 'Dark', bg: '#423632', border: '#9c8a80', text: '#f7f3f0', crest: '☾' },
  Steel: { label: 'Steel', bg: '#5a6875', border: '#bcc7d1', text: '#f5f8fa', crest: '⛨' },
  Fairy: { label: 'Fairy', bg: '#a35674', border: '#ebbad0', text: '#fff5f9', crest: '✧' },
};

/**
 * Hearthstone-authentic class frame palettes (warm stone, dyed leather, forged bronze/gold).
 */
export const HERO_CLASS_THEME: Record<
  CardClass,
  {
    label: string;
    frameStart: string;
    frameMid: string;
    frameEnd: string;
    trim: string;
    innerBevel: string;
    ribbon: string;
  }
> = {
  Esper: {
    label: 'Esper',
    frameStart: '#5c3c7a',
    frameMid: '#432a5c',
    frameEnd: '#2d1c40',
    trim: '#c9a66b',
    innerBevel: '#8b65ad',
    ribbon: '#4d3166',
  },
  SteelRock: {
    label: 'Steel-Rock',
    frameStart: '#7d3428',
    frameMid: '#5c231a',
    frameEnd: '#3d1610',
    trim: '#c89b55',
    innerBevel: '#a85948',
    ribbon: '#5e281f',
  },
  Fire: {
    label: 'Fire',
    frameStart: '#9c361e',
    frameMid: '#732514',
    frameEnd: '#4a160b',
    trim: '#e0a94c',
    innerBevel: '#c45b3b',
    ribbon: '#6e2313',
  },
  Electric: {
    label: 'Electric',
    frameStart: '#a67b24',
    frameMid: '#7d5916',
    frameEnd: '#52380c',
    trim: '#f0cf75',
    innerBevel: '#cfa042',
    ribbon: '#6e4e14',
  },
  Fairy: {
    label: 'Fairy',
    frameStart: '#cfc3b4',
    frameMid: '#b0a291',
    frameEnd: '#857766',
    trim: '#d9b568',
    innerBevel: '#e8dfd3',
    ribbon: '#8f7d6c',
  },
  DarkPoison: {
    label: 'Dark-Poison',
    frameStart: '#423c45',
    frameMid: '#2e2930',
    frameEnd: '#1c181e',
    trim: '#b39558',
    innerBevel: '#695f6e',
    ribbon: '#302a33',
  },
  Water: {
    label: 'Water',
    frameStart: '#235282',
    frameMid: '#183c61',
    frameEnd: '#0f2740',
    trim: '#c9a863',
    innerBevel: '#477cb0',
    ribbon: '#1a3f66',
  },
  Ghost: {
    label: 'Ghost',
    frameStart: '#4c305e',
    frameMid: '#352042',
    frameEnd: '#22132b',
    trim: '#bda066',
    innerBevel: '#734f8a',
    ribbon: '#382147',
  },
  Grass: {
    label: 'Grass',
    frameStart: '#594228',
    frameMid: '#402f1b',
    frameEnd: '#2b1f11',
    trim: '#b89a56',
    innerBevel: '#82633e',
    ribbon: '#42311c',
  },
  Neutral: {
    label: 'Neutral',
    frameStart: '#6e6456',
    frameMid: '#524a3f',
    frameEnd: '#38322a',
    trim: '#bfa36f',
    innerBevel: '#8f8372',
    ribbon: '#4a4339',
  },
};

export const KEYWORD_META: Record<
  CardKeyword,
  { label: string; description: string; symbol: string }
> = {
  Taunt: {
    label: 'Taunt',
    description: 'Enemies must attack this minion before other targets.',
    symbol: '🛡',
  },
  Battlecry: {
    label: 'Battlecry',
    description: 'Triggers an effect when played from your hand.',
    symbol: '📣',
  },
  Deathrattle: {
    label: 'Deathrattle',
    description: 'Triggers an effect when this minion is destroyed.',
    symbol: '💀',
  },
  DivineShield: {
    label: 'Divine Shield',
    description: 'Absorbs the first instance of damage (>= 1) taken.',
    symbol: '☀',
  },
  Charge: {
    label: 'Charge',
    description: 'Can attack immediately on the turn it is summoned.',
    symbol: '⚔',
  },
  Rush: {
    label: 'Rush',
    description: 'Can attack enemy minions immediately on the turn it is summoned.',
    symbol: '💨',
  },
  Windfury: {
    label: 'Windfury',
    description: 'Can attack twice each turn.',
    symbol: '🌀',
  },
  Stealth: {
    label: 'Stealth',
    description: 'Cannot be attacked or targeted until it deals damage.',
    symbol: '🌫',
  },
  Lifesteal: {
    label: 'Lifesteal',
    description: 'Damage dealt also heals your hero for the same amount.',
    symbol: '♥',
  },
  Poisonous: {
    label: 'Poisonous',
    description: 'Destroys any minion damaged by this character.',
    symbol: '🧪',
  },
  Freeze: {
    label: 'Freeze',
    description: 'Frozen characters miss their next attack.',
    symbol: '❄',
  },
  Silence: {
    label: 'Silence',
    description: 'Removes all card text, buffs, and enchantments.',
    symbol: '🔕',
  },
  Discover: {
    label: 'Discover',
    description: 'Choose one of three class or neutral cards to add to your hand.',
    symbol: '🔍',
  },
  Overload: {
    label: 'Overload',
    description: 'Locks mana crystals on your next turn.',
    symbol: '⚡',
  },
  Combo: {
    label: 'Combo',
    description: 'Bonus effect if you already played another card this turn.',
    symbol: '✦',
  },
  ChooseOne: {
    label: 'Choose One',
    description: 'Pick one of two effects when played.',
    symbol: '❖',
  },
  SpellDamage: {
    label: 'Spell Damage',
    description: 'Your damaging spells deal extra damage before type multipliers.',
    symbol: '✨',
  },
  Secret: {
    label: 'Secret',
    description: 'Hidden until a specific condition occurs on the opponent turn.',
    symbol: '?',
  },
};
