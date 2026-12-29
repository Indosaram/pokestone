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
import { TableDirector } from '../matchDirector';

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

  it('supports drag-to-target with TargetingArrow for targeted Hero Power (Esper Psybeam)', () => {
    const dispatchPointer = (
      target: Window | Element,
      type: 'pointerdown' | 'pointermove' | 'pointerup',
      coords: { clientX: number; clientY: number; button?: number },
    ) => {
      fireEvent(
        target,
        new MouseEvent(type, {
          bubbles: true,
          cancelable: true,
          button: coords.button ?? 0,
          clientX: coords.clientX,
          clientY: coords.clientY,
        }),
      );
    };

    const { client, sent } = createMockClient();
    const match = createMockMatch();
    match.state.players[0].hero.class = 'Esper';
    match.state.players[0].hero.primary_type = 'Psychic';
    match.state.players[1].board[0].pokemon_type = 'Poison';
    match.validActions = [
      {
        action: {
          UseHeroPower: {
            player: 'P1',
            target: { Minion: 301 },
            apply_type_effectiveness: false,
          },
        },
        can_apply_type_effectiveness: true,
      },
      {
        action: {
          UseHeroPower: {
            player: 'P1',
            target: { Hero: 'P2' },
            apply_type_effectiveness: false,
          },
        },
        can_apply_type_effectiveness: false,
      },
      {
        action: { EndTurn: { player: 'P1' } },
        can_apply_type_effectiveness: false,
      },
    ];
    const silentAudio = new MatchAudioEngine({ factory: () => null });

    render(<MatchPage match={match} client={client} audio={silentAudio} />);

    const heroPowerBtn = screen.getByTestId('hero-power-button');
    const enemyMinion = screen.getByTestId('minion-token-301');

    const makeRect = (left: number, top: number, width: number, height: number): DOMRect =>
      ({
        left,
        top,
        width,
        height,
        right: left + width,
        bottom: top + height,
        x: left,
        y: top,
        toJSON: () => ({}),
      }) as DOMRect;

    vi.spyOn(heroPowerBtn, 'getBoundingClientRect').mockReturnValue(makeRect(700, 500, 82, 82));
    vi.spyOn(enemyMinion.parentElement!, 'getBoundingClientRect').mockReturnValue(
      makeRect(500, 220, 112, 138),
    );

    // Drag to empty space cancels without dispatching
    dispatchPointer(heroPowerBtn, 'pointerdown', { button: 0, clientX: 741, clientY: 541 });
    dispatchPointer(window, 'pointermove', { clientX: 600, clientY: 400 });
    expect(screen.getByTestId('targeting-arrow-overlay')).toHaveAttribute('data-mode', 'attack');
    dispatchPointer(window, 'pointerup', { clientX: 200, clientY: 200 });
    expect(screen.queryByTestId('targeting-arrow-overlay')).not.toBeInTheDocument();
    expect(sent).toHaveLength(0);

    // Drag away and back onto Hero Power button cancels cleanly and suppresses trailing click
    dispatchPointer(heroPowerBtn, 'pointerdown', { button: 0, clientX: 741, clientY: 541 });
    dispatchPointer(window, 'pointermove', { clientX: 600, clientY: 400 });
    dispatchPointer(heroPowerBtn, 'pointerup', { clientX: 741, clientY: 541 });
    fireEvent.click(heroPowerBtn);
    dispatchPointer(window, 'pointermove', { clientX: 600, clientY: 400 });
    expect(screen.queryByTestId('targeting-arrow-overlay')).not.toBeInTheDocument();

    // Arm Type Burst and drag directly from Hero Power onto enemy Poison minion
    fireEvent.click(screen.getByTestId('type-burst-toggle'));
    dispatchPointer(heroPowerBtn, 'pointerdown', { button: 0, clientX: 741, clientY: 541 });
    dispatchPointer(window, 'pointermove', { clientX: 556, clientY: 289 });

    expect(screen.getByTestId('targeting-arrow-overlay')).toHaveAttribute('data-type-burst', 'true');
    expect(screen.getByTestId('targeting-arrow-overlay')).toHaveAttribute('data-locked', 'true');
    expect(screen.getByTestId('targeting-arrow-preview')).toHaveTextContent('x2');

    // Right-click mid-drag cancels immediately like Hearthstone
    dispatchPointer(window, 'pointerdown', { button: 2, clientX: 556, clientY: 289 });
    expect(screen.queryByTestId('targeting-arrow-overlay')).not.toBeInTheDocument();
    dispatchPointer(window, 'pointerup', { clientX: 556, clientY: 289 });
    expect(sent).toHaveLength(0);

    // Drag again and release cleanly onto enemy Poison minion
    dispatchPointer(heroPowerBtn, 'pointerdown', { button: 0, clientX: 741, clientY: 541 });
    dispatchPointer(window, 'pointermove', { clientX: 556, clientY: 289 });
    dispatchPointer(window, 'pointerup', { clientX: 556, clientY: 289 });
    expect(screen.queryByTestId('targeting-arrow-overlay')).not.toBeInTheDocument();
    expect(sent).toContainEqual({
      UseHeroPower: {
        player: 'P1',
        target: { Minion: 301 },
        apply_type_effectiveness: true,
      },
    });
  });

  it('shows immediate Hearthstone reticle on click for targeted Hero Power and cancels on Escape, right-click, or empty board click', () => {
    const dispatchPointerMove = (clientX: number, clientY: number) => {
      fireEvent(
        window,
        new MouseEvent('pointermove', {
          bubbles: true,
          cancelable: true,
          clientX,
          clientY,
        }),
      );
    };

    const { client, sent } = createMockClient();
    const match = createMockMatch();
    match.state.players[0].hero.class = 'Fairy';
    match.state.players[0].hero.primary_type = 'Fairy';
    match.validActions = [
      {
        action: {
          UseHeroPower: {
            player: 'P1',
            target: { Hero: 'P1' },
            apply_type_effectiveness: false,
          },
        },
        can_apply_type_effectiveness: false,
      },
      {
        action: {
          UseHeroPower: {
            player: 'P1',
            target: { Minion: 201 },
            apply_type_effectiveness: false,
          },
        },
        can_apply_type_effectiveness: false,
      },
      {
        action: { EndTurn: { player: 'P1' } },
        can_apply_type_effectiveness: false,
      },
    ];
    const silentAudio = new MatchAudioEngine({ factory: () => null });

    render(<MatchPage match={match} client={client} audio={silentAudio} />);

    const heroPowerBtn = screen.getByTestId('hero-power-button');
    vi.spyOn(heroPowerBtn, 'getBoundingClientRect').mockReturnValue({
      left: 700,
      top: 500,
      width: 82,
      height: 82,
      right: 782,
      bottom: 582,
      x: 700,
      y: 500,
      toJSON: () => ({}),
    } as DOMRect);

    // Click Hero Power -> Hearthstone reticle appears immediately even before moving mouse
    fireEvent.click(heroPowerBtn);
    expect(screen.getByTestId('targeting-arrow-overlay')).toHaveAttribute('data-mode', 'play');
    expect(screen.getByTestId('active-match-stage')).toHaveAttribute('data-targeting', 'true');

    // Move pointer -> green curved arrow shaft stretches cleanly from coin to cursor
    dispatchPointerMove(600, 420);
    const arrow = screen.getByTestId('targeting-arrow-overlay');
    expect(arrow.querySelector('path')?.getAttribute('d')).not.toContain('NaN');

    // Left-click empty board cancels targeting like Hearthstone
    fireEvent.click(screen.getByTestId('player-board-row'));
    expect(screen.queryByTestId('targeting-arrow-overlay')).not.toBeInTheDocument();

    // Escape cancels targeting
    fireEvent.click(heroPowerBtn);
    expect(screen.getByTestId('targeting-arrow-overlay')).toBeInTheDocument();
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByTestId('targeting-arrow-overlay')).not.toBeInTheDocument();

    // Right-click cancels targeting
    fireEvent.click(heroPowerBtn);
    expect(screen.getByTestId('targeting-arrow-overlay')).toBeInTheDocument();
    fireEvent.contextMenu(window);
    expect(screen.queryByTestId('targeting-arrow-overlay')).not.toBeInTheDocument();

    // Click Hero Power again and click friendly hero -> dispatches UseHeroPower on self
    fireEvent.click(heroPowerBtn);
    dispatchPointerMove(640, 540);
    expect(screen.getByTestId('targeting-arrow-overlay')).toBeInTheDocument();
    fireEvent.click(screen.getByTestId('player-hero-medallion'));

    expect(screen.queryByTestId('targeting-arrow-overlay')).not.toBeInTheDocument();
    expect(sent).toContainEqual({
      UseHeroPower: {
        player: 'P1',
        target: { Hero: 'P1' },
        apply_type_effectiveness: false,
      },
    });
  });

  it('supports unified Hearthstone click-to-aim and drag-to-target for minions, weapon hero, and targeted hand cards', () => {
    const dispatchPointer = (
      target: Window | Element,
      type: 'pointerdown' | 'pointermove' | 'pointerup',
      coords: { clientX: number; clientY: number; button?: number },
    ) => {
      fireEvent(
        target,
        new MouseEvent(type, {
          bubbles: true,
          cancelable: true,
          button: coords.button ?? 0,
          clientX: coords.clientX,
          clientY: coords.clientY,
        }),
      );
    };
    const makeRect = (left: number, top: number, width: number, height: number): DOMRect =>
      ({
        left,
        top,
        width,
        height,
        right: left + width,
        bottom: top + height,
        x: left,
        y: top,
        toJSON: () => ({}),
      }) as DOMRect;

    const { client, sent } = createMockClient();
    const match = createMockMatch();
    match.state.players[0].hero.weapon = {
      entity_id: 401,
      card_id: 'dark_poison_01',
      pokemon_type: 'Dark',
      attack: 2,
      durability: 2,
      keywords: [],
    };
    match.validActions = [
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
          Attack: {
            player: 'P1',
            attacker: { Hero: 'P1' },
            defender: { Minion: 301 },
            apply_type_effectiveness: false,
          },
        },
        can_apply_type_effectiveness: true,
      },
      {
        action: {
          PlayCard: {
            player: 'P1',
            hand_index: 2,
            target: { Minion: 301 },
            position: null,
            choose_one_index: null,
            apply_type_effectiveness: false,
          },
        },
        can_apply_type_effectiveness: true,
      },
      {
        action: { EndTurn: { player: 'P1' } },
        can_apply_type_effectiveness: false,
      },
    ];
    const silentAudio = new MatchAudioEngine({ factory: () => null });

    render(<MatchPage match={match} client={client} audio={silentAudio} />);

    const friendlyMinion = screen.getByTestId('minion-token-201');
    const enemyMinion = screen.getByTestId('minion-token-301');
    const playerHero = screen.getByTestId('player-hero-medallion');
    const handCardSlot = screen.getByTestId('hand-slot-hand-103');
    const handCard = handCardSlot.firstElementChild as HTMLElement;

    vi.spyOn(friendlyMinion.parentElement!, 'getBoundingClientRect').mockReturnValue(
      makeRect(450, 380, 112, 138),
    );
    vi.spyOn(enemyMinion.parentElement!, 'getBoundingClientRect').mockReturnValue(
      makeRect(500, 220, 112, 138),
    );
    vi.spyOn(playerHero, 'getBoundingClientRect').mockReturnValue(makeRect(580, 492, 108, 116));
    vi.spyOn(handCardSlot, 'getBoundingClientRect').mockReturnValue(makeRect(640, 620, 110, 150));
    vi.spyOn(handCard, 'getBoundingClientRect').mockReturnValue(makeRect(640, 620, 110, 150));

    // 1. Friendly minion click-to-aim shows red targeting arrow, cancels on empty board click
    fireEvent.click(friendlyMinion);
    expect(screen.getByTestId('targeting-arrow-overlay')).toHaveAttribute('data-mode', 'attack');
    fireEvent.click(screen.getByTestId('active-match-stage'));
    expect(screen.queryByTestId('targeting-arrow-overlay')).not.toBeInTheDocument();

    // 2. Player hero weapon drag-to-attack dispatches Attack on enemy minion
    dispatchPointer(playerHero, 'pointerdown', { button: 0, clientX: 634, clientY: 550 });
    dispatchPointer(window, 'pointermove', { clientX: 556, clientY: 289 });
    expect(screen.getByTestId('targeting-arrow-overlay')).toHaveAttribute('data-mode', 'attack');
    dispatchPointer(window, 'pointerup', { clientX: 556, clientY: 289 });
    expect(screen.queryByTestId('targeting-arrow-overlay')).not.toBeInTheDocument();
    expect(sent).toContainEqual({
      Attack: {
        player: 'P1',
        attacker: { Hero: 'P1' },
        defender: { Minion: 301 },
        apply_type_effectiveness: false,
      },
    });

    // 3. Targeted hand card drag dropped on empty space cancels cleanly (returns to hand)
    dispatchPointer(handCard, 'pointerdown', { button: 0, clientX: 695, clientY: 695 });
    dispatchPointer(window, 'pointermove', { clientX: 300, clientY: 300 });
    expect(screen.getByTestId('targeting-arrow-overlay')).toHaveAttribute('data-mode', 'play');
    dispatchPointer(window, 'pointerup', { clientX: 300, clientY: 300 });
    expect(screen.queryByTestId('targeting-arrow-overlay')).not.toBeInTheDocument();

    // 4. Targeted hand card click-to-aim shows arrow immediately and casts on target click
    fireEvent.click(handCard);
    expect(screen.getByTestId('targeting-arrow-overlay')).toHaveAttribute('data-mode', 'play');
    fireEvent.click(enemyMinion);
    expect(screen.queryByTestId('targeting-arrow-overlay')).not.toBeInTheDocument();
    expect(sent).toContainEqual({
      PlayCard: {
        player: 'P1',
        hand_index: 2,
        target: { Minion: 301 },
        position: null,
        choose_one_index: null,
        apply_type_effectiveness: false,
      },
    });
  });

  it('prevents native context menu after right-click cancel, hits locked 12px click margin, hides inspector while aiming, and cancels instead of misfiring Hero Power', () => {
    const dispatchPointer = (
      target: Window | Element,
      type: 'pointerdown' | 'pointermove' | 'pointerup',
      coords: { clientX: number; clientY: number; button?: number },
    ) => {
      fireEvent(
        target,
        new MouseEvent(type, {
          bubbles: true,
          cancelable: true,
          button: coords.button ?? 0,
          clientX: coords.clientX,
          clientY: coords.clientY,
        }),
      );
    };
    const makeRect = (left: number, top: number, width: number, height: number): DOMRect =>
      ({
        left,
        top,
        width,
        height,
        right: left + width,
        bottom: top + height,
        x: left,
        y: top,
        toJSON: () => ({}),
      }) as DOMRect;

    const { client, sent } = createMockClient();
    const match = createMockMatch(); // Fire untargeted Hero Power + Attack minion 201 -> 301
    const silentAudio = new MatchAudioEngine({ factory: () => null });
    const clickSoundSpy = vi.spyOn(silentAudio, 'playUiClick');

    render(<MatchPage match={match} client={client} audio={silentAudio} />);

    const friendlyMinion = screen.getByTestId('minion-token-201');
    const enemyMinion = screen.getByTestId('minion-token-301');
    const heroPowerBtn = screen.getByTestId('hero-power-button');

    vi.spyOn(friendlyMinion.parentElement!, 'getBoundingClientRect').mockReturnValue(
      makeRect(450, 380, 112, 138),
    );
    vi.spyOn(enemyMinion.parentElement!, 'getBoundingClientRect').mockReturnValue(
      makeRect(500, 220, 112, 138),
    );

    // 1. Click friendly minion -> aiming arrow active; hovering enemy minion hides card inspector
    fireEvent.click(friendlyMinion);
    dispatchPointer(window, 'pointermove', { clientX: 556, clientY: 289 });
    expect(screen.getByTestId('targeting-arrow-overlay')).toHaveAttribute('data-locked', 'true');
    expect(screen.queryByTestId('battle-card-inspector')).not.toBeInTheDocument();

    // 2. Clicking Fire Hero Power while aiming cancels aim instead of accidentally spending 2 mana
    fireEvent.click(heroPowerBtn);
    expect(screen.queryByTestId('targeting-arrow-overlay')).not.toBeInTheDocument();
    expect(sent).toHaveLength(0);

    // 3. Right-click pointerdown cancels once AND suppresses subsequent Windows/trackpad contextmenu
    clickSoundSpy.mockClear();
    fireEvent.click(friendlyMinion);
    expect(screen.getByTestId('targeting-arrow-overlay')).toBeInTheDocument();
    dispatchPointer(window, 'pointerdown', { button: 2, clientX: 400, clientY: 300 });
    expect(screen.queryByTestId('targeting-arrow-overlay')).not.toBeInTheDocument();
    const ctxEvent = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
    window.dispatchEvent(ctxEvent);
    expect(ctxEvent.defaultPrevented).toBe(true);
    expect(clickSoundSpy).toHaveBeenCalledTimes(1);

    // 4. Clicking inside the 12px visual lock-on margin fires Attack instead of cancelling
    fireEvent.click(friendlyMinion);
    dispatchPointer(window, 'pointermove', { clientX: 494, clientY: 289 });
    expect(screen.getByTestId('targeting-arrow-overlay')).toHaveAttribute('data-locked', 'true');
    fireEvent(
      screen.getByTestId('active-match-stage'),
      new MouseEvent('click', { bubbles: true, cancelable: true, clientX: 494, clientY: 289 }),
    );
    expect(screen.queryByTestId('targeting-arrow-overlay')).not.toBeInTheDocument();
    expect(sent).toContainEqual({
      Attack: {
        player: 'P1',
        attacker: { Minion: 201 },
        defender: { Minion: 301 },
        apply_type_effectiveness: false,
      },
    });
  });

  it('rolls the Poké Ball energy rail from left to right across calm/warn/urgent phases and finishes at 0s', () => {
    const { client } = createMockClient();
    const silentAudio = new MatchAudioEngine({ factory: () => null });
    const now = Date.now();

    const calmMatch = createMockMatch({
      rope: {
        player: 'P1',
        turnNumber: 3,
        remainingMs: 14_000,
        secondsRemaining: 14,
        receivedAt: now,
      },
    });
    const { rerender } = render(
      <MatchPage match={calmMatch} client={client} audio={silentAudio} />,
    );
    expect(screen.getByTestId('turn-rope-bar')).toHaveAttribute('data-phase', 'calm');
    expect(screen.getByTestId('turn-rope-bar')).toHaveAttribute('data-urgent', 'false');

    const warnMatch = createMockMatch({
      rope: {
        player: 'P1',
        turnNumber: 3,
        remainingMs: 8_000,
        secondsRemaining: 8,
        receivedAt: now,
      },
    });
    rerender(<MatchPage match={warnMatch} client={client} audio={silentAudio} />);
    expect(screen.getByTestId('turn-rope-bar')).toHaveAttribute('data-phase', 'warn');

    const urgentMatch = createMockMatch({
      rope: {
        player: 'P1',
        turnNumber: 3,
        remainingMs: 3_000,
        secondsRemaining: 3,
        receivedAt: now,
      },
    });
    rerender(<MatchPage match={urgentMatch} client={client} audio={silentAudio} />);

    const bar = screen.getByTestId('turn-rope-bar');
    expect(bar).toHaveAttribute('data-phase', 'urgent');
    expect(bar).toHaveAttribute('data-urgent', 'true');
    expect(bar).toHaveAttribute('data-extinguished', 'false');
    expect(bar).toHaveTextContent('3');

    const clip = bar.querySelector('.pkst-rope__clip') as HTMLElement | null;
    const energy = bar.querySelector('.pkst-rope__energy') as HTMLElement | null;
    const ballAnchor = bar.querySelector('.pkst-rope-ball-anchor') as HTMLElement | null;
    const rotor = bar.querySelector('.pkst-rope-ball__rotor') as HTMLElement | null;
    expect(clip?.style.transform).toContain('translate3d(');
    expect(energy?.style.transform).toContain('translate3d(-');
    expect(ballAnchor?.style.transform).toBe(clip?.style.transform);
    expect(rotor?.style.transform).toContain('rotate(');

    const expiredMatch = createMockMatch({
      rope: {
        player: 'P1',
        turnNumber: 3,
        remainingMs: 0,
        secondsRemaining: 0,
        receivedAt: now - 15_000,
      },
    });
    rerender(<MatchPage match={expiredMatch} client={client} audio={silentAudio} />);
    expect(screen.getByTestId('turn-rope-bar')).toHaveAttribute('data-extinguished', 'true');
    expect(screen.getByTestId('turn-rope-bar')).toHaveAttribute('data-urgent', 'false');
  });

  it('aggregates board + passive Spell Damage, boosts hand spell text, renders minion aura, and computes accurate Type Burst preview', () => {
    const { client } = createMockClient();
    const match = createMockMatch();
    match.state.players[0].active_passives = [{ kind: 'passive_spell_damage', amount: 2 }];
    match.state.players[0].hand = [
      { entity_id: 501, card_id: 'fire_03', finish: 'Normal', cost: 1, owner: 'P1' }, // Ember: base 3 Fire
      { entity_id: 502, card_id: 'esper_05', finish: 'Normal', cost: 2, owner: 'P1' }, // Calm Mind: non-damaging
    ];
    match.state.players[0].board = [
      {
        entity_id: 201,
        card_id: 'esper_02', // Kadabra: Spell Damage +1
        owner: 'P1',
        finish: 'Normal',
        pokemon_type: 'Psychic',
        attack: 3,
        health: 3,
        max_health: 3,
        keywords: ['SpellDamage'],
        spell_damage: 1,
        divine_shield: false,
        stealth: false,
        frozen: false,
        silenced: false,
        summoning_sick: false,
        attacks_this_turn: 0,
        summon_seq: 1,
      },
      {
        entity_id: 202,
        card_id: 'esper_11', // Silenced Alakazam must NOT contribute Spell Damage
        owner: 'P1',
        finish: 'Normal',
        pokemon_type: 'Psychic',
        attack: 5,
        health: 6,
        max_health: 6,
        keywords: [],
        spell_damage: 2,
        divine_shield: false,
        stealth: false,
        frozen: false,
        silenced: true,
        summoning_sick: false,
        attacks_this_turn: 0,
        summon_seq: 2,
      },
    ];
    match.validActions = [
      {
        action: {
          PlayCard: {
            player: 'P1',
            hand_index: 0,
            target: { Minion: 301 },
            position: null,
            choose_one_index: null,
            apply_type_effectiveness: false,
          },
        },
        can_apply_type_effectiveness: true,
      },
      {
        action: { EndTurn: { player: 'P1' } },
        can_apply_type_effectiveness: false,
      },
    ];

    render(
      <MatchPage
        match={match}
        client={client}
        audio={new MatchAudioEngine({ factory: () => null })}
      />,
    );

    // Total Spell Damage = +1 (Kadabra) + +2 (Passive) = +3 (silenced Alakazam excluded)
    const sdBadge = screen.getByTestId('player-spell-damage-badge');
    expect(sdBadge.textContent).toContain('+3');

    // Kadabra board token shows aura & +1 emblem; silenced Alakazam shows neither
    const kadabra = screen.getByTestId('minion-token-201');
    expect(kadabra).toHaveAttribute('data-spell-damage', '1');
    expect(kadabra.querySelector('[data-testid="spell-damage-aura"]')).toBeTruthy();
    expect(kadabra.querySelector('[data-testid="spell-damage-mark"]')?.textContent).toContain('+1');

    const silencedAlakazam = screen.getByTestId('minion-token-202');
    expect(silencedAlakazam).toHaveAttribute('data-spell-damage', '0');
    expect(silencedAlakazam.querySelector('[data-testid="spell-damage-aura"]')).toBeNull();

    // Hand spell Ember (base 3 + 3 = *6*) is boosted with arcane shimmer; Calm Mind is NOT
    const emberCard = screen.getByTestId('card-view-fire_03');
    expect(emberCard).toHaveAttribute('data-spell-boosted', 'true');
    expect(emberCard.querySelector('[data-testid="spell-boosted-aura"]')).toBeTruthy();
    expect(emberCard.querySelector('[data-testid="spell-damage-boosted-value"]')?.textContent).toBe('*6*');

    const calmMindCard = screen.getByTestId('card-view-esper_05');
    expect(calmMindCard).toHaveAttribute('data-spell-boosted', 'false');

    // Select Ember + arm Type Burst -> Fire vs Grass enemy minion: (3 + 3) * 2 = 12 DMG
    fireEvent.click(screen.getByTestId('type-burst-toggle'));
    fireEvent.click(emberCard);
    const preview = screen.getByTestId('damage-preview-badge');
    expect(preview).toHaveAttribute('data-multiplier', 'x2');
    expect(preview.textContent).toContain('12');
  });

  it('shows card preview and keyword descriptions when hovering board minions, hand cards, action history, and Mulligan cards', () => {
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

    // 1. Hovering an enemy minion on the board renders enlarged xl CardView preview + keyword tooltips
    const enemyMinion = screen.getByTestId('minion-token-301');
    fireEvent.mouseEnter(enemyMinion);
    const enemyInspector = screen.getByTestId('battle-card-inspector');
    expect(enemyInspector).toHaveAttribute('data-source', 'board');
    expect(enemyInspector).toHaveAttribute('data-side', 'right');
    const enemyPreviewCard = screen.getByTestId('inspector-card-view-grass_03');
    expect(enemyPreviewCard).toHaveStyle({ width: '248px', height: '362px' });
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

    // 3a. Hovering a hand card with keywords displays enlarged xl card + keyword tooltips and hides resting slot
    const handCard = screen.getByTestId('card-view-esper_13');
    const handSlot = screen.getByTestId('hand-slot-hand-101');
    fireEvent.mouseEnter(handCard);
    expect(screen.getByTestId('battle-card-inspector')).toHaveAttribute('data-source', 'hand');
    expect(screen.getByTestId('battle-card-inspector')).toHaveAttribute('data-side', 'right');
    expect(screen.getByTestId('inspector-card-view-esper_13')).toHaveStyle({ width: '248px', height: '362px' });
    expect(handSlot.style.opacity).toBe('0');
    expect(screen.getByTestId('battle-keyword-tooltip-Taunt')).toBeInTheDocument();
    expect(screen.getByTestId('battle-keyword-tooltip-Battlecry')).toBeInTheDocument();
    // Built-in duplicate inline keyword tooltip inside CardView is suppressed in MatchPage
    fireEvent.mouseEnter(handCard.querySelector('[data-testid="keyword-chip-Taunt"]')!);
    expect(screen.queryByTestId('keyword-tooltip-Taunt')).not.toBeInTheDocument();
    fireEvent.mouseLeave(handCard);
    expect(screen.queryByTestId('battle-card-inspector')).not.toBeInTheDocument();
    expect(handSlot.style.opacity).toBe('1');

    // 3b. Hovering a hand card WITHOUT keywords still displays the enlarged xl card preview (Hearthstone style)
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

  it('shows evolution badges, inspector rule note, live board preview, hint bar, prevents click bubbling, and fires EVOLVED callout', () => {
    const { client, sent } = createMockClient();
    const match = createMockMatch();
    // Charmander (base 2/2, cost 1) on board with +1 ATK buff, damaged to 1/2, already attacked
    match.state.players[0].mana = 4;
    match.state.players[0].active_passives = [
      { kind: 'evolve_bonus', cost_reduction: 1, bonus_attack: 2, bonus_health: 2 },
    ];
    match.state.players[0].board[0] = {
      ...match.state.players[0].board[0],
      entity_id: 201,
      card_id: 'fire_01',
      attack: 3,
      health: 1,
      max_health: 2,
      summoning_sick: false,
      attacks_this_turn: 1,
    };
    // Charmeleon (base 4/4, cost 3) in hand
    match.state.players[0].hand = [
      { entity_id: 103, card_id: 'fire_02', finish: 'Normal', cost: 3, owner: 'P1' },
    ];
    match.validActions = [
      {
        action: {
          Evolve: {
            player: 'P1',
            hand_index: 0,
            onto: 201,
            target: null,
            choose_one_index: null,
            apply_type_effectiveness: false,
          },
        },
        can_apply_type_effectiveness: false,
      },
      {
        action: {
          PlayCard: {
            player: 'P1',
            hand_index: 0,
            target: null,
            position: 1,
            choose_one_index: null,
            apply_type_effectiveness: false,
          },
        },
        can_apply_type_effectiveness: false,
      },
      { action: { EndTurn: { player: 'P1' } }, can_apply_type_effectiveness: false },
    ];

    const silentAudio = new MatchAudioEngine({ factory: () => null });
    const { rerender } = render(<MatchPage match={match} client={client} audio={silentAudio} />);

    // 1. Hand card shows evolve-ready aura + passive-discounted cost (3 - 1 base - 1 Rare Candy = 1)
    const handCard = screen.getByTestId('card-view-fire_02');
    expect(handCard).toHaveAttribute('data-evolve-ready', 'true');
    expect(screen.getByTestId('card-evolve-pill').textContent).toContain('1');

    // 2. Hovering hand card shows Evolution rule note in battle-card-inspector
    fireEvent.mouseEnter(handCard);
    expect(screen.getByTestId('battle-keyword-tooltip-Evolve')).toBeInTheDocument();
    fireEvent.mouseLeave(handCard);

    // 3. Selecting Charmeleon shows guidance strip & accurate evolve badge on Charmander
    fireEvent.click(handCard);
    const hintBar = screen.getByTestId('evolve-hint-bar');
    expect(hintBar.textContent).toContain('1');
    expect(hintBar.textContent).toContain('+3/+3');
    expect(hintBar.textContent).toContain('3');
    expect(screen.getByTestId('evolve-badge').textContent).toContain('1');

    // 4. Hovering Charmander shows live resulting stats (8/7) & active perks (Full Heal, Attack Again)
    const baseToken = screen.getByTestId('minion-token-201');
    fireEvent.mouseEnter(baseToken);
    const preview = screen.getByTestId('evolve-preview-badge');
    expect(preview.textContent).toContain('8/7');
    expect(preview.textContent).toContain('-2 Mana');
    expect(preview.textContent).toContain('+3/+3');
    expect(preview.textContent).toContain('Full Heal');
    expect(preview.textContent).toContain('Attack Again');

    // 5. Clicking Charmander dispatches ONLY Evolve (no bubbled PlayCard!)
    fireEvent.click(baseToken);
    expect(sent).toHaveLength(1);
    expect('Evolve' in sent[0]).toBe(true);

    // 6. MinionEvolved event displays the EVOLVED! callout banner
    const evolvedMatch: ActiveMatchState = {
      ...match,
      lastUpdatedAt: match.lastUpdatedAt + 100,
      lastEvents: [
        {
          MinionEvolved: {
            player: 'P1',
            entity_id: 201,
            from_card_id: 'fire_01',
            card_id: 'fire_02',
          },
        },
      ],
    };
    rerender(<MatchPage match={evolvedMatch} client={client} audio={silentAudio} />);
    const callout = screen.getByTestId('type-burst-callout');
    expect(callout).toHaveAttribute('data-tone', 'evolve');
    expect(callout.textContent).toContain('EVOLVED!');
    expect(callout.textContent).toContain('+3/+3');
  });

  it('deselects an evolve-only card on second click and avoids freezing placing on empty board drop', () => {
    const { client, sent } = createMockClient();
    const match = createMockMatch();
    // 2 mana with Charmander (cost 1) on board + Charmeleon (cost 3) in hand -> evolve-only (NO PlayCard)
    match.state.players[0].mana = 2;
    match.state.players[0].board[0] = {
      ...match.state.players[0].board[0],
      entity_id: 201,
      card_id: 'fire_01',
    };
    match.state.players[0].hand = [
      { entity_id: 103, card_id: 'fire_02', finish: 'Normal', cost: 3, owner: 'P1' },
    ];
    match.validActions = [
      {
        action: {
          Evolve: {
            player: 'P1',
            hand_index: 0,
            onto: 201,
            target: null,
            choose_one_index: null,
            apply_type_effectiveness: false,
          },
        },
        can_apply_type_effectiveness: false,
      },
      { action: { EndTurn: { player: 'P1' } }, can_apply_type_effectiveness: false },
    ];

    render(
      <MatchPage
        match={match}
        client={client}
        audio={new MatchAudioEngine({ factory: () => null })}
      />,
    );

    const handCard = screen.getByTestId('card-view-fire_02');
    // Select -> hint bar appears
    fireEvent.click(handCard);
    expect(screen.getByTestId('evolve-hint-bar')).toBeInTheDocument();

    // Second click on evolve-only card cleanly deselects without dispatching
    fireEvent.click(handCard);
    expect(screen.queryByTestId('evolve-hint-bar')).not.toBeInTheDocument();
    expect(sent).toHaveLength(0);

    // Dragging evolve-only card onto empty board (away from minion) does not freeze a placing overlay
    const stage = screen.getByTestId('match-tabletop-stage');
    vi.spyOn(stage, 'getBoundingClientRect').mockReturnValue({
      left: 0,
      top: 0,
      right: 1280,
      bottom: 720,
      width: 1280,
      height: 720,
      x: 0,
      y: 0,
      toJSON: () => {},
    });
    const baseToken = screen.getByTestId('minion-token-201').parentElement!;
    vi.spyOn(baseToken, 'getBoundingClientRect').mockReturnValue({
      left: 500,
      top: 360,
      right: 612,
      bottom: 498,
      width: 112,
      height: 138,
      x: 500,
      y: 360,
      toJSON: () => {},
    });

    fireEvent.pointerDown(handCard, { button: 0, clientX: 640, clientY: 650 });
    fireEvent.pointerMove(window, { clientX: 220, clientY: 380 });
    fireEvent.pointerUp(window, { clientX: 220, clientY: 380 });
    expect(sent).toHaveLength(0);
    expect(document.querySelector('.pkst-dragged-card')).toBeNull();
  });

  it('TableDirector cleans up active evolution morph immediately on after() and disposes cleanly', () => {
    vi.useFakeTimers();
    try {
      const stage = document.createElement('div');
      const layer = document.createElement('div');
      const minionEl = document.createElement('div');
      const animStub = () => ({ onfinish: null as null | (() => void) });
      (stage as unknown as { animate: unknown }).animate = vi.fn(animStub);
      (minionEl as unknown as { animate: unknown; getAnimations: () => unknown[] }).animate = vi.fn(animStub);
      (minionEl as unknown as { getAnimations: () => unknown[] }).getAnimations = () => [];
      const origCreateElement = document.createElement.bind(document);
      vi.spyOn(document, 'createElement').mockImplementation((tag: string) => {
        const el = origCreateElement(tag);
        if (!('animate' in el) || typeof el.animate !== 'function') {
          (el as unknown as { animate: unknown }).animate = vi.fn(animStub);
        }
        return el;
      });
      vi.spyOn(stage, 'getBoundingClientRect').mockReturnValue({
        left: 0, top: 0, right: 1280, bottom: 720, width: 1280, height: 720, x: 0, y: 0, toJSON: () => {},
      });
      vi.spyOn(minionEl, 'getBoundingClientRect').mockReturnValue({
        left: 580, top: 360, right: 692, bottom: 498, width: 112, height: 138, x: 580, y: 360, toJSON: () => {},
      });

      const playEvolve = vi.fn(() => true);
      const director = new TableDirector({
        fx: () => null,
        stage: () => stage,
        layer: () => layer,
        minion: (id) => (id === 201 ? minionEl : null),
        hero: () => null,
        handCard: () => null,
        placedCard: () => null,
        reveal: () => {},
        fanfare: () => {},
        audio: () => ({ playEvolve } as unknown as MatchAudioEngine),
      });

      const prev = createMockMatch();
      prev.state.players[0].board[0] = {
        ...prev.state.players[0].board[0],
        entity_id: 201,
        card_id: 'fire_01',
        health: 1,
        max_health: 2,
        summoning_sick: false,
        attacks_this_turn: 1,
      };
      const next: ActiveMatchState = {
        ...prev,
        lastUpdatedAt: prev.lastUpdatedAt + 10,
        state: {
          ...prev.state,
          players: [
            {
              ...prev.state.players[0],
              board: [
                {
                  ...prev.state.players[0].board[0],
                  card_id: 'fire_02',
                  attack: 5,
                  health: 5,
                  max_health: 5,
                  attacks_this_turn: 0,
                },
              ],
            },
            prev.state.players[1],
          ],
        },
        lastEvents: [
          {
            MinionEvolved: {
              player: 'P1',
              entity_id: 201,
              from_card_id: 'fire_01',
              card_id: 'fire_02',
            },
          },
        ],
      };

      const hold = director.before(prev, next);
      expect(hold).toBeGreaterThan(0);
      expect(layer.querySelector('.pkst-evolve-morph')).not.toBeNull();
      expect(playEvolve).toHaveBeenCalledTimes(1);

      // Simulate 4x speed committing next early -> after() removes morph immediately and does not double-play audio
      director.after(prev, next);
      expect(layer.querySelector('.pkst-evolve-morph')).toBeNull();
      expect(playEvolve).toHaveBeenCalledTimes(1);

      vi.advanceTimersByTime(600);
      expect(layer.querySelectorAll('.pkst-evolve-pop').length).toBeGreaterThanOrEqual(3);

      director.dispose();
      expect(layer.children.length).toBe(0);
    } finally {
      vi.restoreAllMocks();
      vi.useRealTimers();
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

  it('deduplicates innate-and-afflicted status tooltip keys and blanks silenced minion rules text', () => {
    const { client } = createMockClient();
    const silentAudio = new MatchAudioEngine({ factory: () => null });
    const consoleErrorSpy = vi.spyOn(console, 'error').mockImplementation(() => {});

    try {
      const match = createMockMatch();
      match.state.players[1].board = [
        {
          entity_id: 305,
          card_id: 'dark_poison_14',
          owner: 'P2',
          finish: 'Normal',
          pokemon_type: 'Dark',
          attack: 7,
          health: 7,
          max_health: 7,
          keywords: ['Battlecry', 'Sleep'],
          spell_damage: 0,
          divine_shield: false,
          stealth: false,
          frozen: false,
          status: { kind: 'Sleep', turns_left: 2 },
          silenced: false,
          summoning_sick: false,
          attacks_this_turn: 0,
          summon_seq: 2,
        },
        {
          entity_id: 306,
          card_id: 'grass_03',
          owner: 'P2',
          finish: 'Normal',
          pokemon_type: 'Grass',
          attack: 2,
          health: 4,
          max_health: 4,
          keywords: ['Taunt'],
          spell_damage: 0,
          divine_shield: false,
          stealth: false,
          frozen: false,
          silenced: true,
          summoning_sick: false,
          attacks_this_turn: 0,
          summon_seq: 3,
        },
      ];

      render(<MatchPage match={match} client={client} audio={silentAudio} />);

      // Hover Darkrai afflicted with Sleep (same keyword as innate Sleep) -> no duplicate React key error
      fireEvent.mouseEnter(screen.getByTestId('minion-token-305'));
      const inspector = screen.getByTestId('battle-card-inspector');
      expect(inspector).toBeInTheDocument();
      const dupKeyErrors = consoleErrorSpy.mock.calls.filter((args) =>
        args.some((a) => typeof a === 'string' && a.includes('same key')),
      );
      expect(dupKeyErrors).toHaveLength(0);

      // Hover silenced minion -> Silence note shown, original rules text hidden
      fireEvent.mouseLeave(screen.getByTestId('minion-token-305'));
      fireEvent.mouseEnter(screen.getByTestId('minion-token-306'));
      expect(screen.getByTestId('battle-card-inspector')).toBeInTheDocument();
      expect(screen.getByTestId('battle-card-inspector').textContent).not.toContain('Divine Shield');
    } finally {
      consoleErrorSpy.mockRestore();
    }
  });

  it('preserves Evolve targeted-Battlecry selection when a trailing stage click follows drag release', () => {
    const { client, sent } = createMockClient();
    const silentAudio = new MatchAudioEngine({ factory: () => null });
    const match = createMockMatch();
    match.state.players[0].mana = 6;
    match.state.players[0].hand = [
      { entity_id: 110, card_id: 'fire_02', finish: 'Normal', cost: 4, owner: 'P1' },
    ];
    match.validActions = [
      {
        action: {
          Evolve: {
            player: 'P1',
            hand_index: 0,
            onto: 201,
            target: { Minion: 201 },
            choose_one_index: null,
            apply_type_effectiveness: false,
          },
        },
        can_apply_type_effectiveness: false,
      },
      {
        action: {
          Evolve: {
            player: 'P1',
            hand_index: 0,
            onto: 201,
            target: { Minion: 301 },
            choose_one_index: null,
            apply_type_effectiveness: false,
          },
        },
        can_apply_type_effectiveness: true,
      },
      { action: { EndTurn: { player: 'P1' } }, can_apply_type_effectiveness: false },
    ];

    render(<MatchPage match={match} client={client} audio={silentAudio} />);

    const handCard = screen.getByTestId('card-view-fire_02');
    const baseMinion = screen.getByTestId('minion-token-201');
    const stage = screen.getByTestId('active-match-stage');

    vi.spyOn(handCard, 'getBoundingClientRect').mockReturnValue({
      x: 500,
      y: 620,
      left: 500,
      top: 620,
      right: 600,
      bottom: 700,
      width: 100,
      height: 80,
      toJSON: () => ({}),
    });
    vi.spyOn(baseMinion.parentElement!, 'getBoundingClientRect').mockReturnValue({
      x: 500,
      y: 400,
      left: 500,
      top: 400,
      right: 600,
      bottom: 500,
      width: 100,
      height: 100,
      toJSON: () => ({}),
    });

    const dispatchPointer = (
      target: Window | Element,
      type: 'pointerdown' | 'pointermove' | 'pointerup',
      coords: { clientX: number; clientY: number; button?: number },
    ) => {
      fireEvent(
        target,
        new MouseEvent(type, {
          bubbles: true,
          cancelable: true,
          button: coords.button ?? 0,
          clientX: coords.clientX,
          clientY: coords.clientY,
        }),
      );
    };

    // Drag card onto friendly base minion (201) -> enters Evolve Battlecry targeting mode
    dispatchPointer(handCard, 'pointerdown', { button: 0, clientX: 550, clientY: 660 });
    dispatchPointer(window, 'pointermove', { clientX: 550, clientY: 450 });
    dispatchPointer(window, 'pointerup', { clientX: 550, clientY: 450 });

    // Synthetic trailing click dispatched by browser on LCA stage at drop coordinates
    fireEvent.click(stage, { clientX: 550, clientY: 450 });

    // Must NOT have self-targeted minion 201 or cancelled targeting!
    expect(sent).toHaveLength(0);
    expect(stage).toHaveAttribute('data-targeting', 'true');

    // Now explicit user click on enemy minion 301 dispatches the Evolve onto 201 targeting 301
    fireEvent.click(screen.getByTestId('minion-token-301'));
    expect(sent).toHaveLength(1);
    expect(sent[0]).toEqual({
      Evolve: {
        player: 'P1',
        hand_index: 0,
        onto: 201,
        target: { Minion: 301 },
        choose_one_index: null,
        apply_type_effectiveness: false,
      },
    });
  });
});
