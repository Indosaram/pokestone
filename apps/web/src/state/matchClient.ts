import { useSyncExternalStore } from 'react';
import { matchInputTelemetry, type ActionClientMeta, type GestureMeta } from './inputTelemetry';
import type { HeroClass, PokemonType } from '../assets/manifest';
import { getApiBase, syncAccountEconomy, type AccountSummary } from './authStore';
import type { QuestSummary } from './collectionApi';
import type { AchievementSummary, StoryStepSummary, WeeklyQuestItem } from './questApi';
import type {
  CandyAward,
  CaughtPokemonReward,
  LeagueDifficulty,
  PendingTowerDraft,
  RankTierInfo,
} from './metaApi';
import { serverText } from '../i18n';

export type PlayerId = 'P1' | 'P2';
export type MatchMode = 'ai' | 'pvp' | 'league' | 'tower' | 'ranked' | 'arena';
export type MatchEndReason = 'normal' | 'concede' | 'afk_auto_concede' | 'disconnect_forfeit';

export interface PartnerInfo {
  dex_id: number;
  shiny: boolean;
}

export type PartnerEmoteKind = 'greet' | 'cheer' | 'sweat' | 'think' | 'gg';

export interface PartnerEmoteEvent {
  id: number;
  player: PlayerId;
  emote: PartnerEmoteKind;
  receivedAt: number;
}

export interface PassiveEffect {
  kind: string;
  amount?: number;
  extra?: number;
  count?: number;
  card_id?: string;
  ball_card_id?: string;
  shiny?: boolean;
  max_attack?: number;
  max_health?: number;
  attack?: number;
  health?: number;
  durability?: number;
  cost_reduction?: number;
  bonus_attack?: number;
  bonus_health?: number;
  armor_gain?: number;
}

export type TargetRef = { Hero: PlayerId } | { Minion: number };

export type GamePhase =
  | 'Mulligan'
  | 'Main'
  | { GameOver: { winner: PlayerId | null } };

export interface CardInstance {
  entity_id: number;
  card_id: string;
  finish: 'Normal' | 'Golden';
  cost: number;
  owner: PlayerId;
}

export type StatusKind = 'Burn' | 'Toxic' | 'Paralyze' | 'Sleep' | 'Freeze' | 'Confuse';

export type PrimaryStatus =
  | { kind: 'Burn'; attack_penalty: number }
  | { kind: 'Toxic'; next_damage: number }
  | { kind: 'Paralyze' }
  | { kind: 'Sleep'; turns_left: number };

export interface MinionInstance {
  entity_id: number;
  card_id: string;
  owner: PlayerId;
  finish: 'Normal' | 'Golden';
  pokemon_type: PokemonType;
  attack: number;
  health: number;
  max_health: number;
  keywords: string[];
  spell_damage: number;
  divine_shield: boolean;
  stealth: boolean;
  frozen: boolean;
  status?: PrimaryStatus | null;
  confused_turns?: number;
  silenced: boolean;
  summoning_sick: boolean;
  attacks_this_turn: number;
  type_guard?: boolean;
  summon_seq: number;
}

export interface WeaponState {
  entity_id: number;
  card_id: string;
  pokemon_type: PokemonType;
  attack: number;
  durability: number;
  keywords: string[];
}

export interface HeroState {
  class: HeroClass;
  primary_type: PokemonType;
  hp: number;
  max_hp: number;
  armor: number;
  weapon: WeaponState | null;
  hero_power_used: boolean;
  type_burst_charges: number;
  attacks_this_turn: number;
  frozen: boolean;
  temp_attack?: number;
}

export interface SecretInstance {
  entity_id: number;
  card_id: string;
  owner: PlayerId;
  pokemon_type: PokemonType;
  play_seq: number;
}

export interface RedactedSecretMarker {
  owner: PlayerId;
  hero_class: HeroClass;
  pokemon_type?: PokemonType;
}

export interface RedactedPlayerState {
  id: PlayerId;
  hero: HeroState;
  mana: number;
  max_mana: number;
  overloaded_mana: number;
  next_turn_overload: number;
  deck_count: number;
  hand_count: number;
  hand?: CardInstance[];
  board: MinionInstance[];
  secrets?: SecretInstance[];
  secret_count: number;
  secret_markers: RedactedSecretMarker[];
  fatigue_counter: number;
  cards_played_this_turn: number;
  mulligan_done: boolean;
  active_passives?: PassiveEffect[];
}

export interface PendingDiscover {
  player: PlayerId;
  options: string[];
}

export interface RedactedGameState {
  viewer: PlayerId;
  phase: GamePhase;
  turn_number: number;
  active_player: PlayerId;
  players: [RedactedPlayerState, RedactedPlayerState];
  opponent_hand_count: number;
  opponent_deck_count: number;
  opponent_secret_count: number;
  pending_discover?: PendingDiscover | null;
  inverse_type_turns?: number;
  wild_entity_ids?: number[];
}

export type GameAction =
  | { Mulligan: { player: PlayerId; replace_indices: number[] } }
  | {
      PlayCard: {
        player: PlayerId;
        hand_index: number;
        target: TargetRef | null;
        position: number | null;
        choose_one_index: number | null;
        apply_type_effectiveness: boolean;
      };
    }
  | {
      Evolve: {
        player: PlayerId;
        hand_index: number;
        onto: number;
        target: TargetRef | null;
        choose_one_index: number | null;
        apply_type_effectiveness: boolean;
      };
    }
  | {
      Attack: {
        player: PlayerId;
        attacker: TargetRef;
        defender: TargetRef;
        apply_type_effectiveness: boolean;
      };
    }
  | {
      UseHeroPower: {
        player: PlayerId;
        target: TargetRef | null;
        apply_type_effectiveness: boolean;
      };
    }
  | { ActivateTypeGuard: { player: PlayerId; target: TargetRef } }
  | { ChooseDiscover: { player: PlayerId; choice_index: number } }
  | { EndTurn: { player: PlayerId } }
  | { Concede: { player: PlayerId } };

export interface ValidAction {
  action: GameAction;
  can_apply_type_effectiveness: boolean;
}

export type GameEvent = Record<string, unknown>;

export interface MatchEndReward {
  eligible: boolean;
  anti_farm_blocked: boolean;
  match_gold: number;
  quest_gold: number;
  gold_earned: number;
  new_gold_balance: number;
  match_dust?: number;
  quest_dust?: number;
  dust_earned?: number;
  new_dust_balance?: number;
  quest_updates: QuestSummary[];
  newly_completed_weekly?: WeeklyQuestItem[];
  newly_completed_story?: StoryStepSummary[];
  newly_unlocked_achievements?: AchievementSummary[];
  claimable_quests_count?: number;
}

export type MatchMetaOutcome =
  | {
      kind: 'league';
      boss_id: string;
      boss_name: string;
      difficulty: LeagueDifficulty;
      won: boolean;
      first_clear: boolean;
      badge_earned?: string | null;
      hall_of_fame_inducted: boolean;
      elite_unlocked_now: boolean;
      bonus_gold: number;
      bonus_dust: number;
      class_packs_awarded: number;
      class_pack_hero: string;
    }
  | {
      kind: 'tower';
      run_id: number;
      floor: number;
      won: boolean;
      run_finished: boolean;
      reached_standard_victory: boolean;
      endless_mode: boolean;
      run_bonus_gold: number;
      run_bonus_dust: number;
      candy_awarded?: CandyAward[];
      caught_pokemon?: CaughtPokemonReward[];
      new_ribbons?: string[];
      ribbon_class_packs_awarded?: number;
      ribbon_bonus_gold?: number;
      ribbon_bonus_dust?: number;
      bonus_reroll_granted?: boolean;
      pending_draft?: PendingTowerDraft | null;
    }
  | {
      kind: 'ranked';
      old_rp: number;
      new_rp: number;
      rp_delta: number;
      tier: RankTierInfo;
      promoted_tier?: RankTierInfo | null;
      win_streak: number;
      promotion_gold: number;
      promotion_dust: number;
    }
  | {
      kind: 'arena';
      run_id: number;
      won: boolean;
      wins: number;
      losses: number;
      run_finished: boolean;
      bonus_gold: number;
      bonus_dust: number;
      class_packs_awarded: number;
    };

export type ClientMessage =
  | { type: 'auth'; session_token: string }
  | { type: 'reconnect'; match_id?: string | null }
  | { type: 'create_room'; deck_id: number; mutators?: string[] }
  | { type: 'join_room'; room_code: string; deck_id: number }
  | { type: 'cancel_room'; room_code: string }
  | { type: 'queue_quick_match'; deck_id: number }
  | { type: 'queue_ranked_match'; deck_id: number }
  | { type: 'cancel_queue' }
  | {
      type: 'start_ai_match';
      deck_id: number;
      ai_class?: string | null;
    }
  | {
      type: 'start_league_match';
      deck_id: number;
      boss_id: string;
      difficulty: LeagueDifficulty;
    }
  | { type: 'start_tower_match'; run_id: number }
  | { type: 'queue_arena_match'; run_id: number }
  | { type: 'start_arena_ai_match'; run_id: number }
  | {
      type: 'game_action';
      match_id: string;
      action: GameAction;
      state_nonce?: number;
      client_meta?: ActionClientMeta;
    }
  | { type: 'partner_emote'; match_id: string; emote: PartnerEmoteKind }
  | { type: 'ping' };

export type ServerMessage =
  | {
      type: 'authenticated';
      account: AccountSummary;
      active_match_id?: string | null;
    }
  | {
      type: 'room_created';
      room_code: string;
      board_theme: string;
      mutators?: string[];
    }
  | {
      type: 'room_canceled';
      room_code: string;
    }
  | {
      type: 'queue_joined';
      position: number;
    }
  | {
      type: 'queue_canceled';
    }
  | {
      type: 'match_started';
      match_id: string;
      mode: MatchMode;
      your_player_id: PlayerId;
      board_theme: string;
      opponent_nickname: string;
      opponent_class: string;
      your_card_back?: string;
      opponent_card_back?: string;
      your_partner?: PartnerInfo;
      opponent_partner?: PartnerInfo;
      state_nonce?: number;
      state: RedactedGameState;
      valid_actions: ValidAction[];
    }
  | {
      type: 'match_update';
      match_id: string;
      your_player_id: PlayerId;
      state_nonce?: number;
      state: RedactedGameState;
      events: GameEvent[];
      valid_actions: ValidAction[];
    }
  | {
      type: 'match_reconnected';
      match_id: string;
      mode: MatchMode;
      your_player_id: PlayerId;
      seat: PlayerId;
      board_theme: string;
      opponent_nickname: string;
      opponent_class: string;
      your_card_back?: string;
      opponent_card_back?: string;
      your_partner?: PartnerInfo;
      opponent_partner?: PartnerInfo;
      state_nonce?: number;
      state: RedactedGameState;
      valid_actions: ValidAction[];
      turn_remaining_ms: number;
      rope_remaining_ms?: number | null;
    }
  | {
      type: 'opponent_disconnected';
      match_id: string;
      player: PlayerId;
      grace_seconds: number;
      grace_ms: number;
    }
  | {
      type: 'opponent_reconnected';
      match_id: string;
      player: PlayerId;
    }
  | {
      type: 'rope_warning';
      match_id: string;
      player: PlayerId;
      turn_number: number;
      remaining_ms: number;
      seconds_remaining: number;
    }
  | {
      type: 'turn_timed_out';
      match_id: string;
      player: PlayerId;
      turn_number: number;
      consecutive_afk_turns: number;
      auto_conceded: boolean;
    }
  | {
      type: 'match_ended';
      match_id: string;
      winner: PlayerId | null;
      reason: MatchEndReason;
      turns_played: number;
      duration_secs: number;
      reward?: MatchEndReward | null;
      meta_outcome?: MatchMetaOutcome | null;
    }
  | {
      type: 'partner_emote';
      match_id: string;
      player: PlayerId;
      emote: PartnerEmoteKind;
    }
  | {
      type: 'error';
      code: string;
      message: string;
    }
  | {
      type: 'pong';
    };

export type ConnectionStatus =
  | 'disconnected'
  | 'connecting'
  | 'authenticating'
  | 'authenticated'
  | 'reconnecting'
  | 'auth_failed';

export type LobbyStatus =
  | { kind: 'idle' }
  | { kind: 'room_waiting'; roomCode: string; boardTheme: string; mutators?: string[] }
  | { kind: 'queueing'; position: number }
  | { kind: 'in_match'; matchId: string };

export interface OpponentDisconnectState {
  player: PlayerId;
  graceSeconds: number;
  graceMs: number;
  disconnectedAt: number;
}

export interface RopeState {
  player: PlayerId;
  turnNumber: number;
  remainingMs: number;
  secondsRemaining: number;
  receivedAt: number;
}

export interface TurnTimeoutState {
  player: PlayerId;
  turnNumber: number;
  consecutiveAfkTurns: number;
  autoConceded: boolean;
}

export interface MatchEndState {
  winner: PlayerId | null;
  reason: MatchEndReason;
  turnsPlayed: number;
  durationSecs: number;
  reward: MatchEndReward | null;
  metaOutcome?: MatchMetaOutcome | null;
}

export interface ActiveMatchState {
  matchId: string;
  mode: MatchMode;
  yourPlayerId: PlayerId;
  boardTheme: string;
  opponentNickname: string;
  opponentClass: string;
  yourCardBack?: string;
  opponentCardBack?: string;
  yourPartner?: PartnerInfo;
  opponentPartner?: PartnerInfo;
  lastPartnerEmote?: PartnerEmoteEvent | null;
  stateNonce?: number;
  state: RedactedGameState;
  validActions: ValidAction[];
  lastEvents: GameEvent[];
  eventLog: GameEvent[];
  turnRemainingMs: number | null;
  rope: RopeState | null;
  opponentDisconnected: OpponentDisconnectState | null;
  lastTurnTimeout: TurnTimeoutState | null;
  ended: MatchEndState | null;
  reconnectSeq?: number;
  lastUpdatedAt: number;
}

export interface MatchClientError {
  code: string;
  message: string;
  timestamp: number;
}

export interface MatchClientSnapshot {
  connectionStatus: ConnectionStatus;
  lobbyStatus: LobbyStatus;
  activeMatchId: string | null;
  activeMatch: ActiveMatchState | null;
  lastError: MatchClientError | null;
  reconnectAttempt: number;
  nextRetryInMs: number | null;
  reconnectDeadlineAt: number | null;
  lastPongAt: number | null;
}

export interface WebSocketLike {
  readonly readyState: number;
  onopen: ((ev: unknown) => void) | null;
  onmessage: ((ev: { data: unknown }) => void) | null;
  onerror: ((ev: unknown) => void) | null;
  onclose: ((ev: unknown) => void) | null;
  send(data: string): void;
  close(code?: number, reason?: string): void;
}

export type WebSocketConstructor = new (url: string) => WebSocketLike;

export interface MatchClientOptions {
  wsUrl?: string;
  WebSocketImpl?: WebSocketConstructor;
  baseBackoffMs?: number;
  maxBackoffMs?: number;
  graceWindowMs?: number;
  pingIntervalMs?: number;
  now?: () => number;
  syncEconomy?: boolean;
}

export type ValidTargetSource =
  | { kind: 'play_card'; handIndex: number; chooseOneIndex?: number }
  | { kind: 'evolve'; handIndex: number; onto: number }
  | { kind: 'attack'; attacker: TargetRef }
  | { kind: 'hero_power' }
  | { kind: 'type_guard' };

export const DEFAULT_BASE_BACKOFF_MS = 500;
export const DEFAULT_MAX_BACKOFF_MS = 8_000;
export const DEFAULT_RECONNECT_GRACE_MS = 60_000;
export const DEFAULT_PING_INTERVAL_MS = 20_000;

const WS_OPEN = 1;
const MAX_EVENT_LOG = 120;
const FATAL_AUTH_ERROR_CODES = new Set(['invalid_session', 'unauthenticated']);
const NO_RECONNECT_ERROR_CODES = new Set(['connection_replaced', 'account_suspended']);

export function targetsEqual(a: TargetRef | null | undefined, b: TargetRef | null | undefined): boolean {
  if (!a || !b) return false;
  if ('Hero' in a && 'Hero' in b) {
    return a.Hero === b.Hero;
  }
  if ('Minion' in a && 'Minion' in b) {
    return a.Minion === b.Minion;
  }
  return false;
}

function targetKey(target: TargetRef): string {
  return 'Hero' in target ? `Hero:${target.Hero}` : `Minion:${target.Minion}`;
}

export function canPlayCard(validActions: readonly ValidAction[], handIndex: number): boolean {
  return validActions.some(
    (va) =>
      ('PlayCard' in va.action && va.action.PlayCard.hand_index === handIndex) ||
      ('Evolve' in va.action && va.action.Evolve.hand_index === handIndex),
  );
}

/** Entity ids of the friendly minions this hand card can evolve. */
export function evolveBasesFor(validActions: readonly ValidAction[], handIndex: number): number[] {
  const bases = new Set<number>();
  for (const { action } of validActions) {
    if ('Evolve' in action && action.Evolve.hand_index === handIndex) bases.add(action.Evolve.onto);
  }
  return [...bases];
}

export function canAttackWith(validActions: readonly ValidAction[], attacker: TargetRef): boolean {
  return validActions.some(
    (va) => 'Attack' in va.action && targetsEqual(va.action.Attack.attacker, attacker),
  );
}

export function canUseHeroPower(validActions: readonly ValidAction[]): boolean {
  return validActions.some((va) => 'UseHeroPower' in va.action);
}

export function canActivateTypeGuard(validActions: readonly ValidAction[]): boolean {
  return validActions.some((va) => 'ActivateTypeGuard' in va.action);
}

export function canEndTurn(validActions: readonly ValidAction[]): boolean {
  return validActions.some((va) => 'EndTurn' in va.action);
}

export function validTargetsFor(
  validActions: readonly ValidAction[],
  source: ValidTargetSource,
): TargetRef[] {
  const seen = new Set<string>();
  const targets: TargetRef[] = [];

  const pushUnique = (target: TargetRef | null | undefined) => {
    if (!target) return;
    const key = targetKey(target);
    if (!seen.has(key)) {
      seen.add(key);
      targets.push(target);
    }
  };

  for (const va of validActions) {
    if (source.kind === 'play_card' && 'PlayCard' in va.action) {
      const payload = va.action.PlayCard;
      if (payload.hand_index !== source.handIndex) continue;
      if (
        source.chooseOneIndex !== undefined &&
        payload.choose_one_index !== source.chooseOneIndex
      ) {
        continue;
      }
      pushUnique(payload.target);
    } else if (source.kind === 'evolve' && 'Evolve' in va.action) {
      const payload = va.action.Evolve;
      if (payload.hand_index === source.handIndex && payload.onto === source.onto) {
        pushUnique(payload.target);
      }
    } else if (source.kind === 'attack' && 'Attack' in va.action) {
      const payload = va.action.Attack;
      if (targetsEqual(payload.attacker, source.attacker)) {
        pushUnique(payload.defender);
      }
    } else if (source.kind === 'hero_power' && 'UseHeroPower' in va.action) {
      pushUnique(va.action.UseHeroPower.target);
    } else if (source.kind === 'type_guard' && 'ActivateTypeGuard' in va.action) {
      pushUnique(va.action.ActivateTypeGuard.target);
    }
  }

  return targets;
}

export function buildWebSocketUrl(explicitUrl?: string): string {
  if (explicitUrl) {
    return explicitUrl;
  }
  const apiBase = getApiBase();
  if (apiBase) {
    const wsBase = apiBase.replace(/^http/i, 'ws').replace(/\/+$/, '');
    return `${wsBase}/ws`;
  }
  if (typeof window !== 'undefined' && window.location?.host) {
    const protocol = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
    return `${protocol}//${window.location.host}/ws`;
  }
  return 'ws://127.0.0.1:8787/ws';
}

export function computeBackoffDelayMs(
  attempt: number,
  baseMs: number = DEFAULT_BASE_BACKOFF_MS,
  maxMs: number = DEFAULT_MAX_BACKOFF_MS,
): number {
  const clampedAttempt = Math.max(0, attempt);
  return Math.min(maxMs, baseMs * Math.pow(2, clampedAttempt));
}

function normalizeRedactedPlayer(player: RedactedPlayerState): RedactedPlayerState {
  return {
    ...player,
    hand: Array.isArray(player.hand) ? player.hand : [],
    secrets: Array.isArray(player.secrets) ? player.secrets : [],
    board: Array.isArray(player.board) ? player.board : [],
    secret_markers: Array.isArray(player.secret_markers) ? player.secret_markers : [],
  };
}

function normalizeRedactedState(raw: RedactedGameState): RedactedGameState {
  return {
    ...raw,
    players: [
      normalizeRedactedPlayer(raw.players[0]),
      normalizeRedactedPlayer(raw.players[1]),
    ],
    pending_discover: raw.pending_discover ?? null,
  };
}

function createInitialSnapshot(): MatchClientSnapshot {
  return {
    connectionStatus: 'disconnected',
    lobbyStatus: { kind: 'idle' },
    activeMatchId: null,
    activeMatch: null,
    lastError: null,
    reconnectAttempt: 0,
    nextRetryInMs: null,
    reconnectDeadlineAt: null,
    lastPongAt: null,
  };
}

export class MatchClient {
  private readonly options: Required<
    Pick<
      MatchClientOptions,
      'baseBackoffMs' | 'maxBackoffMs' | 'graceWindowMs' | 'pingIntervalMs' | 'now' | 'syncEconomy'
    >
  > & {
    wsUrl?: string;
    WebSocketImpl?: WebSocketConstructor;
  };

  private snapshot: MatchClientSnapshot = createInitialSnapshot();
  private listeners = new Set<() => void>();
  private socket: WebSocketLike | null = null;
  private sessionToken: string | null = null;
  private manualDisconnect = true;
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private pingTimer: ReturnType<typeof setInterval> | null = null;
  private pendingFrames: ClientMessage[] = [];

  constructor(options: MatchClientOptions = {}) {
    this.options = {
      wsUrl: options.wsUrl,
      WebSocketImpl: options.WebSocketImpl,
      baseBackoffMs: options.baseBackoffMs ?? DEFAULT_BASE_BACKOFF_MS,
      maxBackoffMs: options.maxBackoffMs ?? DEFAULT_MAX_BACKOFF_MS,
      graceWindowMs: options.graceWindowMs ?? DEFAULT_RECONNECT_GRACE_MS,
      pingIntervalMs: options.pingIntervalMs ?? DEFAULT_PING_INTERVAL_MS,
      now: options.now ?? (() => Date.now()),
      syncEconomy: options.syncEconomy ?? true,
    };
  }

  getSnapshot = (): MatchClientSnapshot => this.snapshot;

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  private emit(): void {
    for (const listener of this.listeners) {
      listener();
    }
  }

  private setSnapshot(patch: Partial<MatchClientSnapshot>): void {
    this.snapshot = { ...this.snapshot, ...patch };
    this.emit();
  }

  connect(sessionToken: string): void {
    const trimmed = sessionToken.trim();
    if (!trimmed) return;

    if (
      this.sessionToken === trimmed &&
      this.socket !== null &&
      (this.snapshot.connectionStatus === 'connecting' ||
        this.snapshot.connectionStatus === 'authenticating' ||
        this.snapshot.connectionStatus === 'authenticated')
    ) {
      return;
    }

    this.clearTimers();
    this.detachAndCloseSocket();

    this.sessionToken = trimmed;
    this.manualDisconnect = false;
    this.setSnapshot({
      connectionStatus: 'connecting',
      reconnectAttempt: 0,
      nextRetryInMs: null,
      reconnectDeadlineAt: null,
      lastError: null,
    });

    this.openSocket();
  }

  disconnect(resetMatchState: boolean = false): void {
    this.manualDisconnect = true;
    this.sessionToken = null;
    this.pendingFrames = [];
    this.clearTimers();
    this.detachAndCloseSocket();

    if (resetMatchState) {
      this.snapshot = createInitialSnapshot();
      this.emit();
    } else {
      this.setSnapshot({
        connectionStatus: 'disconnected',
        reconnectAttempt: 0,
        nextRetryInMs: null,
        reconnectDeadlineAt: null,
      });
    }
  }

  clearError(): void {
    if (this.snapshot.lastError !== null) {
      this.setSnapshot({ lastError: null });
    }
  }

  clearEndedMatch(): void {
    if (this.snapshot.activeMatch?.ended) {
      this.setSnapshot({
        activeMatch: null,
        activeMatchId: null,
        lobbyStatus: { kind: 'idle' },
      });
    }
  }

  createRoom(deckId: number, mutators: string[] = []): boolean {
    return this.sendOrQueue({
      type: 'create_room',
      deck_id: deckId,
      ...(mutators.length > 0 ? { mutators } : {}),
    });
  }

  joinRoom(roomCode: string, deckId: number): boolean {
    const normalized = roomCode.trim().toUpperCase();
    return this.sendOrQueue({
      type: 'join_room',
      room_code: normalized,
      deck_id: deckId,
    });
  }

  cancelRoom(roomCode?: string): boolean {
    const code =
      roomCode ??
      (this.snapshot.lobbyStatus.kind === 'room_waiting'
        ? this.snapshot.lobbyStatus.roomCode
        : '');
    if (!code) return false;
    return this.sendOrQueue({
      type: 'cancel_room',
      room_code: code.trim().toUpperCase(),
    });
  }

  queueQuickMatch(deckId: number): boolean {
    return this.sendOrQueue({
      type: 'queue_quick_match',
      deck_id: deckId,
    });
  }

  cancelQueue(): boolean {
    return this.sendOrQueue({ type: 'cancel_queue' });
  }

  queueRankedMatch(deckId: number): boolean {
    return this.sendOrQueue({
      type: 'queue_ranked_match',
      deck_id: deckId,
    });
  }

  startAiMatch(deckId: number, aiClass?: string | null): boolean {
    return this.sendOrQueue({
      type: 'start_ai_match',
      deck_id: deckId,
      ...(aiClass ? { ai_class: aiClass } : {}),
    });
  }

  startLeagueMatch(
    deckId: number,
    bossId: string,
    difficulty: LeagueDifficulty = 'normal',
  ): boolean {
    return this.sendOrQueue({
      type: 'start_league_match',
      deck_id: deckId,
      boss_id: bossId,
      difficulty,
    });
  }

  startTowerMatch(runId: number): boolean {
    return this.sendOrQueue({
      type: 'start_tower_match',
      run_id: runId,
    });
  }

  queueArenaMatch(runId: number): boolean {
    return this.sendOrQueue({
      type: 'queue_arena_match',
      run_id: runId,
    });
  }

  startArenaAiMatch(runId: number): boolean {
    return this.sendOrQueue({
      type: 'start_arena_ai_match',
      run_id: runId,
    });
  }

  requestReconnect(matchId?: string | null): boolean {
    return this.sendOrQueue({
      type: 'reconnect',
      match_id: matchId ?? this.snapshot.activeMatchId ?? null,
    });
  }

  sendAction(action: GameAction, gestureMeta?: GestureMeta | ActionClientMeta): boolean {
    const matchId = this.snapshot.activeMatch?.matchId ?? this.snapshot.activeMatchId;
    if (!matchId) {
      this.setSnapshot({
        lastError: {
          code: 'no_active_match',
          message: serverText('No active match to send an action to.'),
          timestamp: this.options.now(),
        },
      });
      return false;
    }
    const stateNonce = this.snapshot.activeMatch?.stateNonce;
    const clientMeta = matchInputTelemetry.consumeActionMeta(gestureMeta);
    return this.sendOrQueue({
      type: 'game_action',
      match_id: matchId,
      action,
      ...(typeof stateNonce === 'number' ? { state_nonce: stateNonce } : {}),
      ...(clientMeta ? { client_meta: clientMeta } : {}),
    });
  }

  sendPartnerEmote(emote: PartnerEmoteKind): boolean {
    const matchId = this.snapshot.activeMatch?.matchId ?? this.snapshot.activeMatchId;
    if (!matchId) {
      return false;
    }
    return this.sendOrQueue({
      type: 'partner_emote',
      match_id: matchId,
      emote,
    });
  }

  sendPing(): boolean {
    if (this.snapshot.connectionStatus !== 'authenticated') return false;
    return this.sendRaw({ type: 'ping' });
  }

  private resolveWebSocketCtor(): WebSocketConstructor | null {
    if (this.options.WebSocketImpl) {
      return this.options.WebSocketImpl;
    }
    if (typeof WebSocket !== 'undefined') {
      return WebSocket as unknown as WebSocketConstructor;
    }
    return null;
  }

  private openSocket(): void {
    const WsCtor = this.resolveWebSocketCtor();
    if (!WsCtor || !this.sessionToken) {
      this.setSnapshot({
        connectionStatus: 'disconnected',
        lastError: {
          code: 'ws_unavailable',
          message: serverText('WebSocket is not available in this environment.'),
          timestamp: this.options.now(),
        },
      });
      return;
    }

    // Security invariant: NEVER append session_token or secret_key to the WebSocket URL.
    const url = buildWebSocketUrl(this.options.wsUrl);
    const ws = new WsCtor(url);
    this.socket = ws;

    ws.onopen = () => {
      if (this.socket !== ws || !this.sessionToken) return;
      this.setSnapshot({ connectionStatus: 'authenticating' });
      // Mandatory first frame: JSON auth handshake with session_token.
      this.sendRaw({ type: 'auth', session_token: this.sessionToken });
    };

    ws.onmessage = (event) => {
      if (this.socket !== ws) return;
      if (typeof event.data !== 'string') return;
      try {
        const msg = JSON.parse(event.data) as ServerMessage;
        this.handleServerMessage(msg);
      } catch {
        this.setSnapshot({
          lastError: {
            code: 'invalid_server_frame',
            message: serverText('Received malformed JSON frame from Pokestone server.'),
            timestamp: this.options.now(),
          },
        });
      }
    };

    ws.onerror = () => {
      // Wait for onclose to drive exponential-backoff reconnect cleanly.
    };

    ws.onclose = () => {
      if (this.socket !== ws) return;
      this.socket = null;
      this.clearPingTimer();

      if (this.manualDisconnect || this.snapshot.connectionStatus === 'auth_failed') {
        if (this.snapshot.connectionStatus !== 'auth_failed') {
          this.setSnapshot({ connectionStatus: 'disconnected' });
        }
        return;
      }

      this.scheduleReconnect();
    };
  }

  private scheduleReconnect(): void {
    const now = this.options.now();
    const deadline =
      this.snapshot.reconnectDeadlineAt ?? now + this.options.graceWindowMs;

    if (now >= deadline) {
      this.setSnapshot({
        connectionStatus: 'disconnected',
        nextRetryInMs: null,
        lastError: {
          code: 'reconnect_timeout',
          message: serverText('Lost connection to the Pokestone League server beyond the 60s reconnect window.'),
          timestamp: now,
        },
      });
      return;
    }

    const attempt = this.snapshot.reconnectAttempt;
    const delayMs = computeBackoffDelayMs(
      attempt,
      this.options.baseBackoffMs,
      this.options.maxBackoffMs,
    );
    const boundedDelay = Math.max(0, Math.min(delayMs, deadline - now));

    this.setSnapshot({
      connectionStatus: 'reconnecting',
      reconnectAttempt: attempt + 1,
      nextRetryInMs: boundedDelay,
      reconnectDeadlineAt: deadline,
    });

    this.clearReconnectTimer();
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null;
      if (this.manualDisconnect || !this.sessionToken) return;
      this.openSocket();
    }, boundedDelay);
  }

  private startPingTimer(): void {
    this.clearPingTimer();
    if (this.options.pingIntervalMs <= 0) return;
    this.pingTimer = setInterval(() => {
      this.sendPing();
    }, this.options.pingIntervalMs);
  }

  private clearReconnectTimer(): void {
    if (this.reconnectTimer !== null) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
  }

  private clearPingTimer(): void {
    if (this.pingTimer !== null) {
      clearInterval(this.pingTimer);
      this.pingTimer = null;
    }
  }

  private clearTimers(): void {
    this.clearReconnectTimer();
    this.clearPingTimer();
  }

  private detachAndCloseSocket(): void {
    if (!this.socket) return;
    const ws = this.socket;
    this.socket = null;
    ws.onopen = null;
    ws.onmessage = null;
    ws.onerror = null;
    ws.onclose = null;
    try {
      ws.close(1000, 'client_disconnect');
    } catch {
      // Ignore close errors on already-closed sockets.
    }
  }

  private sendRaw(frame: ClientMessage): boolean {
    if (!this.socket || this.socket.readyState !== WS_OPEN) {
      return false;
    }
    try {
      this.socket.send(JSON.stringify(frame));
      return true;
    } catch {
      return false;
    }
  }

  private sendOrQueue(frame: ClientMessage): boolean {
    if (this.snapshot.connectionStatus === 'authenticated' && this.sendRaw(frame)) {
      return true;
    }
    if (
      this.snapshot.connectionStatus === 'connecting' ||
      this.snapshot.connectionStatus === 'authenticating' ||
      this.snapshot.connectionStatus === 'reconnecting'
    ) {
      this.pendingFrames.push(frame);
      return true;
    }
    return false;
  }

  private flushPendingFrames(): void {
    if (this.pendingFrames.length === 0) return;
    const queued = this.pendingFrames;
    this.pendingFrames = [];
    for (const frame of queued) {
      this.sendRaw(frame);
    }
  }

  private handleServerMessage(msg: ServerMessage): void {
    const now = this.options.now();

    switch (msg.type) {
      case 'authenticated': {
        if (this.options.syncEconomy && msg.account) {
          syncAccountEconomy({
            gold: msg.account.gold,
            ...(typeof msg.account.dust === 'number' ? { dust: msg.account.dust } : {}),
            welcome_packs_remaining: msg.account.welcome_packs_remaining,
            pity_counter: msg.account.pity_counter,
            ...(msg.account.equipped_title ? { equipped_title: msg.account.equipped_title } : {}),
            ...(msg.account.equipped_card_back
              ? { equipped_card_back: msg.account.equipped_card_back }
              : {}),
            ...(typeof msg.account.equipped_partner_dex_id === 'number' &&
            msg.account.equipped_partner_dex_id > 0
              ? { equipped_partner_dex_id: msg.account.equipped_partner_dex_id }
              : {}),
            ...(typeof msg.account.equipped_partner_shiny === 'boolean'
              ? { equipped_partner_shiny: msg.account.equipped_partner_shiny }
              : {}),
          });
        }
        const activeMatchId = msg.active_match_id ?? null;
        this.setSnapshot({
          connectionStatus: 'authenticated',
          activeMatchId,
          reconnectAttempt: 0,
          nextRetryInMs: null,
          reconnectDeadlineAt: null,
          lastError: null,
        });
        this.startPingTimer();
        this.flushPendingFrames();
        break;
      }

      case 'room_created': {
        this.setSnapshot({
          lobbyStatus: {
            kind: 'room_waiting',
            roomCode: msg.room_code,
            boardTheme: msg.board_theme,
            ...(msg.mutators && msg.mutators.length > 0 ? { mutators: msg.mutators } : {}),
          },
          lastError: null,
        });
        break;
      }

      case 'room_canceled': {
        this.setSnapshot({
          lobbyStatus: { kind: 'idle' },
          lastError: null,
        });
        break;
      }

      case 'queue_joined': {
        this.setSnapshot({
          lobbyStatus: {
            kind: 'queueing',
            position: msg.position,
          },
          lastError: null,
        });
        break;
      }

      case 'queue_canceled': {
        this.setSnapshot({
          lobbyStatus: { kind: 'idle' },
          lastError: null,
        });
        break;
      }

      case 'match_started': {
        const activeMatch: ActiveMatchState = {
          matchId: msg.match_id,
          mode: msg.mode,
          yourPlayerId: msg.your_player_id,
          boardTheme: msg.board_theme,
          opponentNickname: serverText(msg.opponent_nickname),
          opponentClass: msg.opponent_class,
          ...(msg.your_card_back ? { yourCardBack: msg.your_card_back } : {}),
          ...(msg.opponent_card_back ? { opponentCardBack: msg.opponent_card_back } : {}),
          ...(msg.your_partner ? { yourPartner: msg.your_partner } : {}),
          ...(msg.opponent_partner ? { opponentPartner: msg.opponent_partner } : {}),
          lastPartnerEmote: null,
          ...(typeof msg.state_nonce === 'number' ? { stateNonce: msg.state_nonce } : {}),
          state: normalizeRedactedState(msg.state),
          validActions: msg.valid_actions,
          lastEvents: [],
          eventLog: [],
          turnRemainingMs: null,
          rope: null,
          opponentDisconnected: null,
          lastTurnTimeout: null,
          ended: null,
          lastUpdatedAt: now,
        };
        this.setSnapshot({
          lobbyStatus: { kind: 'in_match', matchId: msg.match_id },
          activeMatchId: msg.match_id,
          activeMatch,
          lastError: null,
        });
        break;
      }

      case 'match_reconnected': {
        // `rope_remaining_ms` counts down to the warning. The rope burns only once it reaches zero.
        const rope: RopeState | null =
          msg.rope_remaining_ms === 0 && typeof msg.turn_remaining_ms === 'number'
            ? {
                player: msg.state.active_player,
                turnNumber: msg.state.turn_number,
                remainingMs: msg.turn_remaining_ms,
                secondsRemaining: Math.ceil(msg.turn_remaining_ms / 1000),
                receivedAt: now,
              }
            : null;
        const prevEvents =
          this.snapshot.activeMatch?.matchId === msg.match_id
            ? this.snapshot.activeMatch.eventLog
            : [];
        const prevReconnectSeq =
          this.snapshot.activeMatch?.matchId === msg.match_id
            ? (this.snapshot.activeMatch.reconnectSeq ?? 0)
            : 0;
        const activeMatch: ActiveMatchState = {
          matchId: msg.match_id,
          mode: msg.mode,
          yourPlayerId: msg.your_player_id,
          boardTheme: msg.board_theme,
          opponentNickname: serverText(msg.opponent_nickname),
          opponentClass: msg.opponent_class,
          ...(msg.your_card_back ? { yourCardBack: msg.your_card_back } : {}),
          ...(msg.opponent_card_back ? { opponentCardBack: msg.opponent_card_back } : {}),
          ...(msg.your_partner ? { yourPartner: msg.your_partner } : {}),
          ...(msg.opponent_partner ? { opponentPartner: msg.opponent_partner } : {}),
          lastPartnerEmote: this.snapshot.activeMatch?.lastPartnerEmote ?? null,
          ...(typeof msg.state_nonce === 'number' ? { stateNonce: msg.state_nonce } : {}),
          state: normalizeRedactedState(msg.state),
          validActions: msg.valid_actions,
          lastEvents: [],
          eventLog: prevEvents,
          turnRemainingMs: msg.turn_remaining_ms,
          rope,
          opponentDisconnected: null,
          lastTurnTimeout: null,
          ended: null,
          reconnectSeq: prevReconnectSeq + 1,
          lastUpdatedAt: now,
        };
        this.setSnapshot({
          lobbyStatus: { kind: 'in_match', matchId: msg.match_id },
          activeMatchId: msg.match_id,
          activeMatch,
          lastError: null,
        });
        break;
      }

      case 'match_update': {
        const current = this.snapshot.activeMatch;
        if (!current || current.matchId !== msg.match_id) {
          break;
        }
        const nextState = normalizeRedactedState(msg.state);
        const turnChanged =
          nextState.turn_number !== current.state.turn_number ||
          nextState.active_player !== current.state.active_player;
        const combinedLog = [...current.eventLog, ...msg.events];
        const trimmedLog =
          combinedLog.length > MAX_EVENT_LOG
            ? combinedLog.slice(combinedLog.length - MAX_EVENT_LOG)
            : combinedLog;

        this.setSnapshot({
          activeMatch: {
            ...current,
            yourPlayerId: msg.your_player_id,
            ...(typeof msg.state_nonce === 'number' ? { stateNonce: msg.state_nonce } : {}),
            state: nextState,
            validActions: msg.valid_actions,
            lastEvents: msg.events,
            eventLog: trimmedLog,
            rope: turnChanged ? null : current.rope,
            lastUpdatedAt: now,
          },
        });
        break;
      }

      case 'partner_emote': {
        const current = this.snapshot.activeMatch;
        if (!current || current.matchId !== msg.match_id) break;
        const nextId = (current.lastPartnerEmote?.id ?? 0) + 1;
        this.setSnapshot({
          activeMatch: {
            ...current,
            lastPartnerEmote: {
              id: nextId,
              player: msg.player,
              emote: msg.emote,
              receivedAt: now,
            },
          },
        });
        break;
      }

      case 'opponent_disconnected': {
        const current = this.snapshot.activeMatch;
        if (!current || current.matchId !== msg.match_id) break;
        this.setSnapshot({
          activeMatch: {
            ...current,
            lastEvents: [],
            opponentDisconnected: {
              player: msg.player,
              graceSeconds: msg.grace_seconds,
              graceMs: msg.grace_ms,
              disconnectedAt: now,
            },
            lastUpdatedAt: now,
          },
        });
        break;
      }

      case 'opponent_reconnected': {
        const current = this.snapshot.activeMatch;
        if (!current || current.matchId !== msg.match_id) break;
        this.setSnapshot({
          activeMatch: {
            ...current,
            lastEvents: [],
            opponentDisconnected: null,
            lastUpdatedAt: now,
          },
        });
        break;
      }

      case 'rope_warning': {
        const current = this.snapshot.activeMatch;
        if (!current || current.matchId !== msg.match_id) break;
        this.setSnapshot({
          activeMatch: {
            ...current,
            lastEvents: [],
            rope: {
              player: msg.player,
              turnNumber: msg.turn_number,
              remainingMs: msg.remaining_ms,
              secondsRemaining: msg.seconds_remaining,
              receivedAt: now,
            },
            lastUpdatedAt: now,
          },
        });
        break;
      }

      case 'turn_timed_out': {
        const current = this.snapshot.activeMatch;
        if (!current || current.matchId !== msg.match_id) break;
        this.setSnapshot({
          activeMatch: {
            ...current,
            lastEvents: [],
            rope: null,
            lastTurnTimeout: {
              player: msg.player,
              turnNumber: msg.turn_number,
              consecutiveAfkTurns: msg.consecutive_afk_turns,
              autoConceded: msg.auto_conceded,
            },
            lastUpdatedAt: now,
          },
        });
        break;
      }

      case 'match_ended': {
        if (this.options.syncEconomy && msg.reward) {
          syncAccountEconomy({
            gold: msg.reward.new_gold_balance,
            ...(typeof msg.reward.new_dust_balance === 'number'
              ? { dust: msg.reward.new_dust_balance }
              : {}),
            ...(typeof msg.reward.claimable_quests_count === 'number'
              ? { claimable_quests_count: msg.reward.claimable_quests_count }
              : {}),
            ...(msg.meta_outcome?.kind === 'ranked'
              ? { ranked_rp: msg.meta_outcome.new_rp }
              : {}),
          });
        }
        const current = this.snapshot.activeMatch;
        if (!current || current.matchId !== msg.match_id) {
          this.setSnapshot({
            activeMatchId: null,
            lobbyStatus: { kind: 'idle' },
          });
          break;
        }
        this.setSnapshot({
          activeMatchId: null,
          activeMatch: {
            ...current,
            validActions: [],
            rope: null,
            opponentDisconnected: null,
            ended: {
              winner: msg.winner,
              reason: msg.reason,
              turnsPlayed: msg.turns_played,
              durationSecs: msg.duration_secs,
              reward: msg.reward ?? null,
              metaOutcome: msg.meta_outcome ?? null,
            },
            lastUpdatedAt: now,
          },
        });
        break;
      }

      case 'error': {
        const isFatalAuth = FATAL_AUTH_ERROR_CODES.has(msg.code);
        const stopReconnect = NO_RECONNECT_ERROR_CODES.has(msg.code);
        if (stopReconnect) {
          this.manualDisconnect = true;
          this.clearReconnectTimer();
        }
        this.setSnapshot({
          ...(isFatalAuth
            ? { connectionStatus: 'auth_failed' as const }
            : stopReconnect
              ? { connectionStatus: 'disconnected' as const }
              : {}),
          lastError: {
            code: msg.code,
            message: serverText(msg.message),
            timestamp: now,
          },
        });
        if (msg.code === 'stale_state_nonce' && this.snapshot.activeMatchId) {
          this.requestReconnect(this.snapshot.activeMatchId);
        }
        break;
      }

      case 'pong': {
        this.setSnapshot({ lastPongAt: now });
        break;
      }
    }
  }
}

export const matchClient = new MatchClient();

export function useMatchClient(client: MatchClient = matchClient): MatchClientSnapshot {
  return useSyncExternalStore(client.subscribe, client.getSnapshot, client.getSnapshot);
}
