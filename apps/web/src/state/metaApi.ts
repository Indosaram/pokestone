import {
  getApiBase,
  getAuthState,
  handleAccountSuspended,
  handleSessionExpired,
} from './authStore';
import { serverText } from '../i18n';
import { CollectionApiError } from './collectionApi';

export type LeagueDifficulty = 'normal' | 'elite';

export interface LeagueBossStatus {
  id: string;
  region?: string;
  order: number;
  trainer_name: string;
  title: string;
  hero_class: string;
  board_theme: string;
  badge_key?: string | null;
  badge_name?: string | null;
  is_champion: boolean;
  normal_gimmick: string;
  elite_gimmick: string;
  normal_unlocked: boolean;
  normal_cleared: boolean;
  normal_clears: number;
  normal_best_turns: number;
  elite_unlocked: boolean;
  elite_cleared: boolean;
  elite_clears: number;
  elite_best_turns: number;
  normal_first_reward_gold: number;
  normal_first_reward_dust: number;
  normal_first_reward_packs: number;
  elite_first_reward_gold: number;
  elite_first_reward_dust: number;
  elite_first_reward_packs: number;
}

export interface HallOfFameEntry {
  id: number;
  difficulty: LeagueDifficulty;
  hero_class: string;
  deck_name: string;
  turns: number;
  cleared_at: number;
}

export interface LeagueStatusResponse {
  bosses: LeagueBossStatus[];
  normal_badges: number;
  elite_badges: number;
  elite_unlocked: boolean;
  hall_of_fame_classes: string[];
  hall_of_fame: HallOfFameEntry[];
}

export interface TowerRelicDef {
  id: string;
  item_key: string;
  name: string;
  description: string;
  tier?: 'great' | 'ultra' | 'rogue' | 'master' | string;
}

export interface CaughtPokemonReward {
  card_id: string;
  name: string;
  shiny: boolean;
  added_to_collection: boolean;
  added_to_run_deck: boolean;
  candy_awarded: number;
  refund_gold: number;
  refund_dust: number;
}

export interface CandyAward {
  card_id: string;
  name: string;
  amount: number;
}

export interface StarterPassiveDef {
  name: string;
  description: string;
  effect: Record<string, unknown>;
}

export interface StarterMasteryEntry {
  card_id: string;
  name: string;
  dex_id: number;
  hero_class: string;
  rarity: string;
  cost: number;
  owned: boolean;
  golden_owned: boolean;
  base_points: number;
  effective_points: number;
  cost_reductions: number;
  max_cost_reductions: number;
  next_cost_reduction_candy?: number | null;
  candy: number;
  passive_unlocked: boolean;
  passive_unlock_candy: number;
  passive: StarterPassiveDef;
  shiny_awaken_candy: number;
  can_awaken_shiny: boolean;
  shiny_luck_bonus: number;
  tower_ribbon: boolean;
  tower_clears: number;
}

export type MasteryUpgradeAction = 'reduce_cost' | 'unlock_passive' | 'awaken_shiny';

export interface UpgradeMasteryResponse {
  entry: StarterMasteryEntry;
}

export interface TowerCardBucket {
  title: string;
  cards: string[];
  tier?: 'poke' | 'great' | 'ultra' | 'rogue' | 'master' | string;
  upgraded_by_luck?: boolean;
  shiny_slot?: number | null;
}

export interface PendingTowerDraft {
  cleared_floor: number;
  card_buckets: TowerCardBucket[];
  relic_choices: TowerRelicDef[];
  milestone_victory_reached: boolean;
  reroll_count?: number;
  relic_upgraded_by_luck?: boolean;
  bonus_reroll_granted?: boolean;
}

export interface TowerRunSummary {
  id: number;
  hero_class: string;
  run_kind?: string;
  daily_key?: string | null;
  status: 'active' | 'awaiting_draft' | 'awaiting_endless_choice' | 'completed' | 'abandoned';
  floor: number;
  highest_floor_cleared: number;
  endless_mode: boolean;
  deck: string[];
  shiny_indices?: number[];
  starters?: string[];
  luck_score?: number;
  luck_tier?: string;
  rerolls_remaining?: number;
  active_starter_passives?: StarterPassiveDef[];
  relics: string[];
  pending_draft?: PendingTowerDraft | null;
  wins: number;
  reward_gold: number;
  reward_dust: number;
  next_opponent_name: string;
  next_opponent_class: string;
  next_opponent_hp: number;
  next_opponent_theme: string;
  created_at: number;
  updated_at: number;
}

export interface DailyTowerLeaderboardRow {
  rank: number;
  nickname: string;
  hero_class: string;
  highest_floor: number;
  wins: number;
  endless_mode: boolean;
}

export interface DailyTowerLeaderboardResponse {
  daily_key: string;
  entries: DailyTowerLeaderboardRow[];
}

export interface TowerStatusResponse {
  active_run: TowerRunSummary | null;
  best_floor: number;
  total_clears: number;
  endless_best_floor: number;
  daily_key_today?: string;
  daily_best_floor_today?: number;
  recent_runs: TowerRunSummary[];
  relic_catalog: TowerRelicDef[];
  starter_budget?: number;
  max_starters?: number;
  total_ribbons?: number;
  total_ribbon_species?: number;
  starter_mastery?: StarterMasteryEntry[];
}

export interface ArenaDraftOption {
  title: string;
  cards: string[];
}

export interface ArenaRunSummary {
  id: number;
  hero_class: string;
  status: 'drafting' | 'ready' | 'completed' | 'abandoned';
  draft_step: number;
  total_draft_steps: number;
  choices: ArenaDraftOption[];
  deck: string[];
  wins: number;
  losses: number;
  max_wins: number;
  max_losses: number;
  reward_gold: number;
  reward_dust: number;
  reward_class_packs: number;
  created_at: number;
  updated_at: number;
}

export interface ArenaStatusResponse {
  active_run: ArenaRunSummary | null;
  best_wins: number;
  seven_win_runs: number;
  recent_runs: ArenaRunSummary[];
}

export interface FinishArenaResponse {
  run: ArenaRunSummary;
  bonus_gold: number;
  bonus_dust: number;
  class_packs_awarded: number;
  gold_balance: number;
  dust_balance: number;
}

export interface RankedSeasonHistoryEntry {
  season_id: string;
  final_rp: number;
  peak_rp: number;
  final_tier_id: string;
  final_tier_name: string;
  wins: number;
  losses: number;
  reward_gold: number;
  reward_dust: number;
  reward_claimed: boolean;
}

export interface ClaimSeasonRewardResponse {
  season_id: string;
  reward_gold: number;
  reward_dust: number;
  gold_balance: number;
  dust_balance: number;
}

export interface CosmeticItemStatus {
  id: string;
  kind: 'title' | 'card_back' | string;
  name: string;
  requirement: string;
  unlocked: boolean;
  equipped: boolean;
}

export interface PartnerCosmeticStatus {
  dex_id: number;
  name: string;
  primary_type: string;
  hero_class: string;
  unlocked: boolean;
  shiny_unlocked: boolean;
  equipped: boolean;
  equipped_shiny: boolean;
  is_starter_default: boolean;
}

export interface CosmeticsResponse {
  equipped_title: string;
  equipped_card_back: string;
  equipped_partner_dex_id?: number;
  equipped_partner_shiny?: boolean;
  titles: CosmeticItemStatus[];
  card_backs: CosmeticItemStatus[];
  partners?: PartnerCosmeticStatus[];
}

export interface FinishTowerRunResponse {
  run: TowerRunSummary;
  bonus_gold: number;
  bonus_dust: number;
  gold_balance: number;
  dust_balance: number;
}

export interface RankTierInfo {
  id: string;
  name: string;
  item_key: string;
  min_rp: number;
  next_tier_rp?: number | null;
  first_reach_gold: number;
  first_reach_dust: number;
}

export interface RankedStatusResponse {
  season_id?: string;
  rp: number;
  peak_rp: number;
  wins: number;
  losses: number;
  win_streak: number;
  tier: RankTierInfo;
  tiers: RankTierInfo[];
  claimed_tiers: string[];
  season_history?: RankedSeasonHistoryEntry[];
}

export interface LobbyPresenceResponse {
  online_trainers: number;
  ranked_queue_size: number;
  quick_queue_size: number;
  arena_queue_size?: number;
  active_matches: number;
  ranked_queue_activity?: 'quiet' | 'active' | 'busy' | string;
  quick_queue_activity?: 'quiet' | 'active' | 'busy' | string;
  arena_queue_activity?: 'quiet' | 'active' | 'busy' | string;
}

export interface RankedLeaderboardRow {
  rank: number;
  nickname: string;
  equipped_title?: string;
  starter_class: string;
  rp: number;
  peak_rp: number;
  tier_id: string;
  tier_name: string;
  wins: number;
  losses: number;
}

export interface TowerLeaderboardRow {
  rank: number;
  nickname: string;
  hero_class: string;
  highest_floor: number;
  total_clears: number;
  endless_mode: boolean;
}

export interface LeagueLeaderboardRow {
  rank: number;
  nickname: string;
  equipped_title?: string;
  starter_class: string;
  badges_count: number;
  hof_count: number;
  elite_hof_count: number;
  pokedex_unique: number;
}

export interface LeaderboardResponse {
  season_id?: string;
  total_collectible?: number;
  pvp_ranked: RankedLeaderboardRow[];
  battle_tower: TowerLeaderboardRow[];
  league_masters: LeagueLeaderboardRow[];
}

function buildUrl(path: string): string {
  const base = getApiBase();
  return base ? `${base}${path}` : path;
}

async function requestMetaJson<T>(
  path: string,
  sessionToken: string,
  init: RequestInit = {},
  fetchImpl: typeof fetch = fetch,
): Promise<T> {
  const response = await fetchImpl(buildUrl(path), {
    ...init,
    headers: {
      Accept: 'application/json',
      ...(init.body ? { 'Content-Type': 'application/json' } : {}),
      Authorization: `Bearer ${sessionToken}`,
      ...(init.headers ?? {}),
    },
  });
  if (!response.ok) {
    let code = 'request_failed';
    let message = `Request failed (${response.status}).`;
    try {
      const body = (await response.json()) as { error?: string; message?: string };
      if (typeof body.error === 'string' && body.error.trim()) code = body.error.trim();
      if (typeof body.message === 'string' && body.message.trim()) message = body.message.trim();
    } catch {
      // Fallback
    }
    if (response.status === 401 && getAuthState().sessionToken === sessionToken) {
      handleSessionExpired(serverText(message));
    } else if (
      response.status === 403 &&
      code === 'account_suspended' &&
      getAuthState().sessionToken === sessionToken
    ) {
      handleAccountSuspended(serverText(message));
    }
    throw new CollectionApiError(response.status, code, message);
  }
  return (await response.json()) as T;
}

export function fetchLeagueStatus(
  sessionToken: string,
  fetchImpl: typeof fetch = fetch,
): Promise<LeagueStatusResponse> {
  return requestMetaJson('/api/league/status', sessionToken, { method: 'GET' }, fetchImpl);
}

export function fetchTowerStatus(
  sessionToken: string,
  fetchImpl: typeof fetch = fetch,
): Promise<TowerStatusResponse> {
  return requestMetaJson('/api/tower/status', sessionToken, { method: 'GET' }, fetchImpl);
}

export function startTowerRun(
  sessionToken: string,
  heroClass: string,
  runKind: 'standard' | 'daily' = 'standard',
  starterCardIds?: string[],
  fetchImpl: typeof fetch = fetch,
): Promise<TowerRunSummary> {
  return requestMetaJson(
    '/api/tower/start',
    sessionToken,
    {
      method: 'POST',
      body: JSON.stringify({
        hero_class: heroClass,
        run_kind: runKind,
        ...(starterCardIds && starterCardIds.length > 0
          ? { starter_card_ids: starterCardIds }
          : {}),
      }),
    },
    fetchImpl,
  );
}

export function rerollTowerDraft(
  sessionToken: string,
  runId: number,
  fetchImpl: typeof fetch = fetch,
): Promise<TowerRunSummary> {
  return requestMetaJson(
    '/api/tower/reroll',
    sessionToken,
    { method: 'POST', body: JSON.stringify({ run_id: runId }) },
    fetchImpl,
  );
}

export function upgradeCardMastery(
  sessionToken: string,
  cardId: string,
  action: MasteryUpgradeAction,
  fetchImpl: typeof fetch = fetch,
): Promise<UpgradeMasteryResponse> {
  return requestMetaJson(
    '/api/tower/mastery/upgrade',
    sessionToken,
    { method: 'POST', body: JSON.stringify({ card_id: cardId, action }) },
    fetchImpl,
  );
}

export function fetchDailyTowerLeaderboard(
  sessionToken: string,
  fetchImpl: typeof fetch = fetch,
): Promise<DailyTowerLeaderboardResponse> {
  return requestMetaJson('/api/tower/daily-leaderboard', sessionToken, { method: 'GET' }, fetchImpl);
}

export function submitTowerDraft(
  sessionToken: string,
  runId: number,
  bucketIndex: number,
  relicIndex?: number,
  campAction?: 'trim' | 'forge' | null,
  campCardIndex?: number,
  fetchImpl: typeof fetch = fetch,
): Promise<TowerRunSummary> {
  return requestMetaJson(
    '/api/tower/draft',
    sessionToken,
    {
      method: 'POST',
      body: JSON.stringify({
        run_id: runId,
        bucket_index: bucketIndex,
        ...(typeof relicIndex === 'number' ? { relic_index: relicIndex } : {}),
        ...(campAction ? { camp_action: campAction, camp_card_index: campCardIndex } : {}),
      }),
    },
    fetchImpl,
  );
}

export function continueTowerEndless(
  sessionToken: string,
  runId: number,
  fetchImpl: typeof fetch = fetch,
): Promise<TowerRunSummary> {
  return requestMetaJson(
    '/api/tower/continue-endless',
    sessionToken,
    { method: 'POST', body: JSON.stringify({ run_id: runId }) },
    fetchImpl,
  );
}

export function abandonTowerRun(
  sessionToken: string,
  runId: number,
  fetchImpl: typeof fetch = fetch,
): Promise<FinishTowerRunResponse> {
  return requestMetaJson(
    '/api/tower/abandon',
    sessionToken,
    { method: 'POST', body: JSON.stringify({ run_id: runId }) },
    fetchImpl,
  );
}

export function fetchRankedStatus(
  sessionToken: string,
  fetchImpl: typeof fetch = fetch,
): Promise<RankedStatusResponse> {
  return requestMetaJson('/api/ranked/status', sessionToken, { method: 'GET' }, fetchImpl);
}

export function fetchLobbyPresence(
  sessionToken: string,
  fetchImpl: typeof fetch = fetch,
): Promise<LobbyPresenceResponse> {
  return requestMetaJson('/api/lobby/presence', sessionToken, { method: 'GET' }, fetchImpl);
}

export function fetchLeaderboard(
  sessionToken: string,
  fetchImpl: typeof fetch = fetch,
): Promise<LeaderboardResponse> {
  return requestMetaJson('/api/leaderboard', sessionToken, { method: 'GET' }, fetchImpl);
}

export function fetchArenaStatus(
  sessionToken: string,
  fetchImpl: typeof fetch = fetch,
): Promise<ArenaStatusResponse> {
  return requestMetaJson('/api/arena/status', sessionToken, { method: 'GET' }, fetchImpl);
}

export function startArenaRun(
  sessionToken: string,
  heroClass: string,
  fetchImpl: typeof fetch = fetch,
): Promise<ArenaRunSummary> {
  return requestMetaJson(
    '/api/arena/start',
    sessionToken,
    { method: 'POST', body: JSON.stringify({ hero_class: heroClass }) },
    fetchImpl,
  );
}

export function pickArenaDraft(
  sessionToken: string,
  runId: number,
  optionIndex: number,
  fetchImpl: typeof fetch = fetch,
): Promise<ArenaRunSummary> {
  return requestMetaJson(
    '/api/arena/pick',
    sessionToken,
    { method: 'POST', body: JSON.stringify({ run_id: runId, option_index: optionIndex }) },
    fetchImpl,
  );
}

export function abandonArenaRun(
  sessionToken: string,
  runId: number,
  fetchImpl: typeof fetch = fetch,
): Promise<FinishArenaResponse> {
  return requestMetaJson(
    '/api/arena/abandon',
    sessionToken,
    { method: 'POST', body: JSON.stringify({ run_id: runId }) },
    fetchImpl,
  );
}

export function claimSeasonReward(
  sessionToken: string,
  seasonId: string,
  fetchImpl: typeof fetch = fetch,
): Promise<ClaimSeasonRewardResponse> {
  return requestMetaJson(
    '/api/ranked/claim-season',
    sessionToken,
    { method: 'POST', body: JSON.stringify({ season_id: seasonId }) },
    fetchImpl,
  );
}

export function fetchCosmetics(
  sessionToken: string,
  fetchImpl: typeof fetch = fetch,
): Promise<CosmeticsResponse> {
  return requestMetaJson('/api/cosmetics', sessionToken, { method: 'GET' }, fetchImpl);
}

export function equipCosmetic(
  sessionToken: string,
  payload: {
    title?: string;
    card_back?: string;
    partner_dex_id?: number;
    partner_shiny?: boolean;
  },
  fetchImpl: typeof fetch = fetch,
): Promise<CosmeticsResponse> {
  return requestMetaJson(
    '/api/cosmetics/equip',
    sessionToken,
    { method: 'POST', body: JSON.stringify(payload) },
    fetchImpl,
  );
}
