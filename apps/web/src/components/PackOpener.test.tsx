import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { pulledCardToCardViewData } from '../state/collectionApi';
import type { CardViewData } from './CardView';
import { PackOpener, generateDemoPack } from './PackOpener';

const CUSTOM_PACK: CardViewData[] = [
  {
    cardId: 'test_c1',
    name: 'Charmander',
    dexId: 4,
    heroClass: 'Fire',
    pokemonType: 'Fire',
    kind: 'Minion',
    rarity: 'Common',
    finish: 'normal',
    cost: 1,
    attack: 2,
    health: 1,
    text: 'Battlecry: Deal 1 damage.',
  },
  {
    cardId: 'test_c2',
    name: 'Squirtle',
    dexId: 7,
    heroClass: 'Water',
    pokemonType: 'Water',
    kind: 'Minion',
    rarity: 'Common',
    finish: 'normal',
    cost: 1,
    attack: 1,
    health: 3,
    text: 'Taunt.',
  },
  {
    cardId: 'test_r1',
    name: 'Alakazam',
    dexId: 65,
    heroClass: 'Esper',
    pokemonType: 'Psychic',
    kind: 'Minion',
    rarity: 'Rare',
    finish: 'normal',
    cost: 4,
    attack: 3,
    health: 4,
    text: 'Spell Damage +1.',
  },
  {
    cardId: 'test_e1',
    name: 'Gengar',
    dexId: 94,
    heroClass: 'Ghost',
    pokemonType: 'Ghost',
    kind: 'Minion',
    rarity: 'Epic',
    finish: 'golden',
    cost: 5,
    attack: 5,
    health: 4,
    text: 'Stealth.',
  },
  {
    cardId: 'test_l1',
    name: 'Mewtwo',
    dexId: 150,
    heroClass: 'Esper',
    pokemonType: 'Psychic',
    kind: 'Minion',
    rarity: 'Legendary',
    finish: 'golden',
    cost: 9,
    attack: 8,
    health: 8,
    text: 'Spell Damage +2.',
  },
];

describe('PackOpener', () => {
  it('generates a 5-card demo pack containing both Normal and Golden Shiny cards', () => {
    const pack = generateDemoPack(0);
    expect(pack).toHaveLength(5);
    expect(pack.some((c) => c.finish === 'normal')).toBe(true);
    expect(pack.some((c) => c.finish === 'golden')).toBe(true);
    expect(pack.some((c) => c.rarity === 'Legendary')).toBe(true);
  });

  it('keeps Done disabled until all 5 cards are flipped, then calls onDone with all 5 cards', () => {
    const onDone = vi.fn();
    render(
      <PackOpener
        cards={CUSTOM_PACK}
        burstDurationMs={0}
        onDone={onDone}
      />,
    );

    const doneBtn = screen.getByTestId('pack-done-button') as HTMLButtonElement;
    expect(doneBtn.disabled).toBe(true);
    fireEvent.click(doneBtn);
    expect(onDone).not.toHaveBeenCalled();

    // Open sealed pack by clicking it
    fireEvent.click(screen.getByTestId('sealed-pack'));

    // All 5 face-down card backs appear with rarity hover aura classes
    expect(screen.getByTestId('pack-card-back-0').className).toContain('pk-aura-Common');
    expect(screen.getByTestId('pack-card-back-2').className).toContain('pk-aura-Rare');
    expect(screen.getByTestId('pack-card-back-3').className).toContain('pk-aura-Epic');
    expect(screen.getByTestId('pack-card-back-4').className).toContain('pk-aura-Legendary');

    // Flip 4 of 5 cards -> Done must remain strictly disabled
    for (let i = 0; i < 4; i++) {
      fireEvent.click(screen.getByTestId(`pack-card-back-${i}`));
      expect(screen.getByTestId(`pack-slot-${i}`).getAttribute('data-revealed')).toBe('true');
      expect(screen.getByTestId(`pack-rarity-pillar-${i}`)).toBeTruthy();
      expect(doneBtn.disabled).toBe(true);
      fireEvent.click(doneBtn);
      expect(onDone).not.toHaveBeenCalled();
    }

    // Flip 5th card -> Golden Legendary sparkle appears and Done unlocks
    fireEvent.click(screen.getByTestId('pack-card-back-4'));
    expect(screen.getByTestId('pack-slot-4').getAttribute('data-revealed')).toBe('true');
    expect(screen.getByTestId('pack-sparkle-4')).toBeTruthy();
    expect(doneBtn.disabled).toBe(false);

    fireEvent.click(doneBtn);
    expect(onDone).toHaveBeenCalledTimes(1);
    expect(onDone).toHaveBeenCalledWith(CUSTOM_PACK);
  });

  it('holds a revealed card up when it is tapped and puts it down on the next tap', () => {
    render(<PackOpener cards={CUSTOM_PACK} burstDurationMs={0} />);
    fireEvent.click(screen.getByTestId('sealed-pack'));
    fireEvent.click(screen.getByTestId('pack-card-back-0'));
    expect(screen.queryByTestId('pack-card-inspect')).toBeNull();

    const front = screen.getByTestId('pack-card-front-0');
    fireEvent.click(front.querySelector('[data-card-id]')!);
    const inspect = screen.getByTestId('pack-card-inspect');
    expect(inspect.querySelector('[data-card-id]')?.getAttribute('data-card-id')).toBe(CUSTOM_PACK[0].cardId);

    fireEvent.click(inspect);
    expect(screen.queryByTestId('pack-card-inspect')).toBeNull();
  });

  it('supports drag-and-drop onto the ornate brass pedestal and demo mode badge', () => {
    render(<PackOpener demoMode burstDurationMs={0} />);

    expect(screen.getByTestId('pack-demo-badge')).toBeTruthy();

    const pedestal = screen.getByTestId('pack-pedestal');
    fireEvent.dragOver(pedestal);
    fireEvent.drop(pedestal);

    expect(screen.getByTestId('pack-cards-grid')).toBeTruthy();
    expect(screen.getByTestId('pack-reveal-counter').textContent).toBe('0 / 5');
  });

  it('opens a Hearthstone-style stacked pack bundle in mass mode with highlights, grouping, filters, and immediate claim', () => {
    const onDone = vi.fn();
    const massCards: CardViewData[] = [
      ...CUSTOM_PACK.map((c, idx) => ({ ...c, cardId: `${c.cardId}_slot_${idx}` })),
      ...CUSTOM_PACK.map((c, idx) => ({ ...c, cardId: `${c.cardId}_slot_${idx + 5}` })),
    ];
    const pulledMeta = massCards.map((_, idx) => ({
      card_id: CUSTOM_PACK[idx % CUSTOM_PACK.length].cardId,
      is_duplicate_refund: idx === 5,
      refunded_gold: idx === 5 ? 5 : 0,
    }));

    render(
      <PackOpener
        cards={massCards}
        packCount={2}
        pulledMeta={pulledMeta}
        goldRefunded={5}
        dustEarned={30}
        burstDurationMs={0}
        onDone={onDone}
      />,
    );

    expect(screen.getByTestId('mass-pack-stack')).toBeTruthy();
    expect(screen.getByTestId('mass-pack-count-badge').textContent).toBe('×2');

    const doneBtn = screen.getByTestId('pack-done-button') as HTMLButtonElement;
    expect(doneBtn.disabled).toBe(true);

    // Drop the pack stack onto the altar
    fireEvent.drop(screen.getByTestId('pack-pedestal'));

    // Summary, highlights, and grouped full grid appear immediately
    expect(screen.getByTestId('mass-pack-results')).toBeTruthy();
    expect(screen.getByTestId('mass-summary-Legendary').textContent).toContain('2');
    expect(screen.getByTestId('mass-summary-golden').textContent).toContain('4');
    expect(screen.getByTestId('mass-summary-refund').textContent).toContain('+5 G');
    expect(screen.getByTestId('mass-summary-dust').textContent).toContain('+30');

    // First highlight is the Golden Legendary Mewtwo
    const topHighlight = screen.getByTestId('mass-highlight-0');
    expect(topHighlight.getAttribute('data-rarity')).toBe('Legendary');
    expect(topHighlight.getAttribute('data-finish')).toBe('golden');

    // Identical pulls are grouped with count=2
    const groupedCommon = screen.getByTestId('mass-card-test_c1-normal');
    expect(groupedCommon.getAttribute('data-count')).toBe('2');
    expect(groupedCommon.textContent).toContain('+5G');

    // Rarity filter narrows grid to Legendaries only
    fireEvent.click(screen.getByTestId('mass-filter-Legendary'));
    expect(screen.queryByTestId('mass-card-test_c1-normal')).toBeNull();
    expect(screen.getByTestId('mass-card-test_l1-golden')).toBeTruthy();

    // Clicking a mass card opens inspect overlay and Escape closes it
    fireEvent.click(screen.getByTestId('mass-card-test_l1-golden').querySelector('button')!);
    const inspect = screen.getByTestId('pack-card-inspect');
    expect(inspect).toBeTruthy();
    fireEvent.keyDown(inspect, { key: 'Escape' });
    expect(screen.queryByTestId('pack-card-inspect')).toBeNull();

    // Done unlocks immediately without flipping 10 individual cards
    expect(doneBtn.disabled).toBe(false);
    fireEvent.click(doneBtn);
    expect(onDone).toHaveBeenCalledTimes(1);
    expect(onDone).toHaveBeenCalledWith(massCards);
  });

  it('displays Partner companion reacting from curious to victory when a Legendary or Golden card is flipped', () => {
    render(
      <PackOpener
        cards={CUSTOM_PACK}
        burstDurationMs={0}
        partner={{ dexId: 25, shiny: true }}
      />,
    );

    expect(screen.getByTestId('pack-partner-companion').getAttribute('data-mood')).toBe('curious');

    fireEvent.click(screen.getByTestId('sealed-pack'));
    // Flip Golden Legendary Mewtwo at index 4 -> Partner shifts to victory celebration mood
    fireEvent.click(screen.getByTestId('pack-card-back-4'));
    expect(screen.getByTestId('pack-partner-companion').getAttribute('data-mood')).toBe('victory');
  });

  it('renders move artwork (never Pokemon images) for pulled Spell, Secret, and Weapon cards', () => {
    const pulledPack = [
      pulledCardToCardViewData(
        { card_id: 'fire_03', name: 'Ember', rarity: 'Common', finish: 'Normal', class: 'Fire', is_duplicate_refund: false, refunded_gold: 0 },
        0,
      ),
      pulledCardToCardViewData(
        { card_id: 'esper_07', name: 'Reflect', rarity: 'Rare', finish: 'Golden', class: 'Esper', is_duplicate_refund: false, refunded_gold: 0 },
        1,
      ),
      pulledCardToCardViewData(
        { card_id: 'steel_rock_05', name: 'Iron Blade', rarity: 'Common', finish: 'Normal', class: 'SteelRock', is_duplicate_refund: false, refunded_gold: 0 },
        2,
      ),
      pulledCardToCardViewData(
        { card_id: 'grass_01', name: 'Growth', rarity: 'Common', finish: 'Normal', class: 'Grass', is_duplicate_refund: false, refunded_gold: 0 },
        3,
      ),
      pulledCardToCardViewData(
        { card_id: 'fire_01', name: 'Charmander', rarity: 'Common', finish: 'Normal', class: 'Fire', is_duplicate_refund: false, refunded_gold: 0 },
        4,
      ),
    ];

    render(<PackOpener cards={pulledPack} burstDurationMs={0} />);
    fireEvent.click(screen.getByTestId('sealed-pack'));

    expect(screen.getByTestId('card-artwork-fire_03_slot_0').getAttribute('src')).toBe('/ui/moves/fire_03.webp');
    expect(screen.getByTestId('card-artwork-esper_07_slot_1').getAttribute('src')).toBe('/ui/moves/esper_07.webp');
    expect(screen.getByTestId('card-artwork-steel_rock_05_slot_2').getAttribute('src')).toBe('/ui/moves/steel_rock_05.webp');
    expect(screen.getByTestId('card-artwork-grass_01_slot_3').getAttribute('src')).toBe('/ui/moves/grass_01.webp');
    expect(screen.getByTestId('card-artwork-fire_01_slot_4').getAttribute('src')).toContain('/official-artwork/4.png');
  });
});
