import { afterEach, describe, expect, it, vi } from 'vitest';
import type { FxEngine } from '../fx/fxEngine';
import type { MatchAudioEngine } from '../audio/matchAudio';
import type { ActiveMatchState, GameEvent } from '../state/matchClient';
import { TableDirector } from './matchDirector';

function makeBox(x: number, y: number, w = 80, h = 80): HTMLElement {
  const el = document.createElement('div');
  el.getBoundingClientRect = () =>
    ({
      left: x - w / 2,
      top: y - h / 2,
      right: x + w / 2,
      bottom: y + h / 2,
      width: w,
      height: h,
      x: x - w / 2,
      y: y - h / 2,
      toJSON: () => ({}),
    }) as DOMRect;
  el.animate = vi.fn(() => ({ onfinish: null } as unknown as Animation));
  return el;
}

function makeStage(): HTMLElement {
  return makeBox(640, 360, 1280, 720);
}

function makeMatch(events: GameEvent[] = [], overrides?: Partial<ActiveMatchState>): ActiveMatchState {
  const base: ActiveMatchState = {
    matchId: 'm_director_sd',
    mode: 'ai',
    yourPlayerId: 'P1',
    boardTheme: 'saffron-psychic-gym',
    opponentNickname: 'Sabrina',
    opponentClass: 'Esper',
    state: {
      viewer: 'P1',
      phase: 'Main',
      turn_number: 4,
      active_player: 'P1',
      players: [
        {
          id: 'P1',
          hero: {
            class: 'Esper',
            primary_type: 'Psychic',
            hp: 30,
            max_hp: 30,
            armor: 0,
            weapon: null,
            hero_power_used: false,
            type_burst_charges: 2,
            attacks_this_turn: 0,
            frozen: false,
          },
          mana: 5,
          max_mana: 5,
          overloaded_mana: 0,
          next_turn_overload: 0,
          deck_count: 20,
          hand_count: 2,
          hand: [],
          board: [
            {
              entity_id: 201,
              card_id: 'esper_02',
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
          ],
          secrets: [],
          secret_count: 0,
          secret_markers: [],
          fatigue_counter: 0,
          cards_played_this_turn: 0,
          mulligan_done: true,
          active_passives: [{ kind: 'passive_spell_damage', amount: 1 }],
        },
        {
          id: 'P2',
          hero: {
            class: 'Fire',
            primary_type: 'Fire',
            hp: 30,
            max_hp: 30,
            armor: 0,
            weapon: null,
            hero_power_used: false,
            type_burst_charges: 2,
            attacks_this_turn: 0,
            frozen: false,
          },
          mana: 5,
          max_mana: 5,
          overloaded_mana: 0,
          next_turn_overload: 0,
          deck_count: 20,
          hand_count: 3,
          hand: [],
          board: [
            {
              entity_id: 301,
              card_id: 'electric_01',
              owner: 'P2',
              finish: 'Normal',
              pokemon_type: 'Electric',
              attack: 1,
              health: 1,
              max_health: 1,
              keywords: ['DivineShield', 'Taunt'],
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
          secret_count: 0,
          secret_markers: [],
          fatigue_counter: 0,
          cards_played_this_turn: 0,
          mulligan_done: true,
          active_passives: [{ kind: 'passive_spell_damage', amount: 2 }],
        },
      ],
      opponent_hand_count: 3,
      opponent_deck_count: 20,
      opponent_secret_count: 0,
      pending_discover: null,
    },
    validActions: [],
    lastEvents: events,
    eventLog: events,
    turnRemainingMs: 60_000,
    rope: null,
    opponentDisconnected: null,
    lastTurnTimeout: null,
    ended: null,
    lastUpdatedAt: 1000,
  };
  return { ...base, ...overrides };
}

afterEach(() => {
  vi.useRealTimers();
});

describe('TableDirector — Spell Damage resonance, Divine Shield absorption, reveal bonus, and Counterspell guard', () => {
  it('pulses Spell Damage minions, fires boosted spell audio, and emits arcane FX even when absorbed by Divine Shield', () => {
    vi.useFakeTimers();
    const stage = makeStage();
    const layer = document.createElement('div');
    const p1Hero = makeBox(640, 560);
    const p2Hero = makeBox(640, 120);
    const sdMinionEl = makeBox(500, 420);
    const shieldMinionEl = makeBox(640, 280);
    const fx = {
      emit: vi.fn(),
      addEmitter: vi.fn(),
    } as unknown as FxEngine;
    const playSpellCast = vi.fn();
    const reveal = vi.fn();

    const director = new TableDirector({
      fx: () => fx,
      stage: () => stage,
      layer: () => layer,
      minion: (id) => (id === 201 ? sdMinionEl : id === 301 ? shieldMinionEl : null),
      hero: (pid) => (pid === 'P1' ? p1Hero : p2Hero),
      handCard: () => null,
      placedCard: () => null,
      reveal,
      fanfare: vi.fn(),
      audio: () =>
        ({
          playSpellCast,
          playShieldBreak: vi.fn(),
        }) as unknown as MatchAudioEngine,
    });

    const prev = makeMatch([]);
    const events: GameEvent[] = [
      { CardPlayed: { player: 'P1', entity_id: 901, card_id: 'fire_03', cost_paid: 1 } },
      { DivineShieldPopped: { entity_id: 301 } },
    ];
    const next = makeMatch(events);

    const hold = director.before(prev, next);
    expect(hold).toBeGreaterThan(0);
    vi.runAllTimers();

    // P1 has Kadabra (+1) + passive (+1) = +2 Spell Damage.
    expect(playSpellCast).toHaveBeenCalledWith('Fire', 2);
    expect(sdMinionEl.animate).toHaveBeenCalled();
    expect(fx.emit).toHaveBeenCalled();
    // Both spellPowerLink and boosted projectile register particle emitters.
    expect(fx.addEmitter).toHaveBeenCalled();

    director.dispose();
  });

  it('passes opponent Spell Damage bonus into reveal() and suppresses boosted VFX when SpellCountered', () => {
    vi.useFakeTimers();
    const stage = makeStage();
    const layer = document.createElement('div');
    const p1Hero = makeBox(640, 560);
    const p2Hero = makeBox(640, 120);
    const fx = {
      emit: vi.fn(),
      addEmitter: vi.fn(),
    } as unknown as FxEngine;
    const playSpellCast = vi.fn();
    const reveal = vi.fn();

    const director = new TableDirector({
      fx: () => fx,
      stage: () => stage,
      layer: () => layer,
      minion: () => null,
      hero: (pid) => (pid === 'P1' ? p1Hero : p2Hero),
      handCard: () => null,
      placedCard: () => null,
      reveal,
      fanfare: vi.fn(),
      audio: () =>
        ({
          playSpellCast,
          playCardFlip: vi.fn(),
          playSecretTrigger: vi.fn(),
        }) as unknown as MatchAudioEngine,
    });

    const prev = makeMatch([]);
    // Opponent casts Fire spell with +2 passive Spell Damage, then it gets Counterspelled.
    const events: GameEvent[] = [
      { CardPlayed: { player: 'P2', entity_id: 902, card_id: 'fire_06', cost_paid: 3 } },
      { SecretTriggered: { owner: 'P1', entity_id: 903, card_id: 'esper_17' } },
      { SpellCountered: { caster: 'P2', card_id: 'fire_06' } },
    ];
    const next = makeMatch(events);

    director.before(prev, next);
    vi.runAllTimers();

    // Reveal shows opponent's boosted Flamethrower (+2) and P1's non-damaging Magic Coat (0).
    expect(reveal).toHaveBeenCalledWith('fire_06', 2);
    expect(reveal).toHaveBeenCalledWith('esper_17', 0);
    // Countered spell must NOT fire boosted spell cast sound (bonus = 0).
    expect(playSpellCast).toHaveBeenCalledWith('Fire', 0);

    director.dispose();
  });
});
