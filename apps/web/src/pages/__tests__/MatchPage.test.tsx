import '@testing-library/jest-dom/vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { MatchAudioEngine, type AudioContextLike } from '../../audio/matchAudio';
import {
  SESSION_TOKEN_STORAGE_KEY,
  hydrateSession,
  resetAuthStore,
} from '../../state/authStore';
import { MatchClient, type ActiveMatchState, type GameAction } from '../../state/matchClient';
import { MatchPage } from '../MatchPage';

afterEach(() => {
  cleanup();
});

function createMockMatch(overrides: Partial<ActiveMatchState> = {}): ActiveMatchState {
  const base: ActiveMatchState = {
    matchId: 'm_test_19',
    mode: 'ai',
    yourPlayerId: 'P1',
    boardTheme: 'cinnabar-volcano-caldera',
    opponentNickname: 'League AI (Grass)',
    opponentClass: 'Grass',
    state: {
      viewer: 'P1',
      phase: 'Main',
      turn_number: 3,
      active_player: 'P1',
      players: [
        {
          id: 'P1',
          hero: {
            class: 'Fire',
            primary_type: 'Fire',
            hp: 28,
            max_hp: 30,
            armor: 2,
            weapon: null,
            hero_power_used: false,
            type_burst_charges: 2,
            attacks_this_turn: 0,
            frozen: false,
          },
          mana: 3,
          max_mana: 4,
          overloaded_mana: 1,
          next_turn_overload: 1,
          deck_count: 24,
          hand_count: 3,
          hand: [
            { entity_id: 101, card_id: 'fire_01', finish: 'Normal', cost: 1, owner: 'P1' },
            { entity_id: 102, card_id: 'grass_04', finish: 'Normal', cost: 2, owner: 'P1' },
            { entity_id: 103, card_id: 'fire_02', finish: 'Golden', cost: 2, owner: 'P1' },
          ],
          board: [
            {
              entity_id: 201,
              card_id: 'fire_01',
              owner: 'P1',
              finish: 'Normal',
              pokemon_type: 'Fire',
              attack: 3,
              health: 2,
              max_health: 2,
              keywords: ['Charge'],
              spell_damage: 0,
              divine_shield: false,
              stealth: false,
              frozen: false,
              silenced: false,
              summoning_sick: false,
              attacks_this_turn: 0,
              summon_seq: 1,
            },
          ],
          secrets: [],
          secret_count: 0,
          secret_markers: [],
          fatigue_counter: 0,
          cards_played_this_turn: 0,
          mulligan_done: true,
        },
        {
          id: 'P2',
          hero: {
            class: 'Grass',
            primary_type: 'Grass',
            hp: 26,
            max_hp: 30,
            armor: 0,
            weapon: null,
            hero_power_used: false,
            type_burst_charges: 2,
            attacks_this_turn: 0,
            frozen: false,
          },
          mana: 3,
          max_mana: 3,
          overloaded_mana: 0,
          next_turn_overload: 0,
          deck_count: 25,
          hand_count: 4,
          hand: [],
          board: [
            {
              entity_id: 301,
              card_id: 'grass_03',
              owner: 'P2',
              finish: 'Normal',
              pokemon_type: 'Grass',
              attack: 2,
              health: 4,
              max_health: 4,
              keywords: ['Taunt', 'DivineShield'],
              spell_damage: 0,
              divine_shield: true,
              stealth: false,
              frozen: false,
              silenced: false,
              summoning_sick: false,
              attacks_this_turn: 0,
              summon_seq: 2,
            },
          ],
          secrets: [],
          secret_count: 1,
          secret_markers: [{ owner: 'P2', hero_class: 'Grass', pokemon_type: 'Grass' }],
          fatigue_counter: 0,
          cards_played_this_turn: 0,
          mulligan_done: true,
        },
      ],
      opponent_hand_count: 4,
      opponent_deck_count: 25,
      opponent_secret_count: 1,
      pending_discover: null,
    },
    validActions: [
      {
        action: {
          Attack: {
            player: 'P1',
            attacker: { Minion: 201 },
            defender: { Minion: 301 },
            apply_type_effectiveness: false,
          },
        },
        can_apply_type_effectiveness: true,
      },
      {
        action: {
          UseHeroPower: {
            player: 'P1',
            target: null,
            apply_type_effectiveness: false,
          },
        },
        can_apply_type_effectiveness: true,
      },
      {
        action: {
          ActivateTypeGuard: {
            player: 'P1',
            target: { Minion: 201 },
          },
        },
        can_apply_type_effectiveness: false,
      },
      {
        action: { EndTurn: { player: 'P1' } },
        can_apply_type_effectiveness: false,
      },
    ],
    lastEvents: [],
    eventLog: [],
    turnRemainingMs: 60_000,
    rope: null,
    opponentDisconnected: null,
    lastTurnTimeout: null,
    ended: null,
    lastUpdatedAt: 1000,
  };

  return {
    ...base,
    ...overrides,
    state: overrides.state ? { ...base.state, ...overrides.state } : base.state,
  };
}

function createMockClient() {
  const sent: GameAction[] = [];
  const client = new MatchClient({ syncEconomy: false });
  vi.spyOn(client, 'sendAction').mockImplementation((action: GameAction) => {
    sent.push(action);
    return true;
  });
  vi.spyOn(client, 'clearEndedMatch').mockImplementation(() => {});
  return { client, sent };
}

describe('MatchPage & MatchAudioEngine (Todo 19)', () => {
  it('renders Mulligan overlay, toggles replace markers, and submits Mulligan indices', async () => {
    const { client, sent } = createMockClient();
    const match = createMockMatch();
    match.state.phase = 'Mulligan';
    match.state.players[0].mulligan_done = false;

    const silentAudio = new MatchAudioEngine({ factory: () => null });
    render(<MatchPage match={match} client={client} audio={silentAudio} />);

    expect(screen.getByTestId('mulligan-overlay')).toBeInTheDocument();
    expect(screen.getByTestId('mulligan-card-0')).toHaveAttribute('data-marked-replace', 'false');

    fireEvent.click(screen.getByTestId('mulligan-card-0'));
    fireEvent.click(screen.getByTestId('mulligan-card-2'));

    expect(screen.getByTestId('mulligan-card-0')).toHaveAttribute('data-marked-replace', 'true');
    expect(screen.getByTestId('mulligan-replace-badge-0')).toBeInTheDocument();
    expect(screen.getByTestId('mulligan-card-2')).toHaveAttribute('data-marked-replace', 'true');

    fireEvent.click(screen.getByTestId('mulligan-confirm-button'));
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toEqual({
      Mulligan: {
        player: 'P1',
        replace_indices: [0, 2],
      },
    });
  });

  it('toggles 2-charge Type Burst gauge, sends apply_type_effectiveness=true, and disables at 0 charges', () => {
    const { client, sent } = createMockClient();
    const match = createMockMatch();
    const silentAudio = new MatchAudioEngine({ factory: () => null });

    const { rerender } = render(<MatchPage match={match} client={client} audio={silentAudio} />);

    // Single shared canvas assertion
    expect(document.querySelectorAll('canvas').length).toBe(1);

    const toggle = screen.getByTestId('type-burst-toggle');
    expect(toggle).not.toBeDisabled();
    expect(toggle).toHaveAttribute('data-charges', '2');
    expect(toggle).toHaveAttribute('data-active', 'false');

    // Arm Type Burst -> shows live x2 Super Effective preview on Grass enemy MINION,
    // and NEVER shows a type multiplier badge on the typeless enemy Hero.
    fireEvent.click(toggle);
    expect(toggle).toHaveAttribute('data-active', 'true');
    expect(screen.getByTestId('damage-preview-badge')).toHaveAttribute('data-multiplier', 'x2');
    expect(screen.queryByTestId('hero-damage-preview-badge')).not.toBeInTheDocument();

    // Use Fire Hero Power with Type Burst armed -> apply_type_effectiveness: true
    fireEvent.click(screen.getByTestId('hero-power-button'));
    expect(sent).toContainEqual({
      UseHeroPower: {
        player: 'P1',
        target: null,
        apply_type_effectiveness: true,
      },
    });

    // Deplete charges to 0 -> button strictly disabled
    const depletedMatch = createMockMatch();
    depletedMatch.state.players[0].hero.type_burst_charges = 0;
    rerender(<MatchPage match={depletedMatch} client={client} audio={silentAudio} />);

    const depletedToggle = screen.getByTestId('type-burst-toggle');
    expect(depletedToggle).toBeDisabled();
    expect(depletedToggle).toHaveAttribute('data-charges', '0');
    expect(depletedToggle).toHaveAttribute('data-active', 'false');
  });

  it('activates Type Guard on a friendly minion and renders Inverse Room banner with flipped preview', () => {
    const { client, sent } = createMockClient();
    const match = createMockMatch();
    match.state.inverse_type_turns = 1;
    const silentAudio = new MatchAudioEngine({ factory: () => null });

    render(<MatchPage match={match} client={client} audio={silentAudio} />);

    // Inverse Room banner is visible and flips Fire -> Grass preview to x0.5!
    expect(screen.getByTestId('inverse-room-banner')).toBeInTheDocument();
    fireEvent.click(screen.getByTestId('type-burst-toggle'));
    expect(screen.getByTestId('damage-preview-badge')).toHaveAttribute('data-multiplier', 'x0.5');

    // Click Type Guard button -> click friendly minion 201 -> sends ActivateTypeGuard
    const guardBtn = screen.getByTestId('type-guard-toggle');
    expect(guardBtn).not.toBeDisabled();
    fireEvent.click(guardBtn);
    expect(guardBtn).toHaveAttribute('data-active', 'true');

    fireEvent.click(screen.getByTestId('minion-token-201'));
    expect(sent).toContainEqual({
      ActivateTypeGuard: {
        player: 'P1',
        target: { Minion: 201 },
      },
    });
  });

  it('renders Discover 3-card picker and dispatches ChooseDiscover on click', () => {
    const { client, sent } = createMockClient();
    const match = createMockMatch();
    match.state.pending_discover = {
      player: 'P1',
      options: ['fire_01', 'fire_02', 'fire_03'],
    };
    const silentAudio = new MatchAudioEngine({ factory: () => null });

    render(<MatchPage match={match} client={client} audio={silentAudio} />);

    expect(screen.getByTestId('discover-overlay')).toBeInTheDocument();
    expect(screen.getByTestId('discover-option-0')).toBeInTheDocument();
    expect(screen.getByTestId('discover-option-1')).toBeInTheDocument();
    expect(screen.getByTestId('discover-option-2')).toBeInTheDocument();

    fireEvent.click(screen.getByTestId('discover-option-1'));
    expect(sent).toContainEqual({
      ChooseDiscover: {
        player: 'P1',
        choice_index: 1,
      },
    });
  });

  it('renders Overload mana crystals, burning Turn Rope, and Post-Match Reward Modal', () => {
    const { client } = createMockClient();
    const match = createMockMatch({
      rope: {
        player: 'P1',
        turnNumber: 3,
        remainingMs: 12_000,
        secondsRemaining: 12,
        receivedAt: Date.now(),
      },
      ended: {
        winner: 'P1',
        reason: 'normal',
        turnsPlayed: 7,
        durationSecs: 95,
        reward: {
          eligible: true,
          anti_farm_blocked: false,
          match_gold: 30,
          quest_gold: 50,
          gold_earned: 80,
          new_gold_balance: 280,
          quest_updates: [
            {
              id: 1,
              quest_type: 'play_games',
              description: 'Play 3 matches',
              target_count: 3,
              progress: 3,
              reward_gold: 50,
              completed: true,
              claimed: true,
            },
          ],
        },
      },
    });
    const silentAudio = new MatchAudioEngine({ factory: () => null });

    render(<MatchPage match={match} client={client} audio={silentAudio} />);

    expect(screen.getByTestId('mana-overloaded-badge')).toHaveTextContent('1 Locked');
    expect(screen.getByTestId('mana-next-overload-badge')).toHaveTextContent('Next: -1');
    expect(screen.getByTestId('turn-rope-bar')).toBeInTheDocument();
    expect(screen.getByTestId('post-match-modal')).toBeInTheDocument();
    expect(screen.getByTestId('post-match-banner')).toHaveTextContent('Victory!');
    expect(screen.getByTestId('post-match-gold-earned')).toHaveTextContent('+80 G');
    expect(screen.getByTestId('post-match-gold-balance')).toHaveTextContent('280 G');
  });

  it('synthesizes WebAudio SFX when available, respects mute toggle, and gracefully no-ops without AudioContext', () => {
    // 1. Headless / missing AudioContext fallback
    const noAudio = new MatchAudioEngine({ factory: () => null });
    expect(noAudio.playCardFlip()).toBe(false);
    expect(noAudio.playSuperEffective()).toBe(false);
    expect(noAudio.playVictoryFanfare()).toBe(false);

    // 2. Mock AudioContext synthesis & mute toggle
    const startSpy = vi.fn();
    const stopSpy = vi.fn();
    const fakeCtx: AudioContextLike = {
      currentTime: 0,
      state: 'running',
      destination: {},
      createOscillator: () => ({
        type: 'sine',
        frequency: {
          setValueAtTime: vi.fn(),
          exponentialRampToValueAtTime: vi.fn(),
        },
        connect: vi.fn(),
        start: startSpy,
        stop: stopSpy,
      }),
      createGain: () => ({
        gain: {
          setValueAtTime: vi.fn(),
          linearRampToValueAtTime: vi.fn(),
          exponentialRampToValueAtTime: vi.fn(),
        },
        connect: vi.fn(),
      }),
    };

    const engine = new MatchAudioEngine({ factory: () => fakeCtx });
    expect(engine.isMuted()).toBe(false);
    expect(engine.playSuperEffective()).toBe(true);
    expect(startSpy).toHaveBeenCalled();

    startSpy.mockClear();
    expect(engine.toggleMute()).toBe(true);
    expect(engine.isMuted()).toBe(true);
    expect(engine.playAttackHit()).toBe(false);
    expect(startSpy).not.toHaveBeenCalled();

    engine.setMuted(false);
    expect(engine.playSummonThud()).toBe(true);
    expect(startSpy).toHaveBeenCalled();
  });

  it('applies equipped yourCardBack and opponentCardBack to decks and opponent hand backs', () => {
    const client = new MatchClient({ syncEconomy: false });
    const match = createMockMatch({
      yourCardBack: 'master_ball',
      opponentCardBack: 'indigo_gold',
    });

    render(
      <MatchPage
        match={match}
        client={client}
        audio={new MatchAudioEngine({ factory: () => null })}
      />,
    );

    const playerDeck = screen
      .getByTestId('player-deck-counter')
      .querySelector('.pkst-deck');
    expect(playerDeck).toHaveAttribute('data-card-back', 'master_ball');

    const oppDeck = screen
      .getByTestId('opponent-deck-counter')
      .querySelector('.pkst-deck');
    expect(oppDeck).toHaveAttribute('data-card-back', 'indigo_gold');

    const oppHandBacks = screen
      .getByTestId('opponent-hand-backs')
      .querySelectorAll('.pkst-card-back');
    expect(oppHandBacks.length).toBe(4);
    for (const back of oppHandBacks) {
      expect(back).toHaveAttribute('data-card-back', 'indigo_gold');
    }
  });

  it('renders active passives HUD chips for stacked player relics and opponent boss gimmicks', () => {
    const client = new MatchClient({ syncEconomy: false });
    const match = createMockMatch();
    match.state.players[0].active_passives = [
      { kind: 'end_of_turn_hero_heal', amount: 2 },
      { kind: 'end_of_turn_hero_heal', amount: 2 },
      { kind: 'first_card_cost_reduction', amount: 1 },
      { kind: 'golden_card_stat_bonus', attack: 1, health: 1 },
    ];
    match.state.players[1].active_passives = [
      { kind: 'permanent_inverse_room' },
      { kind: 'starting_max_hp', amount: 12 },
    ];

    render(
      <MatchPage
        match={match}
        client={client}
        audio={new MatchAudioEngine({ factory: () => null })}
      />,
    );

    const playerHud = screen.getByTestId('player-passives-hud');
    expect(playerHud.textContent).toContain('×2');
    expect(playerHud.textContent).toContain('-1');
    expect(playerHud.textContent).toContain('+1/+1');

    const oppHud = screen.getByTestId('opponent-passives-hud');
    expect(oppHud.textContent).toContain('+12');
  });

  it('cycles battle speed toggle (1x -> 2x -> 4x -> 1x) and renders Wild badge + Ultra Ball card', () => {
    window.localStorage.removeItem('pokestone_battle_speed');
    const client = new MatchClient({ syncEconomy: false });
    const match = createMockMatch({ mode: 'tower' });
    match.state.wild_entity_ids = [301];
    match.state.players[0].hand = [
      { entity_id: 901, card_id: 'tower_ultra_ball', finish: 'Normal', cost: 1, owner: 'P1' },
    ];

    render(
      <MatchPage
        match={match}
        client={client}
        audio={new MatchAudioEngine({ factory: () => null })}
      />,
    );

    expect(screen.getByTestId('wild-minion-badge')).toBeInTheDocument();

    const speedBtn = screen.getByTestId('match-speed-toggle');
    expect(speedBtn).toHaveAttribute('data-speed', '1');
    fireEvent.click(speedBtn);
    expect(speedBtn).toHaveAttribute('data-speed', '2');
    fireEvent.click(speedBtn);
    expect(speedBtn).toHaveAttribute('data-speed', '4');
    fireEvent.click(speedBtn);
    expect(speedBtn).toHaveAttribute('data-speed', '1');
  });

  it('supports zero-friction in-match Battle Tower draft, caught Pokémon badge, and 1-click next floor launch', async () => {
    resetAuthStore();
    window.localStorage.setItem(SESSION_TOKEN_STORAGE_KEY, 'tower-test-token');
    const fetchSpy = vi.spyOn(globalThis, 'fetch').mockImplementation((input) => {
      const url = String(input);
      if (url.endsWith('/api/auth/me')) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              id: 1,
              public_id: 'pub_red',
              nickname: 'Red',
              starter_class: 'fire',
              gold: 500,
              dust: 200,
              welcome_packs_remaining: 0,
              pity_counter: 0,
              created_at: 1700000000,
            }),
            { status: 200, headers: { 'Content-Type': 'application/json' } },
          ),
        );
      }
      if (url.endsWith('/api/tower/status')) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              active_run: {
                id: 77,
                hero_class: 'fire',
                status: 'awaiting_draft',
                floor: 1,
                highest_floor_cleared: 1,
                endless_mode: false,
                deck: ['fire_01', 'fire_02', 'fire_03', 'fire_04', 'fire_05', 'fire_06', 'fire_07'],
                shiny_indices: [],
                starters: ['fire_01'],
                luck_score: 3,
                luck_tier: 'B',
                rerolls_remaining: 2,
                relics: [],
                pending_draft: null,
                wins: 1,
                reward_gold: 0,
                reward_dust: 0,
                next_opponent_name: 'F2 Tower Scout Misty',
                next_opponent_class: 'water',
                next_opponent_hp: 24,
                next_opponent_theme: 'cerulean-water-stadium',
                created_at: 1700000000,
                updated_at: 1700000000,
              },
              best_floor: 1,
              total_clears: 0,
              endless_best_floor: 0,
              recent_runs: [],
              relic_catalog: [],
            }),
            { status: 200, headers: { 'Content-Type': 'application/json' } },
          ),
        );
      }
      if (url.endsWith('/api/tower/draft')) {
        return Promise.resolve(
          new Response(
            JSON.stringify({
              id: 77,
              hero_class: 'fire',
              status: 'active',
              floor: 2,
              highest_floor_cleared: 1,
              endless_mode: false,
              deck: ['fire_01', 'fire_02', 'fire_03'],
              relics: ['throat_spray'],
              wins: 1,
              reward_gold: 0,
              reward_dust: 0,
              next_opponent_name: 'F2 Tower Scout Misty',
              next_opponent_class: 'water',
              next_opponent_hp: 24,
              next_opponent_theme: 'cerulean-water-stadium',
              created_at: 1700000000,
              updated_at: 1700000000,
            }),
            { status: 200, headers: { 'Content-Type': 'application/json' } },
          ),
        );
      }
      return Promise.resolve(new Response('{}', { status: 200 }));
    });

    const client = new MatchClient({ syncEconomy: false });
    const startTowerSpy = vi.spyOn(client, 'startTowerMatch').mockReturnValue(true);

    const match = createMockMatch({
      mode: 'tower',
      ended: {
        winner: 'P1',
        reason: 'normal',
        turnsPlayed: 5,
        durationSecs: 90,
        reward: {
          eligible: true,
          anti_farm_blocked: false,
          match_gold: 30,
          quest_gold: 0,
          gold_earned: 30,
          new_gold_balance: 530,
          dust_earned: 10,
          new_dust_balance: 210,
          quest_updates: [],
        },
        metaOutcome: {
          kind: 'tower',
          run_id: 77,
          floor: 1,
          won: true,
          run_finished: false,
          reached_standard_victory: false,
          endless_mode: false,
          run_bonus_gold: 0,
          run_bonus_dust: 0,
          candy_awarded: [{ card_id: 'fire_01', name: 'Charmander', amount: 1 }],
          caught_pokemon: [
            {
              card_id: 'esper_01',
              name: 'Abra',
              shiny: true,
              added_to_collection: true,
              added_to_run_deck: true,
              candy_awarded: 12,
              refund_gold: 0,
              refund_dust: 0,
            },
          ],
          pending_draft: {
            cleared_floor: 1,
            milestone_victory_reached: false,
            card_buckets: [
              { title: 'Tempo & Evolution Pack', cards: ['fire_01', 'fire_02', 'fire_03'], tier: 'great' },
              { title: 'Heavy Power Pack', cards: ['fire_04', 'fire_05', 'fire_06'], tier: 'ultra', upgraded_by_luck: true },
              { title: 'Wild Synergy Pack', cards: ['neutral_25', 'fire_01', 'neutral_01'], tier: 'poke' },
            ],
            relic_choices: [
              { id: 'throat_spray', item_key: 'ultra_ball', name: 'Throat Spray', description: 'Your Pokémon Battlecries and Combos trigger twice!', tier: 'rogue' },
              { id: 'multi_lens', item_key: 'master_ball', name: 'Multi-Lens', description: 'The first spell you cast each turn triggers twice!', tier: 'master' },
              { id: 'leftovers', item_key: 'leftovers', name: 'Leftovers', description: 'Restore 2 Hero Health at the end of every turn.', tier: 'great' },
            ],
          },
        },
      },
    });

    try {
      await hydrateSession(fetchSpy as unknown as typeof fetch);
      render(
        <MatchPage
          match={match}
          client={client}
          audio={new MatchAudioEngine({ factory: () => null })}
        />,
      );

      expect(screen.getByTestId('post-match-caught-pokemon')).toBeInTheDocument();
      expect(screen.getByTestId('match-tower-inline-draft')).toBeInTheDocument();
      expect(screen.getByTestId('post-match-return-lobby')).toBeInTheDocument();

      fireEvent.click(screen.getByTestId('match-tower-bucket-1'));
      fireEvent.click(screen.getByTestId('match-tower-relic-1'));
      fireEvent.click(screen.getByTestId('match-tower-next-floor-button'));

      await waitFor(() => {
        expect(startTowerSpy).toHaveBeenCalledWith(77);
      });
    } finally {
      fetchSpy.mockRestore();
      resetAuthStore();
    }
  });

  it('renders main-series Pokemon HP bars on heroes with green/yellow/red thresholds, damage/heal trend, and numeric parseInt compatibility', () => {
    const { client } = createMockClient();
    const silentAudio = new MatchAudioEngine({ factory: () => null });

    const match = createMockMatch();
    // Player 28/30 (>50% -> high/green, with 2 armor), Opponent 26/30 (>50% -> high/green)
    const { rerender } = render(<MatchPage match={match} client={client} audio={silentAudio} />);

    const playerHero = screen.getByTestId('player-hero-medallion');
    const oppHero = screen.getByTestId('opponent-hero-medallion');
    expect(playerHero.querySelector('img[src="/ui/health.webp"]')).toBeNull();
    expect(oppHero.querySelector('img[src="/ui/health.webp"]')).toBeNull();

    const playerBar = screen.getByTestId('player-hero-medallion-hp-bar');
    expect(playerBar).toHaveAttribute('data-hp-zone', 'high');
    expect(playerBar).toHaveAttribute('data-trend', 'steady');
    expect(screen.getByTestId('player-hero-medallion-hp')).toHaveTextContent('28/30');
    expect(Number.parseInt(screen.getByTestId('player-hero-medallion-hp').textContent ?? '', 10)).toBe(28);
    expect(screen.getByTestId('player-hero-medallion-armor')).toHaveTextContent('2');

    const oppBar = screen.getByTestId('opponent-hero-medallion-hp-bar');
    expect(oppBar).toHaveAttribute('data-hp-zone', 'high');
    expect(screen.getByTestId('opponent-hero-medallion-hp')).toHaveTextContent('26/30');
    expect(Number.parseInt(screen.getByTestId('opponent-hero-medallion-hp').textContent ?? '', 10)).toBe(26);

    // Drop player HP to exactly 50% (15/30) -> yellow ('mid') + damage trend
    const midMatch = createMockMatch();
    midMatch.state.players[0].hero.hp = 15;
    rerender(<MatchPage match={midMatch} client={client} audio={silentAudio} />);
    expect(screen.getByTestId('player-hero-medallion-hp-bar')).toHaveAttribute('data-hp-zone', 'mid');
    expect(screen.getByTestId('player-hero-medallion-hp-bar')).toHaveAttribute('data-trend', 'damage');
    expect(screen.getByTestId('player-hero-medallion-hp')).toHaveTextContent('15/30');
    expect(screen.getByTestId('player-hero-medallion-hp-fill')).toHaveStyle({ transform: 'scaleX(0.5)' });

    // Drop player HP to 20% (6/30) -> red ('low')
    const lowMatch = createMockMatch();
    lowMatch.state.players[0].hero.hp = 6;
    rerender(<MatchPage match={lowMatch} client={client} audio={silentAudio} />);
    expect(screen.getByTestId('player-hero-medallion-hp-bar')).toHaveAttribute('data-hp-zone', 'low');
    expect(screen.getByTestId('player-hero-medallion-hp')).toHaveTextContent('6/30');

    // 1/30 keeps a minimal visible red sliver (scaleX(0.04))
    const sliverMatch = createMockMatch();
    sliverMatch.state.players[0].hero.hp = 1;
    rerender(<MatchPage match={sliverMatch} client={client} audio={silentAudio} />);
    expect(screen.getByTestId('player-hero-medallion-hp-bar')).toHaveAttribute('data-hp-zone', 'low');
    expect(screen.getByTestId('player-hero-medallion-hp-fill')).toHaveStyle({ transform: 'scaleX(0.04)' });

    // Heal back to 16/30 (>50%) -> green ('high') + heal trend
    const healedMatch = createMockMatch();
    healedMatch.state.players[0].hero.hp = 16;
    rerender(<MatchPage match={healedMatch} client={client} audio={silentAudio} />);
    expect(screen.getByTestId('player-hero-medallion-hp-bar')).toHaveAttribute('data-hp-zone', 'high');
    expect(screen.getByTestId('player-hero-medallion-hp-bar')).toHaveAttribute('data-trend', 'heal');

    // Overkill (-5/30) clamps to 0/30 and 'empty' with scaleX(0)
    const emptyMatch = createMockMatch();
    emptyMatch.state.players[0].hero.hp = -5;
    rerender(<MatchPage match={emptyMatch} client={client} audio={silentAudio} />);
    expect(screen.getByTestId('player-hero-medallion-hp-bar')).toHaveAttribute('data-hp-zone', 'empty');
    expect(screen.getByTestId('player-hero-medallion-hp')).toHaveTextContent('0/30');
    expect(screen.getByTestId('player-hero-medallion-hp-fill')).toHaveStyle({ transform: 'scaleX(0)' });
  });

  it('shows enlarged xl card preview and right-side keyword descriptions when hovering board minions, hand cards, action history, and Mulligan cards', () => {
    const { client } = createMockClient();
    const match = createMockMatch({
      eventLog: [
        {
          CardPlayed: {
            player: 'P2',
            card_id: 'esper_03', // Ice Beam (Freeze)
            cost_paid: 2,
          },
        },
      ],
    });
    match.state.players[0].board[0].type_guard = true;
    match.state.players[0].hand = [
      { entity_id: 101, card_id: 'esper_13', finish: 'Normal', cost: 6, owner: 'P1' }, // Reuniclus: Taunt + Battlecry
      { entity_id: 102, card_id: 'esper_05', finish: 'Normal', cost: 2, owner: 'P1' }, // Calm Mind: no keywords
    ];
    const silentAudio = new MatchAudioEngine({ factory: () => null });

    const { rerender } = render(<MatchPage match={match} client={client} audio={silentAudio} />);

    // 1. Hovering an enemy minion on the board renders enlarged xl CardView preview + right-side keyword tooltips
    const enemyMinion = screen.getByTestId('minion-token-301');
    fireEvent.mouseEnter(enemyMinion);
    const enemyInspector = screen.getByTestId('battle-card-inspector');
    expect(enemyInspector).toHaveAttribute('data-source', 'board');
    expect(enemyInspector).toHaveAttribute('data-side', 'right');
    expect(screen.getByTestId('inspector-card-view-grass_03')).toHaveStyle({ width: '248px', height: '362px' });
    expect(screen.getByTestId('battle-keyword-tooltip-Taunt')).toBeInTheDocument();
    expect(screen.getByTestId('battle-keyword-tooltip-DivineShield')).toBeInTheDocument();
    fireEvent.mouseLeave(enemyMinion);
    expect(screen.queryByTestId('battle-card-inspector')).not.toBeInTheDocument();

    // 2. Hovering a friendly minion with Type Guard shows enlarged xl card preview + Charge & TypeGuard tooltips
    const friendlyMinion = screen.getByTestId('minion-token-201');
    fireEvent.mouseEnter(friendlyMinion);
    expect(screen.getByTestId('battle-card-inspector')).toHaveAttribute('data-source', 'board');
    expect(screen.getByTestId('inspector-card-view-fire_01')).toHaveStyle({ width: '248px', height: '362px' });
    expect(screen.getByTestId('battle-keyword-tooltip-Charge')).toBeInTheDocument();
    expect(screen.getByTestId('battle-keyword-tooltip-TypeGuard')).toBeInTheDocument();
    fireEvent.mouseLeave(friendlyMinion);
    expect(screen.queryByTestId('battle-card-inspector')).not.toBeInTheDocument();

    // 3a. Hovering a hand card with keywords displays enlarged xl card + right-side keyword tooltips and hides resting slot
    const handCard = screen.getByTestId('card-view-esper_13');
    const handSlot = screen.getByTestId('hand-slot-hand-101');
    fireEvent.mouseEnter(handCard);
    expect(screen.getByTestId('battle-card-inspector')).toHaveAttribute('data-source', 'hand');
    expect(screen.getByTestId('battle-card-inspector')).toHaveAttribute('data-side', 'right');
    expect(screen.getByTestId('inspector-card-view-esper_13')).toHaveStyle({ width: '248px', height: '362px' });
    expect(handSlot.style.opacity).toBe('0');
    expect(screen.getByTestId('battle-keyword-tooltip-Taunt')).toBeInTheDocument();
    expect(screen.getByTestId('battle-keyword-tooltip-Battlecry')).toBeInTheDocument();
    fireEvent.mouseEnter(handCard.querySelector('[data-testid="keyword-chip-Taunt"]')!);
    expect(screen.queryByTestId('keyword-tooltip-Taunt')).not.toBeInTheDocument();
    fireEvent.mouseLeave(handCard);
    expect(screen.queryByTestId('battle-card-inspector')).not.toBeInTheDocument();
    expect(handSlot.style.opacity).toBe('1');

    // 3b. Hovering a hand card WITHOUT keywords still displays the enlarged xl card preview
    const plainHandCard = screen.getByTestId('card-view-esper_05');
    fireEvent.mouseEnter(plainHandCard);
    expect(screen.getByTestId('battle-card-inspector')).toHaveAttribute('data-source', 'hand');
    expect(screen.getByTestId('inspector-card-view-esper_05')).toHaveStyle({ width: '248px', height: '362px' });
    fireEvent.mouseLeave(plainHandCard);
    expect(screen.queryByTestId('battle-card-inspector')).not.toBeInTheDocument();

    // 4. Hovering a card tile in the Action History rail renders enlarged xl card preview + Freeze tooltip
    const historyItem = screen.getByTestId('action-history-item');
    fireEvent.mouseEnter(historyItem);
    const historyInspector = screen.getByTestId('battle-card-inspector');
    expect(historyInspector).toHaveAttribute('data-source', 'history');
    expect(screen.getByTestId('inspector-card-view-esper_03')).toHaveStyle({ width: '248px', height: '362px' });
    expect(screen.getByTestId('battle-keyword-tooltip-Freeze')).toBeInTheDocument();
    fireEvent.mouseLeave(historyItem);
    expect(screen.queryByTestId('battle-card-inspector')).not.toBeInTheDocument();

    // 5. Hovering a card during Mulligan displays its keyword tooltips
    const mulliganMatch = createMockMatch();
    mulliganMatch.state.phase = 'Mulligan';
    mulliganMatch.state.players[0].mulligan_done = false;
    mulliganMatch.state.players[0].hand = [
      { entity_id: 101, card_id: 'esper_13', finish: 'Normal', cost: 6, owner: 'P1' },
    ];
    rerender(<MatchPage match={mulliganMatch} client={client} audio={silentAudio} />);
    const mulliganCard = screen.getByTestId('mulligan-card-0');
    fireEvent.mouseEnter(mulliganCard);
    expect(screen.getByTestId('battle-card-inspector')).toHaveAttribute('data-source', 'overlay');
    expect(screen.getByTestId('battle-keyword-tooltip-Taunt')).toBeInTheDocument();
    expect(screen.getByTestId('battle-keyword-tooltip-Battlecry')).toBeInTheDocument();
    fireEvent.mouseLeave(mulliganCard);
    expect(screen.queryByTestId('battle-card-inspector')).not.toBeInTheDocument();
  });
});
