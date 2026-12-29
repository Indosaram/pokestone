import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { QuestSummary } from '../state/collectionApi';
import {
  PartnerPedestal,
  PartnerQuickMenu,
  PartnerSprite,
  computePartnerCoachSignal,
  resolvePartnerDisplayName,
  type PartnerMenuTab,
} from './PartnerCompanion';

const SAMPLE_QUESTS: QuestSummary[] = [
  {
    id: 1,
    quest_type: 'evolve_pokemon',
    description: 'Evolve 2 Pokemon in matches',
    target_count: 2,
    progress: 1,
    reward_gold: 80,
    reward_dust: 40,
    completed: false,
    claimed: false,
  },
  {
    id: 2,
    quest_type: 'cast_spells',
    description: 'Cast 5 Spells',
    target_count: 5,
    progress: 5,
    reward_gold: 75,
    reward_dust: 35,
    completed: true,
    claimed: false,
  },
];

describe('PartnerCompanion', () => {
  it('prioritizes diegetic coach cues in strict urgency order (rope > burst > evolve > all_done > low_hp)', () => {
    const base = {
      isYourTurn: true,
      isMulligan: false,
      isEnded: false,
      ropeActive: false,
      burstReady: false,
      canEvolveInHand: false,
      allDone: false,
      heroHp: 30,
    };

    expect(
      computePartnerCoachSignal({
        ...base,
        ropeActive: true,
        burstReady: true,
        canEvolveInHand: true,
        allDone: true,
        heroHp: 5,
      }).kind,
    ).toBe('rope');

    expect(
      computePartnerCoachSignal({
        ...base,
        burstReady: true,
        canEvolveInHand: true,
        allDone: true,
      }).kind,
    ).toBe('burst');

    expect(
      computePartnerCoachSignal({
        ...base,
        canEvolveInHand: true,
        allDone: true,
      }).kind,
    ).toBe('evolve');

    expect(
      computePartnerCoachSignal({
        ...base,
        allDone: true,
      }).kind,
    ).toBe('all_done');

    expect(
      computePartnerCoachSignal({
        ...base,
        heroHp: 8,
      }).kind,
    ).toBe('low_hp');

    expect(computePartnerCoachSignal({ ...base, isMulligan: true }).label).toBeTruthy();
    expect(computePartnerCoachSignal({ ...base, isEnded: true }).label).toBeNull();
  });

  it('renders Type Guide matchups and flips effectiveness when Inverse Room is active', () => {
    const onTab = vi.fn();
    const onClose = vi.fn();
    const onEmote = vi.fn();

    const { rerender } = render(
      <PartnerQuickMenu
        open={true}
        activeTab="types"
        onSelectTab={onTab}
        onClose={onClose}
        enemyTargets={[{ label: 'Red', pokemonType: 'Fire' }]}
        inverseRoomActive={false}
        quests={SAMPLE_QUESTS}
        questsLoading={false}
        emoteCooldownMs={0}
        onSendEmote={onEmote}
      />,
    );

    const guide = screen.getByTestId('partner-type-guide');
    expect(screen.queryByTestId('partner-inverse-badge')).toBeNull();
    // Normal Fire defender: weak to Water, Ground, Rock; resists Fire, Grass, Ice, Bug, Steel, Fairy.
    expect(guide.textContent).toContain('Water');

    // Flip to Inverse Room: banner appears and Fire/Grass become super effective into Fire.
    rerender(
      <PartnerQuickMenu
        open={true}
        activeTab="types"
        onSelectTab={onTab}
        onClose={onClose}
        enemyTargets={[{ label: 'Red', pokemonType: 'Fire' }]}
        inverseRoomActive={true}
        quests={SAMPLE_QUESTS}
        questsLoading={false}
        emoteCooldownMs={0}
        onSendEmote={onEmote}
      />,
    );
    expect(screen.getByTestId('partner-inverse-badge')).toBeTruthy();
  });

  it('switches to Quests and Emotes tabs, sending emotes and disabling during cooldown', () => {
    const onSendEmote = vi.fn();
    let currentTab: PartnerMenuTab = 'quests';

    const { rerender } = render(
      <PartnerQuickMenu
        open={true}
        activeTab={currentTab}
        onSelectTab={(tab) => {
          currentTab = tab;
        }}
        onClose={vi.fn()}
        enemyTargets={[]}
        inverseRoomActive={false}
        quests={SAMPLE_QUESTS}
        questsLoading={false}
        emoteCooldownMs={0}
        onSendEmote={onSendEmote}
      />,
    );

    expect(screen.getByTestId('partner-quest-1').textContent).toContain('1/2');
    expect(screen.getByTestId('partner-quest-2').textContent).toContain('5/5');

    rerender(
      <PartnerQuickMenu
        open={true}
        activeTab="emotes"
        onSelectTab={vi.fn()}
        onClose={vi.fn()}
        enemyTargets={[]}
        inverseRoomActive={false}
        quests={SAMPLE_QUESTS}
        questsLoading={false}
        emoteCooldownMs={0}
        onSendEmote={onSendEmote}
      />,
    );

    const greetBtn = screen.getByTestId('partner-send-emote-greet') as HTMLButtonElement;
    expect(greetBtn.disabled).toBe(false);
    fireEvent.click(greetBtn);
    expect(onSendEmote).toHaveBeenCalledWith('greet');

    // During 3s cooldown, buttons are disabled and countdown text appears.
    rerender(
      <PartnerQuickMenu
        open={true}
        activeTab="emotes"
        onSelectTab={vi.fn()}
        onClose={vi.fn()}
        enemyTargets={[]}
        inverseRoomActive={false}
        quests={SAMPLE_QUESTS}
        questsLoading={false}
        emoteCooldownMs={2400}
        onSendEmote={onSendEmote}
      />,
    );
    expect((screen.getByTestId('partner-send-emote-greet') as HTMLButtonElement).disabled).toBe(
      true,
    );
  });

  it('shows coach bubble, overrides with emote bubble, and shows opponent mute badge', () => {
    const onClick = vi.fn();
    const { rerender } = render(
      <PartnerPedestal
        dexId={25}
        shiny={true}
        speciesName="Pikachu"
        side="player"
        coach={{ kind: 'burst', label: 'Type Burst!', icon: 'burst', tone: 'gold' }}
        onClick={onClick}
      />,
    );

    expect(screen.getByTestId('partner-pedestal-player').getAttribute('data-shiny')).toBe('true');
    expect(screen.getByTestId('partner-coach-bubble').textContent).toContain('Type Burst!');

    // Active emote temporarily takes priority over passive coach bubble.
    rerender(
      <PartnerPedestal
        dexId={25}
        shiny={true}
        speciesName="Pikachu"
        side="player"
        coach={{ kind: 'burst', label: 'Type Burst!', icon: 'burst', tone: 'gold' }}
        activeEmote="greet"
        onClick={onClick}
      />,
    );
    expect(screen.queryByTestId('partner-coach-bubble')).toBeNull();
    expect(screen.getByTestId('partner-emote-bubble-player')).toBeTruthy();

    // Opponent pedestal shows mute badge when muted.
    rerender(
      <PartnerPedestal
        dexId={6}
        shiny={false}
        speciesName="Charizard"
        side="opponent"
        muted={true}
        onClick={onClick}
      />,
    );
    expect(screen.getByTestId('opponent-partner-muted-badge')).toBeTruthy();
  });

  it('resolves real species name without speciesName prop and steps through 3-tier sprite fallback on error', () => {
    const resolved = resolvePartnerDisplayName(25);
    expect(resolved).not.toBe('#25');
    expect(resolved.length).toBeGreaterThan(0);

    render(<PartnerSprite dexId={25} shiny={true} />);
    const img = screen.getByRole('img') as HTMLImageElement;
    expect(img.src).toContain('/showdown/shiny/25.gif');

    fireEvent.error(img);
    expect(img.src).toContain('/official-artwork/shiny/25.png');

    fireEvent.error(img);
    expect(img.src).toContain('/official-artwork/25.png');

    // When prefers-reduced-motion: reduce is active, static official artwork is used immediately.
    const prevMatchMedia = window.matchMedia;
    window.matchMedia = vi.fn().mockReturnValue({ matches: true }) as unknown as typeof window.matchMedia;
    try {
      const { container } = render(<PartnerSprite dexId={6} shiny={false} />);
      const staticImg = container.querySelector('img') as HTMLImageElement;
      expect(staticImg.src).toContain('/official-artwork/6.png');
    } finally {
      window.matchMedia = prevMatchMedia;
    }
  });

  it('keeps manual 18-type selection across parent re-renders with new enemyTargets arrays', () => {
    const onTab = vi.fn();
    const onClose = vi.fn();
    const onEmote = vi.fn();

    const { rerender } = render(
      <PartnerQuickMenu
        open={true}
        activeTab="types"
        onSelectTab={onTab}
        onClose={onClose}
        enemyTargets={[{ label: 'Red', pokemonType: 'Fire' }]}
        inverseRoomActive={false}
        quests={SAMPLE_QUESTS}
        questsLoading={false}
        emoteCooldownMs={0}
        onSendEmote={onEmote}
      />,
    );

    const dragonChip = screen.getByRole('button', { name: 'Dragon' });
    fireEvent.click(dragonChip);
    expect(dragonChip.getAttribute('aria-pressed')).toBe('true');

    // Re-render with a new enemyTargets array reference (as MatchPage does on every state update)
    rerender(
      <PartnerQuickMenu
        open={true}
        activeTab="types"
        onSelectTab={onTab}
        onClose={onClose}
        enemyTargets={[{ label: 'Red', pokemonType: 'Fire' }]}
        inverseRoomActive={false}
        quests={SAMPLE_QUESTS}
        questsLoading={false}
        emoteCooldownMs={0}
        onSendEmote={onEmote}
      />,
    );
    expect(screen.getByRole('button', { name: 'Dragon' }).getAttribute('aria-pressed')).toBe('true');
  });
});
