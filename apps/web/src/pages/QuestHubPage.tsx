import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { matchAudio } from '../audio/matchAudio';
import { GameIcon } from '../components/GameIcon';
import { serverText, t } from '../i18n';
import { syncAccountEconomy, useAuthStore } from '../state/authStore';
import {
  claimAllQuestRewards,
  claimQuestReward,
  fetchQuestHub,
  rerollQuestV2,
  type AchievementSummary,
  type ClaimedRewardBundle,
  type QuestHubResponse,
} from '../state/questApi';
import './quests.css';

export type QuestSubTab = 'daily' | 'weekly' | 'story' | 'achievements';
type AchievementFilter = 'combat' | 'class_mastery' | 'modes' | 'collection';

export interface QuestHubPageProps {
  initialTab?: QuestSubTab;
  onNavigateAction: (route: string) => void;
  onOpenCosmetics: () => void;
  fetchImpl?: typeof fetch;
}

const CLASS_LABEL_MAP: Record<string, string> = {
  esper: 'Esper',
  steel_rock: 'Steel-Rock',
  fire: 'Fire',
  electric: 'Electric',
  fairy: 'Fairy',
  dark_poison: 'Dark-Poison',
  water: 'Water',
  ghost: 'Ghost',
  grass: 'Grass',
};

const COSMETIC_LABEL_MAP: Record<string, string> = {
  'title:journey_master': 'Journey Master',
  'title:battle_veteran': 'Battle Veteran',
  'card_back:type_prism': 'Type Prism',
  'title:master_esper': 'Esper Master',
  'title:master_steel_rock': 'Steel-Rock Master',
  'title:master_fire': 'Fire Master',
  'title:master_electric': 'Electric Master',
  'title:master_fairy': 'Fairy Master',
  'title:master_dark_poison': 'Dark-Poison Master',
  'title:master_water': 'Water Master',
  'title:master_ghost': 'Ghost Master',
  'title:master_grass': 'Grass Master',
};

function formatResetCountdown(targetUnix: number, nowMs: number): string {
  const diffSecs = Math.max(0, Math.floor(targetUnix - nowMs / 1000));
  const days = Math.floor(diffSecs / 86400);
  const hours = Math.floor((diffSecs % 86400) / 3600);
  const mins = Math.floor((diffSecs % 3600) / 60);
  if (days > 0) return t('{0}d {1}h', days, hours);
  if (hours > 0) return t('{0}h {1}m', hours, mins);
  return t('{0}m', Math.max(1, mins));
}

function tierRoman(tier: number): string {
  if (tier === 1) return 'I';
  if (tier === 2) return 'II';
  return 'III';
}

function formatRewardSummary(bundle: ClaimedRewardBundle): string {
  const parts: string[] = [];
  if (bundle.gold > 0) parts.push(`+${bundle.gold} G`);
  if (bundle.dust > 0) parts.push(`+${bundle.dust} ${t('Dust')}`);
  const packTotal = Object.values(bundle.class_packs ?? {}).reduce((a, b) => a + b, 0);
  if (packTotal > 0) parts.push(t('+{0} Class Pack', packTotal));
  if ((bundle.cosmetics ?? []).length > 0) {
    parts.push(t('+{0} Cosmetic', bundle.cosmetics.length));
  }
  return parts.join(' · ');
}

export const QuestHubPage: React.FC<QuestHubPageProps> = ({
  initialTab = 'daily',
  onNavigateAction,
  onOpenCosmetics,
  fetchImpl = fetch,
}) => {
  const auth = useAuthStore();
  const sessionToken = auth.sessionToken;

  const [subTab, setSubTab] = useState<QuestSubTab>(initialTab);
  const [selectedChapter, setSelectedChapter] = useState<number>(1);
  const [achFilter, setAchFilter] = useState<AchievementFilter>('combat');
  const [hub, setHub] = useState<QuestHubResponse | null>(null);
  const [isLoading, setIsLoading] = useState(true);
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [rewardToast, setRewardToast] = useState<string | null>(null);
  const [nowMs, setNowMs] = useState<number>(() => Date.now());

  useEffect(() => {
    setSubTab(initialTab);
  }, [initialTab]);

  useEffect(() => {
    const id = setInterval(() => setNowMs(Date.now()), 60_000);
    return () => clearInterval(id);
  }, []);

  const syncFromHub = useCallback((next: QuestHubResponse) => {
    setHub(next);
    syncAccountEconomy({
      gold: next.gold,
      dust: next.dust,
      claimable_quests_count: next.claimable_counts.total,
    });
  }, []);

  const loadHub = useCallback(async () => {
    if (!sessionToken) return;
    setIsLoading(true);
    setError(null);
    try {
      const data = await fetchQuestHub(sessionToken, fetchImpl);
      syncFromHub(data);
      // Focus the first unlocked chapter that still has incomplete or unclaimed steps.
      const focusChapter =
        data.story_chapters.find(
          (c) => c.unlocked && c.steps.some((s) => !s.claimed),
        )?.chapter ??
        data.story_chapters.filter((c) => c.unlocked).slice(-1)[0]?.chapter ??
        1;
      setSelectedChapter(focusChapter);
    } catch (err) {
      setError(err instanceof Error ? err.message : t('Could not load quests right now.'));
    } finally {
      setIsLoading(false);
    }
  }, [sessionToken, fetchImpl, syncFromHub]);

  useEffect(() => {
    void loadHub();
  }, [loadHub]);

  const handleClaim = async (
    category: 'weekly' | 'weekly_chest' | 'story' | 'achievement' | 'pokedex',
    id: string | number,
  ) => {
    if (!sessionToken || busyKey) return;
    const key = `claim:${category}:${id}`;
    setBusyKey(key);
    setError(null);
    try {
      const res = await claimQuestReward(sessionToken, category, id, fetchImpl);
      syncFromHub(res.hub);
      matchAudio.playUiSelect();
      const summary = formatRewardSummary(res.rewards);
      setRewardToast(summary ? t('Reward claimed: {0}', summary) : t('Reward claimed!'));
    } catch (err) {
      setError(err instanceof Error ? err.message : t('Could not claim reward right now.'));
    } finally {
      setBusyKey(null);
    }
  };

  const handleClaimAll = async () => {
    if (!sessionToken || busyKey || !hub || hub.claimable_counts.total <= 0) return;
    setBusyKey('claim_all');
    setError(null);
    try {
      const res = await claimAllQuestRewards(sessionToken, 'all', fetchImpl);
      syncFromHub(res.hub);
      matchAudio.playUiSelect();
      const summary = formatRewardSummary(res.rewards);
      setRewardToast(
        res.claimed_count > 0
          ? t('Claimed {0} rewards: {1}', res.claimed_count, summary)
          : t('No unclaimed rewards remaining.'),
      );
    } catch (err) {
      setError(err instanceof Error ? err.message : t('Could not claim rewards right now.'));
    } finally {
      setBusyKey(null);
    }
  };

  const handleReroll = async (category: 'daily_challenge' | 'weekly', questId: number) => {
    if (!sessionToken || busyKey) return;
    setBusyKey(`reroll:${category}:${questId}`);
    setError(null);
    try {
      const res = await rerollQuestV2(sessionToken, category, questId, fetchImpl);
      syncFromHub(res.hub);
      matchAudio.playUiClick();
    } catch (err) {
      setError(err instanceof Error ? err.message : t('Could not reroll quest right now.'));
    } finally {
      setBusyKey(null);
    }
  };

  const activeChapter = useMemo(
    () => hub?.story_chapters.find((c) => c.chapter === selectedChapter) ?? hub?.story_chapters[0] ?? null,
    [hub, selectedChapter],
  );

  const filteredAchievements = useMemo<AchievementSummary[]>(() => {
    if (!hub) return [];
    return hub.achievements.filter((a) => a.category === achFilter);
  }, [hub, achFilter]);

  const achTabBadge = (hub?.claimable_counts.achievements ?? 0) + (hub?.claimable_counts.pokedex ?? 0);

  const subTabs: Array<{ id: QuestSubTab; label: string; icon: 'scroll' | 'chest' | 'compass' | 'trophy'; badge: number }> = [
    { id: 'daily', label: t('Daily'), icon: 'scroll', badge: 0 },
    { id: 'weekly', label: t('Weekly'), icon: 'chest', badge: hub?.claimable_counts.weekly ?? 0 },
    { id: 'story', label: t('Journey'), icon: 'compass', badge: hub?.claimable_counts.story ?? 0 },
    { id: 'achievements', label: t('Achievements'), icon: 'trophy', badge: achTabBadge },
  ];

  const achFilters: Array<{ id: AchievementFilter; label: string }> = [
    { id: 'combat', label: t('Combat') },
    { id: 'class_mastery', label: t('Class Mastery') },
    { id: 'modes', label: t('Modes') },
    { id: 'collection', label: t('Collection') },
  ];

  return (
    <main className="pk-stage" data-testid="quest-hub-page">
      <div className="pk-quest-shell">
        <section className="pk-wood pk-quest-book">
          <div className="flex justify-center">
            <h2 className="pk-ribbon -mt-4">{t('Adventure Log')}</h2>
          </div>

          <div className="pk-quest-topbar">
            <div className="pk-socket flex flex-wrap items-center gap-1 p-1" role="tablist" aria-label={t('Quest sections')}>
              {subTabs.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  role="tab"
                  aria-selected={subTab === item.id}
                  data-testid={`quest-tab-${item.id}`}
                  onClick={() => {
                    if (subTab !== item.id) matchAudio.playUiSelect();
                    setSubTab(item.id);
                  }}
                  className="pk-tab inline-flex items-center gap-1.5"
                >
                  <GameIcon name={item.icon} className="h-4 w-4" />
                  <span>{item.label}</span>
                  {item.badge > 0 && (
                    <span data-testid={`quest-tab-badge-${item.id}`} className="pk-quest-dot">
                      {item.badge}
                    </span>
                  )}
                </button>
              ))}
            </div>

            {hub && hub.claimable_counts.total > 0 && (
              <button
                type="button"
                data-testid="quest-claim-all-btn"
                disabled={busyKey !== null}
                onClick={() => void handleClaimAll()}
                className="pk-btn pk-btn--small"
              >
                <GameIcon name="star" className="h-4 w-4" />
                <span>{t('Claim All ({0})', hub.claimable_counts.total)}</span>
              </button>
            )}
          </div>

          {error && (
            <div role="alert" data-testid="quest-hub-error" className="pk-message pk-message--error mb-3 px-4 py-2 text-[15px]">
              {error}
            </div>
          )}

          {rewardToast && (
            <div role="status" data-testid="quest-reward-toast" className="pk-quest-toast mb-3">
              <span className="inline-flex items-center gap-2">
                <GameIcon name="check" className="h-4 w-4 text-[#8ff06a]" />
                {rewardToast}
              </span>
              <button
                type="button"
                onClick={() => setRewardToast(null)}
                className="text-[13px] underline opacity-85 hover:opacity-100"
              >
                {t('Dismiss')}
              </button>
            </div>
          )}

          <div className="pk-paper pk-scroll pk-quest-page">
            {isLoading && !hub ? (
              <p className="py-10 text-center text-[18px] font-semibold text-[#5b3a1c]">
                {t('Checking quests...')}
              </p>
            ) : !hub ? (
              <div className="flex flex-col items-center gap-3 py-10 text-center">
                <p className="text-[17px] font-semibold">{t('Could not load quests right now.')}</p>
                <button type="button" onClick={() => void loadHub()} className="pk-btn pk-btn--small">
                  {t('Retry')}
                </button>
              </div>
            ) : (
              <>
                {subTab === 'daily' && (
                  <div data-testid="quest-panel-daily" className="flex flex-col gap-5">
                    <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#b99357] pb-2">
                      <h3 className="font-[family-name:var(--pk-display)] text-[22px] text-[#2a170a]">
                        {t('Daily Quests')}
                      </h3>
                      <span className="inline-flex items-center gap-1.5 text-[15px] font-bold text-[#5b3a1c]">
                        <GameIcon name="hourglass" className="h-4 w-4" />
                        {t('Resets in {0}', formatResetCountdown(hub.next_daily_reset_at, nowMs))}
                      </span>
                    </div>

                    <div className="flex flex-col gap-2.5">
                      <h4 className="font-[family-name:var(--pk-display)] text-[17px] text-[#5e3107]">
                        {t('Repeatable Core Quests')}
                      </h4>
                      {hub.daily_core.map((q) => (
                        <div key={q.id} data-testid={`daily-core-${q.id}`} className="pk-quest-card">
                          <div className="min-w-[220px] flex-1">
                            <div className="flex flex-wrap items-center justify-between gap-2">
                              <span className="text-[17px] font-bold text-[#2a170a]">
                                {serverText(q.description)}
                              </span>
                              <span className="pk-quest-reward-strip">
                                <span className="pk-coin !h-4 !w-4" aria-hidden="true" />
                                +{q.reward_gold} G
                              </span>
                            </div>
                            <span className="pkst-meter mt-2">
                              <span style={{ width: `${Math.min(100, (q.progress / Math.max(1, q.target_count)) * 100)}%` }} />
                              <b>{q.progress} / {q.target_count}</b>
                            </span>
                          </div>
                        </div>
                      ))}
                    </div>

                    <div className="flex flex-col gap-2.5 border-t border-[#c5a16a] pt-4">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <h4 className="font-[family-name:var(--pk-display)] text-[18px] text-[#5e3107]">
                          {t('Challenge Quests')}
                        </h4>
                        <span data-testid="daily-rerolls-remaining" className="text-[14px] font-bold text-[#5b3a1c]">
                          {t('Rerolls left: {0}/{1}', hub.daily_rerolls_remaining, hub.daily_rerolls_max)}
                        </span>
                      </div>
                      {hub.daily_challenges.map((q) => (
                        <div key={q.id} data-testid={`hub-challenge-quest-${q.id}`} className="pk-quest-card">
                          <div className="min-w-[220px] flex-1">
                            <div className="flex flex-wrap items-center justify-between gap-2">
                              <span className="text-[17px] font-bold text-[#2a170a]">
                                {serverText(q.description)}
                              </span>
                              <span className="pk-quest-reward-strip">
                                <span>+{q.reward_gold} G</span>
                                <span>· +{q.reward_dust ?? 0} {t('Dust')}</span>
                              </span>
                            </div>
                            <span className="pkst-meter mt-2">
                              <span style={{ width: `${Math.min(100, (q.progress / Math.max(1, q.target_count)) * 100)}%` }} />
                              <b>{q.progress} / {q.target_count}</b>
                            </span>
                          </div>
                          <button
                            type="button"
                            data-testid={`hub-reroll-daily-${q.id}`}
                            disabled={busyKey !== null || hub.daily_rerolls_remaining <= 0}
                            onClick={() => void handleReroll('daily_challenge', q.id)}
                            className="pk-btn pk-btn--stone pk-btn--small shrink-0"
                          >
                            <GameIcon name="refresh" className="h-4 w-4" />
                            <span>{t('Reroll')}</span>
                          </button>
                        </div>
                      ))}
                    </div>
                  </div>
                )}

                {subTab === 'weekly' && (
                  <div data-testid="quest-panel-weekly" className="flex flex-col gap-4">
                    <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#b99357] pb-2">
                      <h3 className="font-[family-name:var(--pk-display)] text-[22px] text-[#2a170a]">
                        {t('Weekly Quests')}
                      </h3>
                      <div className="flex flex-wrap items-center gap-4 text-[14px] font-bold text-[#5b3a1c]">
                        <span data-testid="weekly-rerolls-remaining">
                          {t('Rerolls left: {0}/{1}', hub.weekly_rerolls_remaining, hub.weekly_rerolls_max)}
                        </span>
                        <span className="inline-flex items-center gap-1.5">
                          <GameIcon name="hourglass" className="h-4 w-4" />
                          {t('Resets in {0}', formatResetCountdown(hub.next_weekly_reset_at, nowMs))}
                        </span>
                      </div>
                    </div>

                    <div
                      data-testid="weekly-chest-banner"
                      className={`pk-quest-chest ${hub.weekly_chest.claimable ? 'pk-quest-chest--ready' : ''}`}
                    >
                      <div className="min-w-[240px] flex-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <GameIcon name="chest" className="h-5 w-5 text-[#8a5108]" />
                          <span className="font-[family-name:var(--pk-display)] text-[19px] text-[#2a170a]">
                            {t('Weekly Bonus Chest')}
                          </span>
                          <span className="pk-quest-reward-strip">
                            +{hub.weekly_chest.reward_gold} G · +{hub.weekly_chest.reward_dust} {t('Dust')}
                            <span className="pk-quest-pack-tag">
                              {t('{0} Pack', t(CLASS_LABEL_MAP[hub.weekly_chest.reward_class_pack_class] ?? hub.weekly_chest.reward_class_pack_class))}
                            </span>
                          </span>
                        </div>
                        <span className="pkst-meter mt-2">
                          <span
                            style={{
                              width: `${Math.min(100, (hub.weekly_chest.completed_weekly_count / Math.max(1, hub.weekly_chest.required_weekly_count)) * 100)}%`,
                            }}
                          />
                          <b>
                            {hub.weekly_chest.completed_weekly_count} / {hub.weekly_chest.required_weekly_count}
                          </b>
                        </span>
                      </div>
                      {hub.weekly_chest.claimed ? (
                        <span className="inline-flex items-center gap-1 font-[family-name:var(--pk-display)] text-[16px] text-[#2c7018]">
                          <GameIcon name="check" className="h-4 w-4" />
                          {t('Claimed')}
                        </span>
                      ) : (
                        <button
                          type="button"
                          data-testid="claim-weekly-chest-btn"
                          disabled={!hub.weekly_chest.claimable || busyKey !== null}
                          onClick={() => void handleClaim('weekly_chest', hub.week_key)}
                          className="pk-btn pk-btn--small shrink-0"
                        >
                          {t('Claim Chest')}
                        </button>
                      )}
                    </div>

                    <div className="flex flex-col gap-2.5">
                      {hub.weekly_quests.map((q) => {
                        const claimable = q.completed && !q.claimed;
                        return (
                          <div
                            key={q.id}
                            data-testid={`weekly-quest-${q.id}`}
                            className={`pk-quest-card ${claimable ? 'pk-quest-card--claimable' : ''} ${q.claimed ? 'pk-quest-card--claimed' : ''}`}
                          >
                            <div className="min-w-[220px] flex-1">
                              <div className="flex flex-wrap items-center justify-between gap-2">
                                <span className="text-[17px] font-bold text-[#2a170a]">
                                  {serverText(q.description)}
                                </span>
                                <span className="pk-quest-reward-strip">
                                  <span>+{q.reward_gold} G</span>
                                  <span>· +{q.reward_dust} {t('Dust')}</span>
                                  {q.reward_class_pack_class && (
                                    <span className="pk-quest-pack-tag">
                                      {t('{0} Pack', t(CLASS_LABEL_MAP[q.reward_class_pack_class] ?? q.reward_class_pack_class))}
                                    </span>
                                  )}
                                </span>
                              </div>
                              <span className="pkst-meter mt-2">
                                <span style={{ width: `${Math.min(100, (q.progress / Math.max(1, q.target_count)) * 100)}%` }} />
                                <b>{q.progress} / {q.target_count}</b>
                              </span>
                            </div>

                            {q.claimed ? (
                              <span className="inline-flex items-center gap-1 font-[family-name:var(--pk-display)] text-[15px] text-[#2c7018]">
                                <GameIcon name="check" className="h-4 w-4" />
                                {t('Claimed')}
                              </span>
                            ) : claimable ? (
                              <button
                                type="button"
                                data-testid={`claim-weekly-${q.id}`}
                                disabled={busyKey !== null}
                                onClick={() => void handleClaim('weekly', q.id)}
                                className="pk-btn pk-btn--small shrink-0"
                              >
                                {t('Claim')}
                              </button>
                            ) : (
                              <button
                                type="button"
                                data-testid={`reroll-weekly-${q.id}`}
                                disabled={busyKey !== null || hub.weekly_rerolls_remaining <= 0}
                                onClick={() => void handleReroll('weekly', q.id)}
                                className="pk-btn pk-btn--stone pk-btn--small shrink-0"
                              >
                                <GameIcon name="refresh" className="h-4 w-4" />
                                <span>{t('Reroll')}</span>
                              </button>
                            )}
                          </div>
                        );
                      })}
                    </div>
                  </div>
                )}

                {subTab === 'story' && (
                  <div data-testid="quest-panel-story" className="flex flex-col gap-4">
                    <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#b99357] pb-2">
                      <h3 className="font-[family-name:var(--pk-display)] text-[22px] text-[#2a170a]">
                        {t('Trainer Journey')}
                      </h3>
                    </div>

                    <ol className="pk-socket flex flex-wrap items-center gap-2 p-2" aria-label={t('Journey chapters')}>
                      {hub.story_chapters.map((ch) => {
                        const chClaimable = ch.steps.filter((s) => s.claimable).length;
                        const active = activeChapter?.chapter === ch.chapter;
                        return (
                          <li key={ch.chapter} className="flex-1 min-w-[140px]">
                            <button
                              type="button"
                              data-testid={`story-chapter-btn-${ch.chapter}`}
                              aria-pressed={active}
                              onClick={() => {
                                matchAudio.playUiSelect();
                                setSelectedChapter(ch.chapter);
                              }}
                              className="pk-tab flex w-full items-center justify-center gap-1.5 text-[15px]"
                            >
                              {!ch.unlocked && <GameIcon name="lock" className="h-3.5 w-3.5 opacity-75" />}
                              {ch.completed && <GameIcon name="check" className="h-3.5 w-3.5 text-[#7ae054]" />}
                              <span>{t('Ch.{0} {1}', ch.chapter, t(ch.title))}</span>
                              {chClaimable > 0 && <span className="pk-quest-dot">{chClaimable}</span>}
                            </button>
                          </li>
                        );
                      })}
                    </ol>

                    {activeChapter && (
                      <div className="flex flex-col gap-2.5">
                        {!activeChapter.unlocked && (
                          <p className="rounded-lg bg-[#e2c994] px-3 py-2 text-[15px] font-bold text-[#5b3a1c]">
                            {t('Complete Chapter {0} to unlock this chapter.', activeChapter.chapter - 1)}
                          </p>
                        )}
                        {activeChapter.steps.map((step) => (
                          <div
                            key={step.id}
                            data-testid={`story-step-${step.id}`}
                            className={`pk-quest-card ${step.claimable ? 'pk-quest-card--claimable' : ''} ${step.claimed ? 'pk-quest-card--claimed' : ''} ${!step.unlocked ? 'pk-quest-card--locked' : ''}`}
                          >
                            <div className="min-w-[230px] flex-1">
                              <div className="flex flex-wrap items-center justify-between gap-2">
                                <span className="font-[family-name:var(--pk-display)] text-[18px] text-[#2a170a]">
                                  {t(step.title)}
                                </span>
                                <span className="pk-quest-reward-strip">
                                  <span>+{step.reward_gold} G</span>
                                  <span>· +{step.reward_dust} {t('Dust')}</span>
                                  {step.reward_class_packs > 0 && (
                                    <span className="pk-quest-pack-tag">
                                      {t('+{0} Class Pack', step.reward_class_packs)}
                                    </span>
                                  )}
                                  {step.reward_cosmetic_id && (
                                    <span className="pk-quest-cosmetic-tag">
                                      {t(COSMETIC_LABEL_MAP[step.reward_cosmetic_id] ?? step.reward_cosmetic_id)}
                                    </span>
                                  )}
                                </span>
                              </div>
                              <p className="mt-0.5 text-[15px] font-semibold text-[#5b3a1c]">
                                {t(step.description)}
                              </p>
                              <span className="pkst-meter mt-2">
                                <span style={{ width: `${Math.min(100, (step.progress / Math.max(1, step.target_count)) * 100)}%` }} />
                                <b>{step.progress} / {step.target_count}</b>
                              </span>
                            </div>

                            {step.claimed ? (
                              <span className="inline-flex items-center gap-1 font-[family-name:var(--pk-display)] text-[15px] text-[#2c7018]">
                                <GameIcon name="check" className="h-4 w-4" />
                                {t('Claimed')}
                              </span>
                            ) : step.claimable ? (
                              <button
                                type="button"
                                data-testid={`claim-story-${step.id}`}
                                disabled={busyKey !== null}
                                onClick={() => void handleClaim('story', step.id)}
                                className="pk-btn pk-btn--small shrink-0"
                              >
                                {t('Claim')}
                              </button>
                            ) : step.unlocked ? (
                              <button
                                type="button"
                                data-testid={`go-story-${step.id}`}
                                onClick={() => {
                                  matchAudio.playUiClick();
                                  onNavigateAction(step.action_route);
                                }}
                                className="pk-btn pk-btn--stone pk-btn--small shrink-0"
                              >
                                {t('Go')}
                              </button>
                            ) : (
                              <span className="inline-flex items-center gap-1 text-[14px] font-bold text-[#6e4b26]">
                                <GameIcon name="lock" className="h-4 w-4" />
                                {t('Locked')}
                              </span>
                            )}
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                )}

                {subTab === 'achievements' && (
                  <div data-testid="quest-panel-achievements" className="flex flex-col gap-4">
                    <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#b99357] pb-2">
                      <h3 className="font-[family-name:var(--pk-display)] text-[22px] text-[#2a170a]">
                        {t('Achievements')}
                      </h3>
                      <span data-testid="achievement-points-badge" className="inline-flex items-center gap-1.5 font-[family-name:var(--pk-display)] text-[17px] text-[#7c4d0f]">
                        <GameIcon name="trophy" className="h-4 w-4" />
                        {t('{0} / {1} pts', hub.achievement_points, hub.achievement_points_total)}
                      </span>
                    </div>

                    <div className="pk-socket flex flex-wrap items-center gap-1 p-1">
                      {achFilters.map((f) => {
                        const count =
                          hub.achievements.filter((a) => a.category === f.id && a.claimable).length +
                          (f.id === 'collection' ? hub.claimable_counts.pokedex : 0);
                        return (
                          <button
                            key={f.id}
                            type="button"
                            data-testid={`ach-filter-${f.id}`}
                            aria-pressed={achFilter === f.id}
                            onClick={() => {
                              matchAudio.playUiSelect();
                              setAchFilter(f.id);
                            }}
                            className="pk-tab inline-flex items-center gap-1.5 text-[15px]"
                          >
                            <span>{f.label}</span>
                            {count > 0 && <span className="pk-quest-dot">{count}</span>}
                          </button>
                        );
                      })}
                    </div>

                    {achFilter === 'collection' && (
                      <div className="flex flex-col gap-2">
                        <h4 className="font-[family-name:var(--pk-display)] text-[17px] text-[#5e3107]">
                          {t('Pokédex Milestones ({0}/{1})', hub.pokedex.unique_owned, hub.pokedex.total_collectible)}
                        </h4>
                        {hub.pokedex.milestones.map((m) => (
                          <div
                            key={m.id}
                            data-testid={`quest-pokedex-${m.id}`}
                            className={`pk-quest-card ${m.claimable ? 'pk-quest-card--claimable' : ''} ${m.claimed ? 'pk-quest-card--claimed' : ''}`}
                          >
                            <div className="min-w-[220px] flex-1">
                              <div className="flex flex-wrap items-center justify-between gap-2">
                                <span className="text-[16px] font-bold text-[#2a170a]">
                                  {t('Collect {0} unique Pokédex cards', m.threshold)}
                                </span>
                                <span className="pk-quest-reward-strip">
                                  +{m.reward_gold} G · +{m.reward_dust} {t('Dust')}
                                </span>
                              </div>
                              <span className="pkst-meter mt-1.5">
                                <span style={{ width: `${Math.min(100, (hub.pokedex.unique_owned / Math.max(1, m.threshold)) * 100)}%` }} />
                                <b>{Math.min(hub.pokedex.unique_owned, m.threshold)} / {m.threshold}</b>
                              </span>
                            </div>
                            {m.claimed ? (
                              <span className="inline-flex items-center gap-1 font-[family-name:var(--pk-display)] text-[15px] text-[#2c7018]">
                                <GameIcon name="check" className="h-4 w-4" />
                                {t('Claimed')}
                              </span>
                            ) : m.claimable ? (
                              <button
                                type="button"
                                data-testid={`claim-pokedex-${m.id}`}
                                disabled={busyKey !== null}
                                onClick={() => void handleClaim('pokedex', m.id)}
                                className="pk-btn pk-btn--small shrink-0"
                              >
                                {t('Claim')}
                              </button>
                            ) : (
                              <span className="text-[14px] font-bold text-[#6e4b26]">
                                {t('In Progress')}
                              </span>
                            )}
                          </div>
                        ))}
                      </div>
                    )}

                    <div className="flex flex-col gap-2.5">
                      {filteredAchievements.map((a) => (
                        <div
                          key={a.id}
                          data-testid={`achievement-${a.id}`}
                          className={`pk-quest-card ${a.claimable ? 'pk-quest-card--claimable' : ''} ${a.claimed ? 'pk-quest-card--claimed' : ''}`}
                        >
                          <div className="min-w-[230px] flex-1">
                            <div className="flex flex-wrap items-center justify-between gap-2">
                              <span className="inline-flex items-center gap-2">
                                <span className="pk-quest-tier-badge">{tierRoman(a.tier)}</span>
                                <span className="font-[family-name:var(--pk-display)] text-[18px] text-[#2a170a]">
                                  {serverText(a.title)}
                                </span>
                                <span className="text-[13px] font-bold text-[#7c4d0f]">
                                  +{a.points} {t('pts')}
                                </span>
                              </span>
                              <span className="pk-quest-reward-strip">
                                {a.reward_gold > 0 && <span>+{a.reward_gold} G</span>}
                                {a.reward_dust > 0 && <span>+{a.reward_dust} {t('Dust')}</span>}
                                {a.reward_class_pack_class && (
                                  <span className="pk-quest-pack-tag">
                                    {t('{0} Pack', t(CLASS_LABEL_MAP[a.reward_class_pack_class] ?? a.reward_class_pack_class))}
                                  </span>
                                )}
                                {a.reward_cosmetic_id && (
                                  <span className="pk-quest-cosmetic-tag">
                                    {t(COSMETIC_LABEL_MAP[a.reward_cosmetic_id] ?? a.reward_cosmetic_id)}
                                  </span>
                                )}
                              </span>
                            </div>
                            <p className="mt-0.5 text-[15px] font-semibold text-[#5b3a1c]">
                              {serverText(a.description)}
                            </p>
                            <span className="pkst-meter mt-2">
                              <span style={{ width: `${Math.min(100, (a.progress / Math.max(1, a.target_count)) * 100)}%` }} />
                              <b>{a.progress} / {a.target_count}</b>
                            </span>
                          </div>

                          {a.claimed ? (
                            <div className="flex items-center gap-2">
                              <span className="inline-flex items-center gap-1 font-[family-name:var(--pk-display)] text-[15px] text-[#2c7018]">
                                <GameIcon name="check" className="h-4 w-4" />
                                {t('Claimed')}
                              </span>
                              {a.reward_cosmetic_id && (
                                <button
                                  type="button"
                                  onClick={() => {
                                    matchAudio.playUiClick();
                                    onOpenCosmetics();
                                  }}
                                  className="pk-btn pk-btn--stone pk-btn--small"
                                >
                                  {t('Equip')}
                                </button>
                              )}
                            </div>
                          ) : a.claimable ? (
                            <button
                              type="button"
                              data-testid={`claim-achievement-${a.id}`}
                              disabled={busyKey !== null}
                              onClick={() => void handleClaim('achievement', a.id)}
                              className="pk-btn pk-btn--small shrink-0"
                            >
                              {t('Claim')}
                            </button>
                          ) : (
                            <span className="text-[14px] font-bold text-[#6e4b26]">
                              {t('In Progress')}
                            </span>
                          )}
                        </div>
                      ))}
                    </div>
                  </div>
                )}
              </>
            )}
          </div>
        </section>
      </div>
    </main>
  );
};
