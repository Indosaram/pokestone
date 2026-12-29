import type { PassiveEffect } from '../state/matchClient';

export interface SpellDamageBreakdown {
  board: number;
  passive: number;
  total: number;
}

export interface SpellDamageSegment {
  text: string;
  boosted?: boolean;
  baseValue?: number;
  boostedValue?: number;
}

export interface SpellDamageTextResult {
  text: string;
  segments: SpellDamageSegment[];
  boosted: boolean;
}

export interface SpellDamagePlayerLike {
  board: readonly {
    spell_damage?: number;
    silenced?: boolean;
    health?: number;
    status?: { kind: string } | null;
  }[];
  active_passives?: readonly PassiveEffect[];
}

/**
 * Mirrors `pokestone_core::keywords::total_spell_damage`:
 * sums living, awake, non-silenced friendly board minions' `spell_damage` plus all `passive_spell_damage` modifiers.
 */
export function computeSpellDamageBreakdown(player: SpellDamagePlayerLike): SpellDamageBreakdown {
  const board = player.board.reduce(
    (sum, m) =>
      sum +
      (m.silenced || m.status?.kind === 'Sleep' || (typeof m.health === 'number' && m.health <= 0)
        ? 0
        : Math.max(0, m.spell_damage ?? 0)),
    0,
  );
  const passive = (player.active_passives ?? []).reduce(
    (sum, p) => (p.kind === 'passive_spell_damage' ? sum + Math.max(0, p.amount ?? 0) : sum),
    0,
  );
  return { board, passive, total: board + passive };
}

export function computeTotalSpellDamage(player: SpellDamagePlayerLike): number {
  return computeSpellDamageBreakdown(player).total;
}

/**
 * Matches spell/secret damage clauses in both English and Korean:
 * - EN numeric: `Deal 3 damage`, `deal 2 damage`, `and 3 damage` (excludes `Deal 2 more damage` and `take 2 damage`)
 * - KO numeric: `피해를 3 주고`, `피해를 8 줍니다` (excludes `피해를 2 받습니다`, `피해를 2 더 줍니다`, `피해를 입은`)
 * - EN armor scaling: `Deal damage equal to your Armor`
 * - KO armor scaling: `내 방어도만큼 피해를`
 */
const DAMAGE_CLAUSE_PATTERN =
  /\b((?:deal|and)\s+)(\d+)(\s+damage\b)|(피해를\s+)(\d+)(\s+(?:줍|주))|(Deal damage equal to your Armor)\b|(내 방어도)(만큼 피해를)/gi;

/**
 * Applies active Spell Damage `+bonus` to spell or secret rules text, wrapping boosted values
 * in Hearthstone-style `*N*` markers and returning structured segments for rich styling.
 */
export function applySpellDamageToText(
  text: string,
  bonus: number,
  cardKind?: 'Minion' | 'Spell' | 'Weapon' | 'Secret',
): SpellDamageTextResult {
  const cleanBonus = Math.max(0, Math.trunc(bonus));
  if (
    cleanBonus <= 0 ||
    !text ||
    (cardKind !== undefined && cardKind !== 'Spell' && cardKind !== 'Secret')
  ) {
    return { text, segments: [{ text }], boosted: false };
  }

  const segments: SpellDamageSegment[] = [];
  let lastIndex = 0;
  let boosted = false;
  DAMAGE_CLAUSE_PATTERN.lastIndex = 0;

  let match: RegExpExecArray | null;
  while ((match = DAMAGE_CLAUSE_PATTERN.exec(text)) !== null) {
    const start = match.index;
    if (start > lastIndex) {
      segments.push({ text: text.slice(lastIndex, start) });
    }

    if (match[1] !== undefined && match[2] !== undefined && match[3] !== undefined) {
      const base = Number.parseInt(match[2], 10);
      const next = base + cleanBonus;
      segments.push({ text: match[1] });
      segments.push({
        text: `*${next}*`,
        boosted: true,
        baseValue: base,
        boostedValue: next,
      });
      segments.push({ text: match[3] });
      boosted = true;
    } else if (match[4] !== undefined && match[5] !== undefined && match[6] !== undefined) {
      const base = Number.parseInt(match[5], 10);
      const next = base + cleanBonus;
      segments.push({ text: match[4] });
      segments.push({
        text: `*${next}*`,
        boosted: true,
        baseValue: base,
        boostedValue: next,
      });
      segments.push({ text: match[6] });
      boosted = true;
    } else if (match[7] !== undefined) {
      segments.push({ text: `${match[7]} ` });
      segments.push({
        text: `(+*${cleanBonus}*)`,
        boosted: true,
        boostedValue: cleanBonus,
      });
      boosted = true;
    } else if (match[8] !== undefined && match[9] !== undefined) {
      segments.push({ text: match[8] });
      segments.push({
        text: `(+*${cleanBonus}*)`,
        boosted: true,
        boostedValue: cleanBonus,
      });
      segments.push({ text: match[9] });
      boosted = true;
    }

    lastIndex = DAMAGE_CLAUSE_PATTERN.lastIndex;
  }

  if (!boosted) {
    return { text, segments: [{ text }], boosted: false };
  }

  if (lastIndex < text.length) {
    segments.push({ text: text.slice(lastIndex) });
  }

  return {
    text: segments.map((s) => s.text).join(''),
    segments,
    boosted: true,
  };
}

/** True when a Spell or Secret card deals damage that scales with Spell Damage. */
export function isSpellDamageBoostedCard(card: {
  kind: 'Minion' | 'Spell' | 'Weapon' | 'Secret';
  text: string;
}): boolean {
  if (card.kind !== 'Spell' && card.kind !== 'Secret') return false;
  return applySpellDamageToText(card.text, 1, card.kind).boosted;
}

/**
 * Extracts authoritative base damage for a card (in either English or Korean)
 * for live Type Effectiveness previews, accounting for Heavy Slam armor scaling,
 * Poison Sting Combo, and Choose One options.
 */
export function extractSpellBaseDamage(
  card: {
    cardId: string;
    kind: 'Minion' | 'Spell' | 'Weapon' | 'Secret';
    text: string;
    attack?: number;
  },
  options: {
    chooseOneIndex?: number | null;
    comboActive?: boolean;
    heroArmor?: number;
  } = {},
): number {
  if (card.cardId === 'steel_rock_12') {
    return (options.heroArmor ?? 0) + 3;
  }
  if (card.cardId === 'dark_poison_01') {
    return options.comboActive ? 3 : 2;
  }

  let sourceText = card.text;
  if (options.chooseOneIndex === 0 || options.chooseOneIndex === 1) {
    const chooseMatch = sourceText.match(
      /(?:Choose One|선택):\s*(.+?)(?:;\s*or|\. 또는)\s*(.+?)\.?$/i,
    );
    if (chooseMatch) {
      sourceText = chooseMatch[options.chooseOneIndex + 1].trim();
    }
  }

  const enMatch = sourceText.match(/\bdeal\s+(\d+)\s+damage\b/i);
  if (enMatch) {
    const parsed = Number.parseInt(enMatch[1], 10);
    if (Number.isFinite(parsed) && parsed > 0) return parsed;
  }

  const koMatch = sourceText.match(/피해를\s+(\d+)\s+(?:줍|주)/);
  if (koMatch) {
    const parsed = Number.parseInt(koMatch[1], 10);
    if (Number.isFinite(parsed) && parsed > 0) return parsed;
  }

  return card.kind === 'Spell' ? 2 : (card.attack ?? 1);
}
