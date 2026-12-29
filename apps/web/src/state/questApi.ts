import { serverText, t } from '../i18n';
import {
  getApiBase,
  getAuthState,
  handleAccountSuspended,
  handleSessionExpired,
} from './authStore';
import type { PokedexSummary, QuestSummary } from './collectionApi';

export interface WeeklyQuestItem {
  id: number;
  week_key: string;
  slot_index: number;
  quest_type: string;
  description: string;
  target_count: number;
  progress: number;
  reward_gold: number;
  reward_dust: number;
  reward_class_pack_class?: string | null;
  completed: boolean;
  claimed: boolean;
}

export interface WeeklyChestStatus {
  week_key: string;
  completed_weekly_count: number;
  required_weekly_count: number;
  reward_gold: number;
  reward_dust: number;
  reward_class_pack_class: string;
  claimable: boolean;
  claimed: boolean;
}

export interface StoryStepSummary {
  id: string;
  chapter: number;
  step_order: number;
  title: string;
  description: string;
  target_count: number;
  progress: number;
  reward_gold: number;
  reward_dust: number;
  reward_class_packs: number;
  reward_cosmetic_id?: string | null;
  action_route: string;
  unlocked: boolean;
  completed: boolean;
  claimed: boolean;
  claimable: boolean;
}

export interface StoryChapterSummary {
  chapter: number;
  title: string;
  unlocked: boolean;
  completed: boolean;
  steps: StoryStepSummary[];
}

export interface AchievementSummary {
  id: string;
  category: 'combat' | 'class_mastery' | 'modes' | 'collection' | string;
  group_id: string;
  tier: number;
  points: number;
  title: string;
  description: string;
  target_count: number;
  progress: number;
  reward_gold: number;
  reward_dust: number;
  reward_class_pack_class?: string | null;
  reward_cosmetic_id?: string | null;
  completed: boolean;
  claimed: boolean;
  claimable: boolean;
}

export interface ClaimableCounts {
  weekly: number;
  story: number;
  achievements: number;
  pokedex: number;
  total: number;
}

export interface QuestHubResponse {
  gold: number;
  dust: number;
  starter_class: string;
  class_pack_tickets: Record<string, number>;
  daily_core: QuestSummary[];
  daily_challenges: QuestSummary[];
  daily_rerolls_remaining: number;
  daily_rerolls_max: number;
  next_daily_reset_at: number;
  week_key: string;
  weekly_quests: WeeklyQuestItem[];
  weekly_chest: WeeklyChestStatus;
  weekly_rerolls_remaining: number;
  weekly_rerolls_max: number;
  next_weekly_reset_at: number;
  story_chapters: StoryChapterSummary[];
  achievements: AchievementSummary[];
  achievement_points: number;
  achievement_points_total: number;
  pokedex: PokedexSummary;
  claimable_counts: ClaimableCounts;
}

export interface ClaimedRewardBundle {
  gold: number;
  dust: number;
  class_packs: Record<string, number>;
  cosmetics: string[];
}

export interface ClaimQuestResponse {
  category: string;
  id: string;
  rewards: ClaimedRewardBundle;
  gold_balance: number;
  dust_balance: number;
  class_pack_tickets: Record<string, number>;
  hub: QuestHubResponse;
}

export interface ClaimAllQuestsResponse {
  claimed_count: number;
  rewards: ClaimedRewardBundle;
  gold_balance: number;
  dust_balance: number;
  class_pack_tickets: Record<string, number>;
  hub: QuestHubResponse;
}

export interface RerollQuestV2Response {
  hub: QuestHubResponse;
}

export class QuestApiError extends Error {
  readonly status: number;
  readonly code: string;

  constructor(status: number, code: string, message: string) {
    super(message);
    this.name = 'QuestApiError';
    this.status = status;
    this.code = code;
  }
}

async function requestQuestJson<T>(
  path: string,
  sessionToken: string,
  init: RequestInit = {},
  fetchImpl: typeof fetch = fetch,
): Promise<T> {
  const response = await fetchImpl(`${getApiBase()}${path}`, {
    ...init,
    headers: {
      Authorization: `Bearer ${sessionToken}`,
      Accept: 'application/json',
      ...(init.body ? { 'Content-Type': 'application/json' } : {}),
      ...(init.headers ?? {}),
    },
  });

  if (!response.ok) {
    let code = 'request_failed';
    let message = t('Request failed ({0}).', response.status);
    try {
      const parsed = (await response.json()) as { error?: string; message?: string };
      if (parsed.error) code = parsed.error;
      if (parsed.message) message = serverText(parsed.message);
    } catch {
      // ignore non-json error response
    }
    if (response.status === 401 && getAuthState().sessionToken === sessionToken) {
      handleSessionExpired(message);
    } else if (
      response.status === 403 &&
      code === 'account_suspended' &&
      getAuthState().sessionToken === sessionToken
    ) {
      handleAccountSuspended(message);
    }
    throw new QuestApiError(response.status, code, message);
  }

  return (await response.json()) as T;
}

export async function fetchQuestHub(
  sessionToken: string,
  fetchImpl: typeof fetch = fetch,
): Promise<QuestHubResponse> {
  return requestQuestJson<QuestHubResponse>('/api/quests', sessionToken, { method: 'GET' }, fetchImpl);
}

export async function claimQuestReward(
  sessionToken: string,
  category: 'weekly' | 'weekly_chest' | 'story' | 'achievement' | 'pokedex',
  id: string | number,
  fetchImpl: typeof fetch = fetch,
): Promise<ClaimQuestResponse> {
  return requestQuestJson<ClaimQuestResponse>(
    '/api/quests/claim',
    sessionToken,
    {
      method: 'POST',
      body: JSON.stringify({ category, id: String(id) }),
    },
    fetchImpl,
  );
}

export async function claimAllQuestRewards(
  sessionToken: string,
  category: 'all' | 'weekly' | 'story' | 'achievements' | 'pokedex' = 'all',
  fetchImpl: typeof fetch = fetch,
): Promise<ClaimAllQuestsResponse> {
  return requestQuestJson<ClaimAllQuestsResponse>(
    '/api/quests/claim-all',
    sessionToken,
    {
      method: 'POST',
      body: JSON.stringify({ category }),
    },
    fetchImpl,
  );
}

export async function rerollQuestV2(
  sessionToken: string,
  category: 'daily_challenge' | 'weekly',
  questId: number,
  fetchImpl: typeof fetch = fetch,
): Promise<RerollQuestV2Response> {
  return requestQuestJson<RerollQuestV2Response>(
    '/api/quests/reroll',
    sessionToken,
    {
      method: 'POST',
      body: JSON.stringify({ category, quest_id: questId }),
    },
    fetchImpl,
  );
}
