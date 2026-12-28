import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  MatchClient,
  canAttackWith,
  canEndTurn,
  canPlayCard,
  canUseHeroPower,
  validTargetsFor,
  type RedactedGameState,
  type ServerMessage,
  type ValidAction,
  type WebSocketLike,
} from '../matchClient';
import { matchInputTelemetry } from '../inputTelemetry';

class FakeWebSocket implements WebSocketLike {
  static instances: FakeWebSocket[] = [];

  readonly url: string;
  readyState = 0; // CONNECTING
  sentFrames: string[] = [];
  closed = false;

  onopen: ((ev: unknown) => void) | null = null;
  onmessage: ((ev: { data: unknown }) => void) | null = null;
  onerror: ((ev: unknown) => void) | null = null;
  onclose: ((ev: unknown) => void) | null = null;

  constructor(url: string) {
    this.url = url;
    FakeWebSocket.instances.push(this);
  }

  send(data: string): void {
    this.sentFrames.push(data);
  }

  close(): void {
    this.closed = true;
    this.readyState = 3; // CLOSED
  }

  simulateOpen(): void {
    this.readyState = 1; // OPEN
    this.onopen?.({});
  }

  simulateServerMessage(msg: ServerMessage): void {
    this.onmessage?.({ data: JSON.stringify(msg) });
  }

  simulateClose(): void {
    this.readyState = 3;
    this.onclose?.({});
  }
}

function makeSampleState(turnNumber = 1, activePlayer: 'P1' | 'P2' = 'P1'): RedactedGameState {
  return {
    viewer: 'P1',
    phase: 'Main',
    turn_number: turnNumber,
    active_player: activePlayer,
    players: [
      {
        id: 'P1',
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
        mana: turnNumber,
        max_mana: turnNumber,
        overloaded_mana: 0,
        next_turn_overload: 0,
        deck_count: 26,
        hand_count: 2,
        hand: [
          { entity_id: 101, card_id: 'fire_01', finish: 'Normal', cost: 1, owner: 'P1' },
          { entity_id: 102, card_id: 'fire_02', finish: 'Golden', cost: 2, owner: 'P1' },
        ],
        board: [],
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
          class: 'Water',
          primary_type: 'Water',
          hp: 30,
          max_hp: 30,
          armor: 0,
          weapon: null,
          hero_power_used: false,
          type_burst_charges: 2,
          attacks_this_turn: 0,
          frozen: false,
        },
        mana: 1,
        max_mana: 1,
        overloaded_mana: 0,
        next_turn_overload: 0,
        deck_count: 25,
        hand_count: 4,
        hand: [],
        board: [],
        secrets: [],
        secret_count: 0,
        secret_markers: [],
        fatigue_counter: 0,
        cards_played_this_turn: 0,
        mulligan_done: true,
      },
    ],
    opponent_hand_count: 4,
    opponent_deck_count: 25,
    opponent_secret_count: 0,
    pending_discover: null,
  };
}

const SAMPLE_ACCOUNT = {
  id: 7,
  public_id: 'trn_001',
  nickname: 'RedTrainer',
  starter_class: 'fire' as const,
  gold: 120,
  welcome_packs_remaining: 0,
  pity_counter: 8,
  created_at: 1_700_000_000,
};

describe('MatchClient', () => {
  beforeEach(() => {
    FakeWebSocket.instances = [];
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('authenticates strictly via first-frame JSON handshake and puts 0 tokens in the WS URL', () => {
    const client = new MatchClient({
      wsUrl: 'ws://127.0.0.1:8787/ws',
      WebSocketImpl: FakeWebSocket,
      pingIntervalMs: 0,
      syncEconomy: false,
    });

    const token = 'pksess_abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789';
    client.connect(token);

    expect(FakeWebSocket.instances).toHaveLength(1);
    const ws = FakeWebSocket.instances[0];
    expect(ws.url).toBe('ws://127.0.0.1:8787/ws');
    expect(ws.url).not.toContain('session_token');
    expect(ws.url).not.toContain('pksess_');
    expect(ws.url).not.toContain('pkst_');
    expect(ws.url).not.toContain('?');

    ws.simulateOpen();
    expect(client.getSnapshot().connectionStatus).toBe('authenticating');
    expect(ws.sentFrames).toHaveLength(1);
    expect(JSON.parse(ws.sentFrames[0])).toEqual({
      type: 'auth',
      session_token: token,
    });

    ws.simulateServerMessage({
      type: 'authenticated',
      account: SAMPLE_ACCOUNT,
    });
    expect(client.getSnapshot().connectionStatus).toBe('authenticated');

    client.disconnect(true);
  });

  it('handles room code creation, invalid room code errors non-blockingly, and quick match queue', () => {
    const client = new MatchClient({
      wsUrl: 'ws://127.0.0.1:8787/ws',
      WebSocketImpl: FakeWebSocket,
      pingIntervalMs: 0,
      syncEconomy: false,
    });

    client.connect('pksess_testtoken');
    const ws = FakeWebSocket.instances[0];
    ws.simulateOpen();
    ws.simulateServerMessage({ type: 'authenticated', account: SAMPLE_ACCOUNT });

    // Create room (server assigns a random arena; client sends no board_theme)
    client.createRoom(42);
    expect(JSON.parse(ws.sentFrames.at(-1)!)).toEqual({
      type: 'create_room',
      deck_id: 42,
    });

    // Quick, Ranked, and AI match requests likewise omit board_theme
    client.queueQuickMatch(42);
    expect(JSON.parse(ws.sentFrames.at(-1)!)).toEqual({
      type: 'queue_quick_match',
      deck_id: 42,
    });
    client.queueRankedMatch(42);
    expect(JSON.parse(ws.sentFrames.at(-1)!)).toEqual({
      type: 'queue_ranked_match',
      deck_id: 42,
    });
    client.startAiMatch(42, 'water');
    expect(JSON.parse(ws.sentFrames.at(-1)!)).toEqual({
      type: 'start_ai_match',
      deck_id: 42,
      ai_class: 'water',
    });

    ws.simulateServerMessage({
      type: 'room_created',
      room_code: 'K7M4P2',
      board_theme: 'cinnabar-volcano-caldera',
    });
    expect(client.getSnapshot().lobbyStatus).toEqual({
      kind: 'room_waiting',
      roomCode: 'K7M4P2',
      boardTheme: 'cinnabar-volcano-caldera',
    });

    // Cancel room
    client.cancelRoom();
    expect(JSON.parse(ws.sentFrames.at(-1)!)).toEqual({
      type: 'cancel_room',
      room_code: 'K7M4P2',
    });
    ws.simulateServerMessage({ type: 'room_canceled', room_code: 'K7M4P2' });
    expect(client.getSnapshot().lobbyStatus).toEqual({ kind: 'idle' });

    // Join invalid room code -> non-blocking error without dropping connection or leaving lobby
    client.joinRoom('ZZZZZZ', 42);
    expect(JSON.parse(ws.sentFrames.at(-1)!)).toEqual({
      type: 'join_room',
      room_code: 'ZZZZZZ',
      deck_id: 42,
    });
    ws.simulateServerMessage({
      type: 'error',
      code: 'room_not_found',
      message: "Room 'ZZZZZZ' does not exist.",
    });

    const snap = client.getSnapshot();
    expect(snap.connectionStatus).toBe('authenticated');
    expect(snap.lobbyStatus).toEqual({ kind: 'idle' });
    expect(snap.lastError?.code).toBe('room_not_found');
    expect(snap.lastError?.message).toContain('ZZZZZZ');

    client.disconnect(true);
  });

  it('reconciles match_started, match_update, rope/disconnect notices, match_reconnected, and match_ended', () => {
    const client = new MatchClient({
      wsUrl: 'ws://127.0.0.1:8787/ws',
      WebSocketImpl: FakeWebSocket,
      pingIntervalMs: 0,
      syncEconomy: false,
    });

    client.connect('pksess_matchtoken');
    const ws = FakeWebSocket.instances[0];
    ws.simulateOpen();
    ws.simulateServerMessage({ type: 'authenticated', account: SAMPLE_ACCOUNT });

    const validActionsTurn1: ValidAction[] = [
      {
        action: {
          PlayCard: {
            player: 'P1',
            hand_index: 0,
            target: { Hero: 'P2' },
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

    ws.simulateServerMessage({
      type: 'match_started',
      match_id: 'm_001',
      mode: 'pvp',
      your_player_id: 'P1',
      board_theme: 'cinnabar-volcano-caldera',
      opponent_nickname: 'MistyWater',
      opponent_class: 'Water',
      state: makeSampleState(1, 'P1'),
      valid_actions: validActionsTurn1,
    });

    expect(client.getSnapshot().activeMatch?.matchId).toBe('m_001');
    expect(client.getSnapshot().activeMatch?.state.turn_number).toBe(1);
    expect(client.getSnapshot().activeMatch?.validActions).toHaveLength(2);

    // Rope warning & opponent disconnect
    ws.simulateServerMessage({
      type: 'rope_warning',
      match_id: 'm_001',
      player: 'P1',
      turn_number: 1,
      remaining_ms: 15_000,
      seconds_remaining: 15,
    });
    expect(client.getSnapshot().activeMatch?.rope?.secondsRemaining).toBe(15);

    ws.simulateServerMessage({
      type: 'opponent_disconnected',
      match_id: 'm_001',
      player: 'P2',
      grace_seconds: 60,
      grace_ms: 60_000,
    });
    expect(client.getSnapshot().activeMatch?.opponentDisconnected?.graceSeconds).toBe(60);

    ws.simulateServerMessage({
      type: 'opponent_reconnected',
      match_id: 'm_001',
      player: 'P2',
    });
    expect(client.getSnapshot().activeMatch?.opponentDisconnected).toBeNull();

    // Send game action & receive delta match_update on Turn 2 (clears rope)
    expect(client.sendAction({ EndTurn: { player: 'P1' } })).toBe(true);
    expect(JSON.parse(ws.sentFrames.at(-1)!)).toEqual({
      type: 'game_action',
      match_id: 'm_001',
      action: { EndTurn: { player: 'P1' } },
    });

    ws.simulateServerMessage({
      type: 'match_update',
      match_id: 'm_001',
      your_player_id: 'P1',
      state: makeSampleState(2, 'P2'),
      events: [{ TurnEnded: { player: 'P1', turn_number: 1 } }],
      valid_actions: [],
    });

    expect(client.getSnapshot().activeMatch?.state.turn_number).toBe(2);
    expect(client.getSnapshot().activeMatch?.rope).toBeNull();
    expect(client.getSnapshot().activeMatch?.eventLog).toHaveLength(1);

    // Match ended with reward summary
    ws.simulateServerMessage({
      type: 'match_ended',
      match_id: 'm_001',
      winner: 'P1',
      reason: 'normal',
      turns_played: 6,
      duration_secs: 95,
      reward: {
        eligible: true,
        anti_farm_blocked: false,
        match_gold: 30,
        quest_gold: 40,
        gold_earned: 70,
        new_gold_balance: 190,
        quest_updates: [],
      },
    });

    expect(client.getSnapshot().activeMatch?.ended?.winner).toBe('P1');
    expect(client.getSnapshot().activeMatch?.ended?.reward?.gold_earned).toBe(70);

    client.clearEndedMatch();
    expect(client.getSnapshot().activeMatch).toBeNull();
    expect(client.getSnapshot().lobbyStatus).toEqual({ kind: 'idle' });

    client.disconnect(true);
  });

  it('evaluates valid_actions lookup helpers accurately', () => {
    const validActions: ValidAction[] = [
      {
        action: {
          PlayCard: {
            player: 'P1',
            hand_index: 0,
            target: { Hero: 'P2' },
            position: null,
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
            target: { Minion: 55 },
            position: null,
            choose_one_index: null,
            apply_type_effectiveness: true,
          },
        },
        can_apply_type_effectiveness: true,
      },
      {
        action: {
          Attack: {
            player: 'P1',
            attacker: { Minion: 10 },
            defender: { Minion: 55 },
            apply_type_effectiveness: false,
          },
        },
        can_apply_type_effectiveness: true,
      },
      {
        action: {
          Attack: {
            player: 'P1',
            attacker: { Minion: 10 },
            defender: { Hero: 'P2' },
            apply_type_effectiveness: false,
          },
        },
        can_apply_type_effectiveness: false,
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

    expect(canPlayCard(validActions, 0)).toBe(true);
    expect(canPlayCard(validActions, 1)).toBe(false);
    expect(canAttackWith(validActions, { Minion: 10 })).toBe(true);
    expect(canAttackWith(validActions, { Minion: 99 })).toBe(false);
    expect(canUseHeroPower(validActions)).toBe(true);
    expect(canEndTurn(validActions)).toBe(true);

    expect(validTargetsFor(validActions, { kind: 'play_card', handIndex: 0 })).toEqual([
      { Hero: 'P2' },
      { Minion: 55 },
    ]);
    expect(validTargetsFor(validActions, { kind: 'attack', attacker: { Minion: 10 } })).toEqual([
      { Minion: 55 },
      { Hero: 'P2' },
    ]);
    expect(validTargetsFor(validActions, { kind: 'hero_power' })).toEqual([{ Hero: 'P2' }]);
  });

  it('reconnects with exponential backoff (500ms -> 1s -> 2s -> 4s -> 8s capped) and disposes timers cleanly', () => {
    const client = new MatchClient({
      wsUrl: 'ws://127.0.0.1:8787/ws',
      WebSocketImpl: FakeWebSocket,
      baseBackoffMs: 500,
      maxBackoffMs: 8_000,
      graceWindowMs: 60_000,
      pingIntervalMs: 0,
      syncEconomy: false,
    });

    client.connect('pksess_reconnect_test');
    expect(FakeWebSocket.instances).toHaveLength(1);
    FakeWebSocket.instances[0].simulateOpen();
    FakeWebSocket.instances[0].simulateServerMessage({
      type: 'authenticated',
      account: SAMPLE_ACCOUNT,
    });

    const expectedDelays = [500, 1_000, 2_000, 4_000, 8_000, 8_000];
    for (let i = 0; i < expectedDelays.length; i += 1) {
      const currentSocket = FakeWebSocket.instances.at(-1)!;
      currentSocket.simulateClose();

      const snap = client.getSnapshot();
      expect(snap.connectionStatus).toBe('reconnecting');
      expect(snap.reconnectAttempt).toBe(i + 1);
      expect(snap.nextRetryInMs).toBe(expectedDelays[i]);

      vi.advanceTimersByTime(expectedDelays[i] - 1);
      expect(FakeWebSocket.instances).toHaveLength(i + 1);

      vi.advanceTimersByTime(1);
      expect(FakeWebSocket.instances).toHaveLength(i + 2);
    }

    // Reconnect succeeds on the next attempt and re-authenticates via JSON frame
    const recovered = FakeWebSocket.instances.at(-1)!;
    recovered.simulateOpen();
    expect(JSON.parse(recovered.sentFrames[0])).toEqual({
      type: 'auth',
      session_token: 'pksess_reconnect_test',
    });
    recovered.simulateServerMessage({
      type: 'authenticated',
      account: SAMPLE_ACCOUNT,
      active_match_id: 'm_rejoin',
    });
    expect(client.getSnapshot().connectionStatus).toBe('authenticated');
    expect(client.getSnapshot().reconnectAttempt).toBe(0);
    expect(client.getSnapshot().activeMatchId).toBe('m_rejoin');

    // Clean disconnect disposes sockets and prevents any further reconnect timers
    const countBeforeDisconnect = FakeWebSocket.instances.length;
    client.disconnect(true);
    expect(recovered.closed).toBe(true);
    vi.advanceTimersByTime(120_000);
    expect(FakeWebSocket.instances).toHaveLength(countBeforeDisconnect);
    expect(vi.getTimerCount()).toBe(0);
  });

  it('echoes state_nonce, attaches gesture client_meta, and resyncs on stale_state_nonce', () => {
    const client = new MatchClient({
      wsUrl: 'ws://127.0.0.1:8787/ws',
      WebSocketImpl: FakeWebSocket,
      pingIntervalMs: 0,
      syncEconomy: false,
    });

    client.connect('pksess_nonce_token');
    const ws = FakeWebSocket.instances[0];
    ws.simulateOpen();
    ws.simulateServerMessage({ type: 'authenticated', account: SAMPLE_ACCOUNT });
    ws.simulateServerMessage({
      type: 'match_started',
      match_id: 'm_nonce',
      mode: 'ranked',
      your_player_id: 'P1',
      board_theme: 'cinnabar-volcano-caldera',
      opponent_nickname: 'Rival',
      opponent_class: 'water',
      state_nonce: 7,
      state: makeSampleState(1, 'P1'),
      valid_actions: [{ action: { EndTurn: { player: 'P1' } }, can_apply_type_effectiveness: false }],
    });

    matchInputTelemetry.resetTurn();
    matchInputTelemetry.recordGesture({
      input_mode: 'drag',
      gesture_ms: 240,
      pointer_samples: 9,
      is_trusted: true,
    });

    expect(client.sendAction({ EndTurn: { player: 'P1' } })).toBe(true);
    const sent = JSON.parse(ws.sentFrames.at(-1)!);
    expect(sent.state_nonce).toBe(7);
    expect(sent.client_meta).toMatchObject({
      input_mode: 'drag',
      gesture_ms: 240,
      pointer_samples: 9,
      is_trusted: true,
    });

    // Subsequent match_update advances state_nonce
    ws.simulateServerMessage({
      type: 'match_update',
      match_id: 'm_nonce',
      your_player_id: 'P1',
      state_nonce: 9,
      state: makeSampleState(2, 'P1'),
      events: [],
      valid_actions: [],
    });
    expect(client.getSnapshot().activeMatch?.stateNonce).toBe(9);

    // Server rejecting a stale nonce triggers an automatic reconnect frame to fetch a fresh snapshot
    ws.simulateServerMessage({
      type: 'error',
      code: 'stale_state_nonce',
      message: 'Match state nonce out of sync.',
    });
    expect(JSON.parse(ws.sentFrames.at(-1)!)).toEqual({
      type: 'reconnect',
      match_id: 'm_nonce',
    });

    client.disconnect(true);
  });
});
