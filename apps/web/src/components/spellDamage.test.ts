import { describe, expect, it } from 'vitest';
import rawCatalog from '../assets/cardCatalog.json';
import { cardTextToKorean } from '../i18n/cardText';
import {
  applySpellDamageToText,
  computeSpellDamageBreakdown,
  computeTotalSpellDamage,
  extractSpellBaseDamage,
  isSpellDamageBoostedCard,
} from './spellDamage';

interface RawCatalogCard {
  cardId: string;
  kind: 'Minion' | 'Spell' | 'Weapon' | 'Secret';
  text: string;
  attack?: number;
}

const catalog = rawCatalog as unknown as RawCatalogCard[];

describe('spellDamage — aggregation, EN/KO text boosting, and preview parsing', () => {
  it('sums non-silenced board minions AND passive_spell_damage modifiers', () => {
    const breakdown = computeSpellDamageBreakdown({
      board: [
        { spell_damage: 1, silenced: false },
        { spell_damage: 2, silenced: false },
        { spell_damage: 2, silenced: true },
        { spell_damage: 0, silenced: false },
      ],
      active_passives: [
        { kind: 'passive_spell_damage', amount: 2 },
        { kind: 'starting_armor', amount: 6 },
        { kind: 'passive_spell_damage', amount: 1 },
      ],
    });

    expect(breakdown).toEqual({ board: 3, passive: 3, total: 6 });
    expect(
      computeTotalSpellDamage({
        board: [],
        active_passives: [{ kind: 'passive_spell_damage', amount: 2 }],
      }),
    ).toBe(2);
  });

  it('boosts damaging spells & secrets identically across English and Korean without false positives', () => {
    // Focus Blast: 8 -> *10*
    const fbEn = applySpellDamageToText('Deal 8 damage to a target.', 2, 'Spell');
    const fbKo = applySpellDamageToText(
      cardTextToKorean('Deal 8 damage to a target.'),
      2,
      'Spell',
    );
    expect(fbEn.boosted).toBe(true);
    expect(fbEn.text).toBe('Deal *10* damage to a target.');
    expect(fbKo.boosted).toBe(true);
    expect(fbKo.text).toBe('대상에게 피해를 *10* 줍니다.');

    // Multi-damage spell (Hydro Pump): 6 -> *8* AND 3 -> *5*
    const hpEn = applySpellDamageToText(
      'Deal 6 damage to a target and 3 damage to all enemy minions. Overload: (2).',
      2,
      'Spell',
    );
    const hpKo = applySpellDamageToText(
      cardTextToKorean(
        'Deal 6 damage to a target and 3 damage to all enemy minions. Overload: (2).',
      ),
      2,
      'Spell',
    );
    expect(hpEn.text).toBe(
      'Deal *8* damage to a target and *5* damage to all enemy minions. Overload: (2).',
    );
    expect(hpKo.text).toBe(
      '대상에게 피해를 *8* 주고 모든 적 하수인에게 피해를 *5* 줍니다. 과부하: (2).',
    );

    // Poison Sting: boosts base 2 -> *4*, leaves "1 more" untouched so total with Combo is 4 + 1 = 5
    const psEn = applySpellDamageToText(
      'Deal 2 damage and inflict Toxic. Combo: Deal 1 more damage.',
      2,
      'Spell',
    );
    const psKo = applySpellDamageToText(
      cardTextToKorean('Deal 2 damage and inflict Toxic. Combo: Deal 1 more damage.'),
      2,
      'Spell',
    );
    expect(psEn.text).toBe('Deal *4* damage and inflict Toxic. Combo: Deal 1 more damage.');
    expect(psKo.text).toBe('피해를 *4* 주고 맹독을 부여합니다. 연계: 피해를 1 더 줍니다.');

    // Damaging secrets: Fire Spin & Thunder Wave
    const fsEn = applySpellDamageToText(
      'Secret: When an enemy attacks your hero, deal 2 damage to all enemies.',
      1,
      'Secret',
    );
    const fsKo = applySpellDamageToText(
      cardTextToKorean('Secret: When an enemy attacks your hero, deal 2 damage to all enemies.'),
      1,
      'Secret',
    );
    expect(fsEn.text).toBe(
      'Secret: When an enemy attacks your hero, deal *3* damage to all enemies.',
    );
    expect(fsKo.text).toBe('비밀: 적이 내 영웅을 공격하면 모든 적에게 피해를 *3* 줍니다.');

    // Heavy Slam armor damage scaling
    const hsEn = applySpellDamageToText(
      'Gain 3 Armor. Deal damage equal to your Armor to an enemy minion.',
      2,
      'Spell',
    );
    const hsKo = applySpellDamageToText(
      cardTextToKorean('Gain 3 Armor. Deal damage equal to your Armor to an enemy minion.'),
      2,
      'Spell',
    );
    expect(hsEn.boosted).toBe(true);
    expect(hsEn.text).toContain('(+*2*)');
    expect(hsKo.boosted).toBe(true);
    expect(hsKo.text).toBe('방어도를 3 얻습니다. 적 하수인 하나에게 내 방어도(+*2*)만큼 피해를 줍니다.');

    // Curse (self-damage) MUST NOT be boosted
    const curseEn = applySpellDamageToText('Draw 2 cards and take 2 damage.', 2, 'Spell');
    const curseKo = applySpellDamageToText(
      cardTextToKorean('Draw 2 cards and take 2 damage.'),
      2,
      'Spell',
    );
    expect(curseEn.boosted).toBe(false);
    expect(curseKo.boosted).toBe(false);

    // Minion Battlecry MUST NOT be boosted
    const bc = applySpellDamageToText(
      'Spell Damage +2. Battlecry: Deal 4 damage to all enemies.',
      2,
      'Minion',
    );
    expect(bc.boosted).toBe(false);
  });

  it('maintains 100% EN/KO parity on boost eligibility across all 247 catalog cards', () => {
    for (const card of catalog) {
      const enBoosted = isSpellDamageBoostedCard({ kind: card.kind, text: card.text });
      const koBoosted = isSpellDamageBoostedCard({
        kind: card.kind,
        text: cardTextToKorean(card.text),
      });
      expect(koBoosted, `${card.cardId} EN/KO boost parity mismatch`).toBe(enBoosted);
    }
  });

  it('extracts exact base damage in both English and Korean for spells, Choose One, Combo, and Heavy Slam', () => {
    expect(
      extractSpellBaseDamage({
        cardId: 'esper_08',
        kind: 'Spell',
        text: cardTextToKorean('Deal 8 damage to a target.'),
      }),
    ).toBe(8);

    expect(
      extractSpellBaseDamage({
        cardId: 'esper_08',
        kind: 'Spell',
        text: 'Deal 8 damage to a target.',
      }),
    ).toBe(8);

    expect(
      extractSpellBaseDamage(
        {
          cardId: 'grass_04',
          kind: 'Spell',
          text: cardTextToKorean('Choose One: Deal 3 damage; or Deal 1 damage and draw a card.'),
        },
        { chooseOneIndex: 0 },
      ),
    ).toBe(3);

    expect(
      extractSpellBaseDamage(
        {
          cardId: 'grass_04',
          kind: 'Spell',
          text: cardTextToKorean('Choose One: Deal 3 damage; or Deal 1 damage and draw a card.'),
        },
        { chooseOneIndex: 1 },
      ),
    ).toBe(1);

    expect(
      extractSpellBaseDamage(
        {
          cardId: 'dark_poison_01',
          kind: 'Spell',
          text: cardTextToKorean('Deal 2 damage and inflict Toxic. Combo: Deal 1 more damage.'),
        },
        { comboActive: false },
      ),
    ).toBe(2);

    expect(
      extractSpellBaseDamage(
        {
          cardId: 'dark_poison_01',
          kind: 'Spell',
          text: cardTextToKorean('Deal 2 damage and inflict Toxic. Combo: Deal 1 more damage.'),
        },
        { comboActive: true },
      ),
    ).toBe(3);

    expect(
      extractSpellBaseDamage(
        {
          cardId: 'steel_rock_12',
          kind: 'Spell',
          text: cardTextToKorean('Gain 3 Armor. Deal damage equal to your Armor to an enemy minion.'),
        },
        { heroArmor: 5 },
      ),
    ).toBe(8);
  });

  it('excludes sleeping and dead minions from Spell Damage totals', () => {
    const breakdown = computeSpellDamageBreakdown({
      board: [
        { spell_damage: 2, silenced: false, health: 3, status: null },
        { spell_damage: 2, silenced: false, health: 4, status: { kind: 'Sleep' } },
        { spell_damage: 1, silenced: false, health: 0, status: null },
        { spell_damage: 1, silenced: false, health: 2, status: { kind: 'Burn' } },
      ],
      active_passives: [],
    });
    expect(breakdown).toEqual({ board: 3, passive: 0, total: 3 });
  });
});
