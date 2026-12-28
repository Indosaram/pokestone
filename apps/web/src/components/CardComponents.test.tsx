import { useState } from 'react';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { getAssetsByDexId, type Rarity } from '../assets/manifest';
import { CardView, type CardViewData } from './CardView';
import { HandArc, type HandCardEntry } from './HandArc';
import { MinionToken, type MinionTokenData } from './MinionToken';
import { TargetingArrow } from './TargetingArrow';
import { TypeBurstGauge } from './TypeBurstGauge';
import {
  POKEMON_TYPES,
  calculateTypeDamage,
  getEffectiveness,
} from './typeEffectiveness';

afterEach(() => {
  cleanup();
});

function makeCard(overrides: Partial<CardViewData> = {}): CardViewData {
  return {
    cardId: 'fire_charizard',
    name: 'Charizard',
    dexId: 6,
    heroClass: 'Fire',
    pokemonType: 'Fire',
    kind: 'Minion',
    rarity: 'Legendary',
    finish: 'normal',
    cost: 6,
    attack: 6,
    health: 6,
    keywords: ['Charge', 'Battlecry'],
    text: 'Charge. Battlecry: Deal 4 Fire damage.',
    ...overrides,
  };
}

function makeMinion(overrides: Partial<MinionTokenData> = {}): MinionTokenData {
  return {
    entityId: 'minion-1',
    cardId: 'grass_venusaur',
    name: 'Venusaur',
    dexId: 3,
    pokemonType: 'Grass',
    finish: 'normal',
    attack: 5,
    health: 7,
    maxHealth: 7,
    keywords: ['Taunt'],
    taunt: true,
    ...overrides,
  };
}

describe('CardView — Normal vs Golden (Shiny), Rarity Gems & Hearthstone Anatomy', () => {
  it('renders Normal vs Golden (Shiny) CSS classes, holographic layer, and manifest artwork URLs with zero WebGL canvases', () => {
    const assets = getAssetsByDexId(6);
    const normalCard = makeCard({ cardId: 'charizard_normal', finish: 'normal' });
    const goldenCard = makeCard({ cardId: 'charizard_golden', finish: 'golden' });

    const { container } = render(
      <div>
        <CardView card={normalCard} playable />
        <CardView card={goldenCard} comboActive />
      </div>,
    );

    // Zero WebGL/canvas per card
    expect(container.querySelectorAll('canvas').length).toBe(0);

    const normalEl = screen.getByTestId('card-view-charizard_normal');
    const goldenEl = screen.getByTestId('card-view-charizard_golden');

    expect(normalEl.getAttribute('data-finish')).toBe('normal');
    expect(normalEl.className).toContain('hs-card-normal');
    expect(normalEl.className).toContain('hs-card-playable');
    expect(normalEl.getAttribute('data-playable')).toBe('true');

    expect(goldenEl.getAttribute('data-finish')).toBe('golden');
    expect(goldenEl.className).toContain('hs-card-golden');
    expect(goldenEl.className).toContain('hs-card-combo');
    expect(goldenEl.getAttribute('data-combo-active')).toBe('true');

    const normalArt = screen.getByTestId('card-artwork-charizard_normal') as HTMLImageElement;
    const goldenArt = screen.getByTestId('card-artwork-charizard_golden') as HTMLImageElement;

    expect(normalArt.src).toContain(assets.officialArtworkRegular);
    expect(goldenArt.src).toContain(assets.showdownGifShiny);
    expect(screen.getAllByTestId('golden-holo-layer')).toHaveLength(1);
    expect(screen.getByTestId('golden-holo-layer').querySelector('.hs-golden-prism')).toBeTruthy();
    expect(screen.getByTestId('shiny-badge')).toBeTruthy();
  });

  it('renders dedicated golden spell frame and animated energy aura for Golden Spells', () => {
    const normalSpell = makeCard({
      cardId: 'fire_flamethrower_normal',
      name: 'Flamethrower',
      kind: 'Spell',
      rarity: 'Rare',
      finish: 'normal',
      cost: 4,
      attack: undefined,
      health: undefined,
      keywords: [],
      text: 'Deal 4 Fire damage.',
    });
    const goldenSpell = {
      ...normalSpell,
      cardId: 'fire_flamethrower_golden',
      finish: 'golden' as const,
    };

    const { container } = render(
      <div>
        <CardView card={normalSpell} />
        <CardView card={goldenSpell} />
      </div>,
    );

    const goldenCardEl = screen.getByTestId('card-view-fire_flamethrower_golden');
    const frameImg = goldenCardEl.querySelector('.hs-card-frame') as HTMLImageElement | null;
    expect(frameImg?.getAttribute('src')).toBe('/ui/cards/spell-golden.webp');
    expect(screen.getAllByTestId('golden-spell-aura')).toHaveLength(1);
    expect(container.querySelectorAll('.hs-golden-prism')).toHaveLength(1);
  });

  it('renders all 4 rarity gems (Common, Rare, Epic, Legendary) and Legendary dragon crown', () => {
    const rarities: Rarity[] = ['Common', 'Rare', 'Epic', 'Legendary'];

    render(
      <div>
        {rarities.map((rarity) => (
          <CardView
            key={rarity}
            card={makeCard({
              cardId: `card_${rarity.toLowerCase()}`,
              rarity,
            })}
          />
        ))}
      </div>,
    );

    const gems = screen.getAllByTestId('rarity-gem');
    expect(gems).toHaveLength(4);
    expect(gems.map((g) => g.getAttribute('data-rarity'))).toEqual([
      'Common',
      'Rare',
      'Epic',
      'Legendary',
    ]);

    // Exactly 1 Legendary dragon crown finial
    expect(screen.getAllByTestId('legendary-dragon-crown')).toHaveLength(1);
  });

  it('shows Hearthstone parchment tooltip when hovering a keyword chip', () => {
    render(<CardView card={makeCard({ keywords: ['Taunt', 'Battlecry'] })} />);
    const tauntChip = screen.getByTestId('keyword-chip-Taunt');
    fireEvent.mouseEnter(tauntChip);
    const tooltip = screen.getByTestId('keyword-tooltip-Taunt');
    expect(tooltip.textContent).toContain('Enemies must attack this minion');
  });

  it('renders painted move artwork for Spell/Secret/Weapon cards (including pack _slot_ IDs) and never falls back to Pokemon sprites', () => {
    const pulledSpell = makeCard({
      cardId: 'fire_03_slot_2',
      name: 'Ember',
      dexId: 0,
      kind: 'Spell',
      rarity: 'Common',
      cost: 1,
      attack: undefined,
      health: undefined,
      keywords: [],
      text: 'Deal 3 damage to a target.',
    });

    const { rerender } = render(<CardView card={pulledSpell} />);
    const art = screen.getByTestId('card-artwork-fire_03_slot_2') as HTMLImageElement;
    expect(art.getAttribute('src')).toBe('/ui/moves/fire_03.webp');
    expect(art.className).toContain('hs-card-move');

    // On error, falls back to elemental type backdrop — never a Pokemon sprite
    fireEvent.error(art);
    expect(art.getAttribute('src')).toBe('/ui/types/Fire.webp');
    expect(art.getAttribute('src')).not.toContain('PokeAPI');

    // Switching to another spell resets fallbackIndex back to primary move artwork
    rerender(
      <CardView
        card={{
          ...pulledSpell,
          cardId: 'esper_03_slot_4',
          name: 'Ice Beam',
          heroClass: 'Esper',
          pokemonType: 'Ice',
        }}
      />,
    );
    const nextArt = screen.getByTestId('card-artwork-esper_03_slot_4') as HTMLImageElement;
    expect(nextArt.getAttribute('src')).toBe('/ui/moves/esper_03.webp');
  });
});

describe('MinionToken, HandArc & TargetingArrow', () => {
  it('renders sculpted Taunt shield, Golden Divine Shield dome, and live damage preview badge', () => {
    const preview = calculateTypeDamage(6, 'Fire', 'Grass', 0);
    render(
      <MinionToken
        minion={makeMinion({ taunt: true, divineShield: true })}
        damagePreview={preview}
      />,
    );

    expect(screen.getByTestId('taunt-shield')).toBeTruthy();
    expect(screen.getByTestId('divine-shield-dome')).toBeTruthy();
    const badge = screen.getByTestId('damage-preview-badge');
    expect(badge.getAttribute('data-effectiveness')).toBe('SuperEffective');
    expect(badge.getAttribute('data-multiplier')).toBe('x2');
    expect(badge.textContent).toContain('12 DMG');
  });

  it('renders Type Guard barrier on a guarded minion', () => {
    render(<MinionToken minion={makeMinion({ typeGuard: true })} />);
    expect(screen.getByTestId('type-guard-barrier')).toBeTruthy();
    expect(screen.getByTestId('minion-token-minion-1').getAttribute('data-type-guard')).toBe('true');
  });

  it('renders Pokemon status condition overlays and badges (including stacked Confuse)', () => {
    const { rerender } = render(
      <MinionToken
        minion={makeMinion({
          status: { kind: 'Burn', attack_penalty: 2 },
          confusedTurns: 2,
        })}
      />,
    );
    expect(screen.getByTestId('status-overlay-Burn')).toBeTruthy();
    expect(screen.getByTestId('status-badge-Burn')).toBeTruthy();
    expect(screen.getByTestId('status-overlay-Confuse')).toBeTruthy();
    expect(screen.getByTestId('status-badge-Confuse')).toBeTruthy();
    expect(screen.getByTestId('minion-token-minion-1').getAttribute('data-status')).toBe('Burn');
    expect(screen.getByTestId('minion-token-minion-1').getAttribute('data-confused')).toBe('true');

    rerender(
      <MinionToken
        minion={makeMinion({
          status: { kind: 'Toxic', next_damage: 3 },
        })}
      />,
    );
    expect(screen.getByTestId('status-overlay-Toxic')).toBeTruthy();
    expect(screen.getByTestId('status-badge-Toxic').textContent).toContain('3');

    rerender(
      <MinionToken
        minion={makeMinion({
          status: { kind: 'Paralyze' },
        })}
      />,
    );
    expect(screen.getByTestId('status-overlay-Paralyze')).toBeTruthy();
    expect(screen.getByTestId('status-badge-Paralyze')).toBeTruthy();

    rerender(
      <MinionToken
        minion={makeMinion({
          taunt: true,
          status: { kind: 'Sleep', turns_left: 2 },
        })}
      />,
    );
    expect(screen.getByTestId('status-overlay-Sleep')).toBeTruthy();
    expect(screen.getByTestId('status-badge-Sleep').textContent).toContain('2');
    expect(screen.getByTestId('taunt-shield').className).toContain('opacity-35');
  });

  it('renders fanned HandArc and curved SVG TargetingArrow overlay', () => {
    const entries: HandCardEntry[] = [
      { instanceId: 'h1', card: makeCard({ cardId: 'c1', name: 'Charmander', dexId: 4 }), playable: true },
      { instanceId: 'h2', card: makeCard({ cardId: 'c2', name: 'Charizard', dexId: 6, finish: 'golden' }), playable: true },
    ];
    const preview = calculateTypeDamage(6, 'Fire', 'Grass', 0);

    render(
      <div>
        <HandArc cards={entries} />
        <TargetingArrow
          origin={{ x: 100, y: 400 }}
          target={{ x: 420, y: 180 }}
          typeBurstActive
          damagePreview={preview}
        />
      </div>,
    );

    expect(screen.getByTestId('hand-arc')).toBeTruthy();
    expect(screen.getByTestId('hand-slot-h1')).toBeTruthy();
    expect(screen.getByTestId('hand-slot-h2')).toBeTruthy();
    expect(screen.getByTestId('targeting-arrow-overlay')).toBeTruthy();
    expect(screen.getByTestId('targeting-arrow-preview').textContent).toContain('12 DMG');
  });
});

describe('HandArc enlargement', () => {
  it('enlarges the card under the pointer, but not once a card is chosen', () => {
    const entries: HandCardEntry[] = [
      { instanceId: 'h1', card: makeCard({ cardId: 'c1' }), playable: true },
      { instanceId: 'h2', card: makeCard({ cardId: 'c2' }), playable: true },
    ];
    const { rerender } = render(<HandArc cards={entries} />);
    const slot = screen.getByTestId('hand-slot-h1');
    const resting = slot.style.zIndex;
    fireEvent.mouseEnter(screen.getByTestId('card-view-c1'));
    const enlarged = slot.style.transform;
    expect(slot.style.zIndex).not.toBe(resting);

    rerender(<HandArc cards={entries} selectedInstanceId="h1" />);
    expect(slot.style.transform).not.toBe(enlarged);
    rerender(<HandArc cards={entries} selectedInstanceId="h2" />);
    expect(slot.style.zIndex).toBe(resting);
  });
});

describe('TypeBurstGauge — 2-Charge Decrement (2 -> 1 -> 0 -> disabled)', () => {
  function StatefulTypeBurstHarness() {
    const [charges, setCharges] = useState(2);
    const [active, setActive] = useState(false);

    return (
      <div>
        <TypeBurstGauge
          charges={charges}
          active={active}
          onToggle={() => {
            if (charges <= 0) return;
            setActive((prev) => !prev);
          }}
        />
        <button
          type="button"
          data-testid="fire-burst-attack"
          onClick={() => {
            if (active && charges > 0) {
              setCharges((c) => Math.max(0, c - 1));
              setActive(false);
            }
          }}
        >
          Execute Attack
        </button>
      </div>
    );
  }

  it('decrements charges 2 -> 1 -> 0 and strictly disables toggling at 0 charges', () => {
    render(<StatefulTypeBurstHarness />);
    const toggle = screen.getByTestId('type-burst-toggle') as HTMLButtonElement;
    const attackBtn = screen.getByTestId('fire-burst-attack');

    // Start at 2 charges, enabled, inactive
    expect(toggle.disabled).toBe(false);
    expect(toggle.getAttribute('data-charges')).toBe('2');
    expect(toggle.getAttribute('data-active')).toBe('false');
    expect(screen.getByTestId('type-burst-charge-count').textContent).toBe('2 / 2');

    // Toggle ON and consume 1st charge -> 1/2
    fireEvent.click(toggle);
    expect(toggle.getAttribute('data-active')).toBe('true');
    fireEvent.click(attackBtn);
    expect(toggle.getAttribute('data-charges')).toBe('1');
    expect(toggle.getAttribute('data-active')).toBe('false');
    expect(toggle.disabled).toBe(false);

    // Toggle ON and consume 2nd charge -> 0/2 (disabled)
    fireEvent.click(toggle);
    expect(toggle.getAttribute('data-active')).toBe('true');
    fireEvent.click(attackBtn);
    expect(toggle.getAttribute('data-charges')).toBe('0');
    expect(toggle.getAttribute('data-active')).toBe('false');
    expect(toggle.disabled).toBe(true);
    expect(toggle.getAttribute('aria-disabled')).toBe('true');

    // Attempt to toggle when charges == 0 -> stays strictly disabled & inactive
    fireEvent.click(toggle);
    expect(toggle.disabled).toBe(true);
    expect(toggle.getAttribute('data-active')).toBe('false');
  });

  it('never calls onToggle when rendered with 0 charges', () => {
    const onToggle = vi.fn();
    render(<TypeBurstGauge charges={0} active={false} onToggle={onToggle} />);
    const toggle = screen.getByTestId('type-burst-toggle') as HTMLButtonElement;
    expect(toggle.disabled).toBe(true);
    fireEvent.click(toggle);
    expect(onToggle).not.toHaveBeenCalled();
  });
});

describe('typeEffectiveness — 18-Type Matrix & Exact Damage Math', () => {
  it('covers all 18 Pokemon types and exact 8 Gen 6+ immunities', () => {
    expect(POKEMON_TYPES).toHaveLength(18);
    const immunities: Array<[string, string]> = [];
    for (const atk of POKEMON_TYPES) {
      for (const def of POKEMON_TYPES) {
        if (getEffectiveness(atk, def) === 'Immune') {
          immunities.push([atk, def]);
        }
      }
    }
    expect(immunities).toHaveLength(8);
    expect(immunities).toContainEqual(['Normal', 'Ghost']);
    expect(immunities).toContainEqual(['Electric', 'Ground']);
    expect(immunities).toContainEqual(['Fighting', 'Ghost']);
    expect(immunities).toContainEqual(['Poison', 'Steel']);
    expect(immunities).toContainEqual(['Ground', 'Flying']);
    expect(immunities).toContainEqual(['Psychic', 'Dark']);
    expect(immunities).toContainEqual(['Ghost', 'Normal']);
    expect(immunities).toContainEqual(['Dragon', 'Fairy']);
  });

  it('computes x2 Super Effective, x0.5 floor min 1, x0 Immune, and Spell Damage before multiplier', () => {
    // x2 Super Effective: Fire -> Grass (6 + 0) * 2 = 12
    const superEff = calculateTypeDamage(6, 'Fire', 'Grass');
    expect(superEff.effectiveness).toBe('SuperEffective');
    expect(superEff.multiplierLabel).toBe('x2');
    expect(superEff.finalDamage).toBe(12);

    // Spell Damage added before multiplier: (4 + 2) * 2 = 12
    const withSpellDmg = calculateTypeDamage(4, 'Fire', 'Grass', 2);
    expect(withSpellDmg.finalDamage).toBe(12);

    // x0.5 Not Very Effective: floor min 1 (never 0!)
    expect(calculateTypeDamage(1, 'Fire', 'Water').finalDamage).toBe(1);
    expect(calculateTypeDamage(2, 'Fire', 'Water').finalDamage).toBe(1);
    expect(calculateTypeDamage(3, 'Fire', 'Water').finalDamage).toBe(1);
    expect(calculateTypeDamage(5, 'Fire', 'Water').finalDamage).toBe(2);
    expect(calculateTypeDamage(6, 'Fire', 'Water').finalDamage).toBe(3);
    expect(calculateTypeDamage(3, 'Fire', 'Water').multiplierLabel).toBe('x0.5');

    // x0 Immune: always exact 0 regardless of base + spell damage
    const immune = calculateTypeDamage(10, 'Electric', 'Ground', 5);
    expect(immune.effectiveness).toBe('Immune');
    expect(immune.multiplierLabel).toBe('x0');
    expect(immune.finalDamage).toBe(0);

    // Inverse Room flips x2 -> x0.5, x0.5 -> x2, and x0 Immune -> x2
    expect(calculateTypeDamage(4, 'Fire', 'Grass', 0, { inverted: true }).finalDamage).toBe(2);
    expect(calculateTypeDamage(4, 'Grass', 'Fire', 0, { inverted: true }).finalDamage).toBe(8);
    expect(calculateTypeDamage(3, 'Psychic', 'Dark', 0, { inverted: true }).finalDamage).toBe(6);

    // Type Guard cancels SuperEffective burst to x1, keeps Resist/Immune, and reduces Neutral by 1 (min 1)
    expect(calculateTypeDamage(5, 'Fire', 'Grass', 0, { targetGuarded: true }).finalDamage).toBe(5);
    expect(calculateTypeDamage(4, 'Fire', 'Normal', 0, { targetGuarded: true }).finalDamage).toBe(3);

    // Solid Rock aura negates SuperEffective bonus to x1
    expect(calculateTypeDamage(5, 'Fire', 'Grass', 0, { weaknessNegated: true }).finalDamage).toBe(5);
  });
});

describe('Spell Damage UI — CardView boosted text & MinionToken arcane aura', () => {
  it('renders *N* boosted damage values and arcane shimmer on damaging spells/secrets only', () => {
    const damagingSpell = makeCard({
      cardId: 'esper_08',
      name: 'Focus Blast',
      kind: 'Spell',
      pokemonType: 'Fighting',
      attack: undefined,
      health: undefined,
      keywords: [],
      text: 'Deal 8 damage to a target.',
    });
    const utilitySpell = makeCard({
      cardId: 'esper_05',
      name: 'Calm Mind',
      kind: 'Spell',
      pokemonType: 'Psychic',
      attack: undefined,
      health: undefined,
      keywords: [],
      text: 'Draw 2 cards.',
    });

    render(
      <div>
        <CardView card={damagingSpell} spellDamageBonus={2} />
        <CardView card={utilitySpell} spellDamageBonus={2} />
      </div>,
    );

    const boostedEl = screen.getByTestId('card-view-esper_08');
    expect(boostedEl.getAttribute('data-spell-boosted')).toBe('true');
    expect(boostedEl.querySelector('[data-testid="spell-boosted-aura"]')).toBeTruthy();
    expect(screen.getByTestId('spell-damage-boosted-value').textContent).toBe('*10*');

    const utilityEl = screen.getByTestId('card-view-esper_05');
    expect(utilityEl.getAttribute('data-spell-boosted')).toBe('false');
    expect(utilityEl.querySelector('[data-testid="spell-boosted-aura"]')).toBeNull();
  });

  it('renders Spell Damage arcane aura and +N emblem on MinionToken when spellDamage > 0', () => {
    const { rerender } = render(<MinionToken minion={makeMinion({ spellDamage: 2 })} />);
    expect(screen.getByTestId('minion-token-minion-1').getAttribute('data-spell-damage')).toBe('2');
    expect(screen.getByTestId('spell-damage-aura')).toBeTruthy();
    expect(screen.getByTestId('spell-damage-mark').textContent).toContain('+2');

    rerender(<MinionToken minion={makeMinion({ spellDamage: 0 })} />);
    expect(screen.getByTestId('minion-token-minion-1').getAttribute('data-spell-damage')).toBe('0');
    expect(screen.queryByTestId('spell-damage-aura')).toBeNull();
    expect(screen.queryByTestId('spell-damage-mark')).toBeNull();
  });
});

describe('Evolution UI — CardView rule tooltip, ready pill, and MinionToken live preview', () => {
  it('highlights the evolution clause with a parchment rule tooltip and shows the evolve-ready pill', () => {
    const charmeleon = makeCard({
      cardId: 'fire_02',
      name: 'Charmeleon',
      dexId: 5,
      cost: 3,
      attack: 4,
      health: 4,
      keywords: ['Rush'],
      evolvesFromName: 'Charmander',
      text: 'Evolves from Charmander. Rush.',
    });

    render(<CardView card={charmeleon} playable evolveReadyCost={2} />);

    const cardEl = screen.getByTestId('card-view-fire_02');
    expect(cardEl.getAttribute('data-evolve-ready')).toBe('true');
    const pill = screen.getByTestId('card-evolve-pill');
    expect(pill.textContent).toContain('2');

    const evolveChip = screen.getByTestId('evolve-rule-chip');
    fireEvent.mouseEnter(evolveChip);
    const tooltip = screen.getByTestId('evolve-rule-tooltip');
    expect(tooltip.textContent).toContain('Charmander');
    expect(tooltip.textContent).toContain('+1/+1');
  });

  it('renders MinionToken live evolution preview when targeted and forwards click event', () => {
    const onParentClick = vi.fn();
    const onTokenClick = vi.fn((_m, e: React.MouseEvent<HTMLDivElement>) => e.stopPropagation());

    render(
      <div onClick={onParentClick}>
        <MinionToken
          minion={makeMinion({ entityId: '201', name: 'Charmander', attack: 2, health: 1, maxHealth: 2 })}
          highlighted
          targeted
          evolveCost={2}
          evolvePreview={{
            cost: 2,
            savedMana: 1,
            targetName: 'Charmeleon',
            resultingAttack: 5,
            resultingHealth: 5,
            bonusAttack: 1,
            bonusHealth: 1,
            healsDamage: true,
            unfreezes: true,
            refreshesAttack: true,
            grantsRushAndDraw: false,
          }}
          onClick={onTokenClick}
        />
      </div>,
    );

    const preview = screen.getByTestId('evolve-preview-badge');
    expect(preview.textContent).toContain('Charmeleon (5/5)');
    expect(preview.textContent).toContain('-1 Mana');
    expect(preview.textContent).toContain('+1/+1');
    expect(preview.textContent).toContain('Full Heal');
    expect(preview.textContent).toContain('Unfreeze');
    expect(preview.textContent).toContain('Attack Again');

    fireEvent.click(screen.getByTestId('minion-token-201'));
    expect(onTokenClick).toHaveBeenCalledTimes(1);
    expect(onParentClick).not.toHaveBeenCalled();
  });
});
