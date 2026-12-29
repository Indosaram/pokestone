import React, { useEffect, useMemo, useState } from 'react';
import { assetManifest, getAssetsByDexId } from '../assets/manifest';
import { CardRowList } from './CardRow';
import { GameIcon } from './GameIcon';
import { HeroPortrait, classTone } from './HeroPortrait';
import { STARTER_CLASS_OPTIONS, getStarterClassOption } from '../state/authStore';
import { getCatalogCard } from '../state/collectionApi';
import type {
  DailyTowerLeaderboardResponse,
  MasteryUpgradeAction,
  StarterMasteryEntry,
  TowerStatusResponse,
} from '../state/metaApi';
import { matchAudio } from '../audio/matchAudio';
import { serverText, t } from '../i18n';

export interface TowerPanelProps {
  status: TowerStatusResponse | null;
  dailyBoard?: DailyTowerLeaderboardResponse | null;
  isLoading: boolean;
  isBusy: boolean;
  isConnected: boolean;
  onStartRun: (
    heroClassSlug: string,
    runKind?: 'standard' | 'daily',
    starterCardIds?: string[],
  ) => void;
  onLaunchFloorBattle: (runId: number) => void;
  onSubmitDraft: (
    runId: number,
    bucketIndex: number,
    relicIndex?: number,
    campAction?: 'trim' | 'forge' | null,
    campCardIndex?: number,
  ) => void;
  onRerollDraft?: (runId: number) => void;
  onUpgradeMastery?: (cardId: string, action: MasteryUpgradeAction) => void;
  onContinueEndless: (runId: number) => void;
  onAbandonRun: (runId: number) => void;
}

type StarterFilter = 'all' | 'class' | 'shiny' | 'unribboned';

function computeLuckTier(luckScore: number): string {
  if (luckScore <= 0) return 'D';
  if (luckScore <= 2) return 'C';
  if (luckScore <= 4) return 'B';
  if (luckScore <= 6) return 'A';
  if (luckScore <= 8) return 'S';
  if (luckScore <= 11) return 'SS';
  return 'SSS';
}

export const BUCKET_TIER_STYLE: Record<
  string,
  { itemKey: string; label: string; ring: string; badge: string }
> = {
  poke: {
    itemKey: 'poke_ball',
    label: 'Poké Tier',
    ring: 'border-[#7a5b3b]',
    badge: 'bg-[#3b2513] text-[#dcc299]',
  },
  great: {
    itemKey: 'great_ball',
    label: 'Great Tier',
    ring: 'border-[#3e85c6]',
    badge: 'bg-[#193d63] text-[#c7e6ff]',
  },
  ultra: {
    itemKey: 'ultra_ball',
    label: 'Ultra Tier',
    ring: 'border-[#d6a62c]',
    badge: 'bg-[#5c4310] text-[#ffe899]',
  },
  rogue: {
    itemKey: 'premier_ball',
    label: 'Rogue Tier',
    ring: 'border-[#d94d4d]',
    badge: 'bg-[#6b1a1a] text-[#ffd4d4]',
  },
  master: {
    itemKey: 'master_ball',
    label: 'Master Tier',
    ring: 'border-[#b96eff]',
    badge: 'bg-[#4b1c73] text-[#f1dcff]',
  },
};

export const TowerPanel: React.FC<TowerPanelProps> = ({
  status,
  dailyBoard,
  isLoading,
  isBusy,
  isConnected,
  onStartRun,
  onLaunchFloorBattle,
  onSubmitDraft,
  onRerollDraft,
  onUpgradeMastery,
  onContinueEndless,
  onAbandonRun,
}) => {
  const [selectedClass, setSelectedClass] = useState<string>('fire');
  const [selectedStarters, setSelectedStarters] = useState<string[]>([]);
  const [focusedStarterId, setFocusedStarterId] = useState<string | null>(null);
  const [starterFilter, setStarterFilter] = useState<StarterFilter>('all');
  const [pickedBucket, setPickedBucket] = useState<number>(0);
  const [pickedRelic, setPickedRelic] = useState<number>(0);
  const [campAction, setCampAction] = useState<'none' | 'trim' | 'forge'>('none');
  const [campCardIndex, setCampCardIndex] = useState<number>(0);

  const activeRunIdForReset = status?.active_run?.id;
  const draftClearedFloor = status?.active_run?.pending_draft?.cleared_floor;
  const draftRerollCount = status?.active_run?.pending_draft?.reroll_count;
  useEffect(() => {
    setPickedBucket(0);
    setPickedRelic(0);
    setCampAction('none');
    setCampCardIndex(0);
  }, [activeRunIdForReset, draftClearedFloor, draftRerollCount]);

  const starterBudget = status?.starter_budget ?? 10;
  const maxStarters = status?.max_starters ?? 6;
  const allMastery = status?.starter_mastery ?? [];

  const eligibleStarters = useMemo(
    () =>
      allMastery.filter(
        (m) => m.owned && (m.hero_class === selectedClass || m.hero_class === 'neutral'),
      ),
    [allMastery, selectedClass],
  );

  const masteryById = useMemo(
    () => new Map<string, StarterMasteryEntry>(allMastery.map((m) => [m.card_id, m])),
    [allMastery],
  );

  const activeSelectedStarters = useMemo(
    () =>
      selectedStarters.filter((cid) => {
        const entry = masteryById.get(cid);
        return (
          entry !== undefined &&
          entry.owned &&
          (entry.hero_class === selectedClass || entry.hero_class === 'neutral')
        );
      }),
    [selectedStarters, masteryById, selectedClass],
  );

  const usedStarterPoints = useMemo(
    () =>
      activeSelectedStarters.reduce(
        (sum, cid) => sum + (masteryById.get(cid)?.effective_points ?? 0),
        0,
      ),
    [activeSelectedStarters, masteryById],
  );

  const previewLuckScore = useMemo(
    () =>
      activeSelectedStarters.reduce((sum, cid) => {
        const entry = masteryById.get(cid);
        return sum + (entry?.golden_owned ? entry.shiny_luck_bonus : 0);
      }, 0),
    [activeSelectedStarters, masteryById],
  );

  const previewNewRibbons = useMemo(
    () =>
      activeSelectedStarters.filter((cid) => {
        const entry = masteryById.get(cid);
        return entry !== undefined && !entry.tower_ribbon;
      }).length,
    [activeSelectedStarters, masteryById],
  );

  const filteredStarters = useMemo(
    () =>
      eligibleStarters.filter((m) => {
        if (starterFilter === 'class') return m.hero_class === selectedClass;
        if (starterFilter === 'shiny') return m.golden_owned;
        if (starterFilter === 'unribboned') return !m.tower_ribbon;
        return true;
      }),
    [eligibleStarters, starterFilter, selectedClass],
  );

  const focusedStarter = useMemo(() => {
    if (focusedStarterId) {
      const hit = eligibleStarters.find((m) => m.card_id === focusedStarterId);
      if (hit) return hit;
    }
    if (activeSelectedStarters.length > 0) {
      const last = masteryById.get(activeSelectedStarters[activeSelectedStarters.length - 1]);
      if (last) return last;
    }
    return eligibleStarters[0] ?? null;
  }, [focusedStarterId, eligibleStarters, activeSelectedStarters, masteryById]);

  const handleToggleStarter = (entry: StarterMasteryEntry) => {
    setFocusedStarterId(entry.card_id);
    if (activeSelectedStarters.includes(entry.card_id)) {
      matchAudio.playUiClick();
      setSelectedStarters((prev) => prev.filter((id) => id !== entry.card_id));
      return;
    }
    if (
      activeSelectedStarters.length >= maxStarters ||
      usedStarterPoints + entry.effective_points > starterBudget
    ) {
      matchAudio.playUiError();
      return;
    }
    matchAudio.playUiSelect();
    setSelectedStarters((prev) => [
      ...prev.filter((id) => {
        const existing = masteryById.get(id);
        return (
          existing !== undefined &&
          (existing.hero_class === selectedClass || existing.hero_class === 'neutral')
        );
      }),
      entry.card_id,
    ]);
  };

  const candyIcon = assetManifest.items.rare_candy?.iconUrl;

  if (isLoading && !status) {
    return (
      <div className="m-auto py-12 text-center text-[19px] font-semibold text-[#dcc299]">
        {t('Opening Battle Tower gates...')}
      </div>
    );
  }

  const activeRun = status?.active_run ?? null;
  const relicMap = new Map((status?.relic_catalog ?? []).map((r) => [r.id, r]));

  // No active run -> pick class + optional 10pt collection starter team & Candy mastery upgrades!
  if (!activeRun) {
    const previewLuckTier = computeLuckTier(previewLuckScore);
    const totalRibbons = status?.total_ribbons ?? 0;
    const totalRibbonSpecies = status?.total_ribbon_species ?? 0;

    return (
      <div data-testid="tower-panel-start" className="flex h-full flex-col gap-2.5">
        <div className="pk-scroll flex flex-1 flex-col gap-2.5 pr-1 lg:min-h-0">
        <div className="pk-socket flex flex-wrap items-center justify-between gap-2 px-3 py-2 text-[14px] font-semibold text-[#dcc299]">
          <span>{t('Free Roguelike Climb · No cards required · 7 Floors + Endless 8+')}</span>
          <span className="font-[family-name:var(--pk-display)] text-[#f2c14e]">
            {t('Best Floor: F{0} · Clears: {1}', status?.best_floor ?? 0, status?.total_clears ?? 0)}
            {(status?.endless_best_floor ?? 0) > 0
              ? ` · ${t('Endless Record: F{0}', status?.endless_best_floor ?? 0)}`
              : ''}
            {totalRibbonSpecies > 0
              ? ` · ${t('Ribbons: {0}/{1}', totalRibbons, totalRibbonSpecies)}`
              : ''}
          </span>
        </div>

        <div className="pk-roster pk-roster--row shrink-0">
          {STARTER_CLASS_OPTIONS.map((opt) => (
            <button
              key={opt.slug}
              type="button"
              data-testid={`tower-class-${opt.slug}`}
              aria-pressed={selectedClass === opt.slug}
              onClick={() => {
                matchAudio.playUiSelect();
                setSelectedClass(opt.slug);
              }}
              className="pk-tile"
              style={classTone(opt)}
            >
              <img
                src={opt.hero.trainerPortrait}
                alt={opt.hero.trainerName}
                className="absolute inset-0 h-full w-full object-cover object-[50%_15%]"
              />
              <span className="pk-tile__name">{opt.displayLabel}</span>
            </button>
          ))}
        </div>

        {/* Starter Team Builder (10pt budget) + Shiny Luck + Species Candy Mastery */}
        <div
          data-testid="tower-starter-builder"
          className="pk-socket flex shrink-0 flex-col gap-2 px-3 py-2.5"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-2">
              <h4 className="pk-title text-[16px]">
                {t('Starter Team ({0}/{1} pt)', usedStarterPoints, starterBudget)}
              </h4>
              <span
                data-testid="tower-luck-preview"
                className="inline-flex items-center gap-1 rounded bg-[#2b1a0d] px-2 py-0.5 font-[family-name:var(--pk-display)] text-[13px] text-[#ffdd72] shadow-[0_0_0_1px_#8c6623]"
              >
                <GameIcon name="star" className="h-3.5 w-3.5 text-[#ffdd72]" />
                {t('Luck: {0} (+{1})', previewLuckTier, previewLuckScore)}
              </span>
              {previewNewRibbons > 0 && (
                <span className="inline-flex items-center gap-1 rounded bg-[#1d4515] px-2 py-0.5 text-[12px] font-bold text-[#c7ffba] shadow-[0_0_0_1px_#4b8f38]">
                  <GameIcon name="check" className="h-3.5 w-3.5" />
                  {t('F7 Clear: +{0} Free Class Packs', previewNewRibbons)}
                </span>
              )}
            </div>

            {eligibleStarters.length > 0 && (
              <div className="flex flex-wrap items-center gap-1">
                {(['all', 'class', 'shiny', 'unribboned'] as const).map((f) => (
                  <button
                    key={f}
                    type="button"
                    aria-pressed={starterFilter === f}
                    onClick={() => {
                      matchAudio.playUiClick();
                      setStarterFilter(f);
                    }}
                    className="pk-tab !min-h-7 !px-2 !py-0.5 text-[12px]"
                  >
                    {f === 'all'
                      ? t('All')
                      : f === 'class'
                        ? t('Class')
                        : f === 'shiny'
                          ? t('Shiny')
                          : t('No Ribbon')}
                  </button>
                ))}
                {activeSelectedStarters.length > 0 && (
                  <button
                    type="button"
                    onClick={() => {
                      matchAudio.playUiClick();
                      setSelectedStarters([]);
                    }}
                    className="pk-link ml-1 text-[12px] font-bold"
                  >
                    {t('Clear')}
                  </button>
                )}
              </div>
            )}
          </div>

          {eligibleStarters.length === 0 ? (
            <p className="py-2 text-[13px] font-semibold text-[#dcc299]">
              {t('Open packs to collect Pokémon starters! Owned Shiny cards boost Tower Luck & F7 clears award First-Clear Ribbons (+1 Free Class Pack each).')}
            </p>
          ) : (
            <>
              <div
                data-testid="tower-starter-grid"
                className="pk-scroll grid max-h-[152px] grid-cols-2 gap-1.5 pr-1 sm:grid-cols-3 lg:grid-cols-4"
              >
                {filteredStarters.map((entry) => {
                  const selected = activeSelectedStarters.includes(entry.card_id);
                  const focused = focusedStarter?.card_id === entry.card_id;
                  const canAffordBudget =
                    selected ||
                    (activeSelectedStarters.length < maxStarters &&
                      usedStarterPoints + entry.effective_points <= starterBudget);
                  const catalog = getCatalogCard(entry.card_id);
                  const art = getAssetsByDexId(entry.dex_id);
                  const imgSrc = entry.golden_owned
                    ? art.officialArtworkShiny
                    : art.officialArtworkRegular;

                  return (
                    <button
                      key={entry.card_id}
                      type="button"
                      data-testid={`tower-starter-${entry.card_id}`}
                      aria-pressed={selected}
                      onClick={() => handleToggleStarter(entry)}
                      className={`flex items-center gap-2 rounded-md border px-2 py-1.5 text-left transition-all ${
                        selected
                          ? 'border-[#f2c14e] bg-[#4a2f12] shadow-[0_0_0_1px_#f2c14e]'
                          : focused
                            ? 'border-[#b98d48] bg-[#311f10]'
                            : 'border-[#54381e] bg-[#211309] hover:border-[#8f6736]'
                      } ${!canAffordBudget ? 'opacity-65' : ''}`}
                    >
                      <img
                        src={imgSrc}
                        alt=""
                        className="h-9 w-9 shrink-0 object-contain drop-shadow-[0_2px_3px_rgba(0,0,0,0.65)]"
                      />
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-1">
                          {entry.golden_owned && (
                            <GameIcon name="star" className="h-3 w-3 shrink-0 text-[#ffdd72]" />
                          )}
                          <span
                            className={`truncate text-[13px] font-bold leading-tight ${
                              entry.golden_owned ? 'text-[#ffe699]' : 'text-[#fff1cf]'
                            }`}
                          >
                            {catalog?.name ?? entry.name}
                          </span>
                        </div>
                        <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[11px] font-bold">
                          <span
                            className={`rounded px-1 ${
                              entry.cost_reductions > 0
                                ? 'bg-[#1f4d19] text-[#9bf087]'
                                : 'bg-[#362211] text-[#f2c14e]'
                            }`}
                          >
                            {entry.effective_points}pt
                          </span>
                          <span className="inline-flex items-center gap-0.5 text-[#c8e4ff]">
                            {candyIcon && (
                              <img src={candyIcon} alt="" className="h-3.5 w-3.5 object-contain" />
                            )}
                            {entry.candy}
                          </span>
                          {entry.passive_unlocked && (
                            <GameIcon name="power" className="h-3 w-3 text-[#7ae054]" />
                          )}
                          {entry.tower_ribbon && (
                            <GameIcon name="check" className="h-3 w-3 text-[#f2c14e]" />
                          )}
                        </div>
                      </div>
                    </button>
                  );
                })}
              </div>

              {focusedStarter && (
                <div
                  data-testid="tower-mastery-strip"
                  className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[#6e4c27] bg-[#1c1008]/90 px-3 py-2 text-[13px]"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="font-[family-name:var(--pk-display)] text-[15px] text-[#fff1cf]">
                        {getCatalogCard(focusedStarter.card_id)?.name ?? focusedStarter.name}
                      </span>
                      <span className="inline-flex items-center gap-1 font-bold text-[#c8e4ff]">
                        {candyIcon && (
                          <img src={candyIcon} alt="" className="h-4 w-4 object-contain" />
                        )}
                        {t('Candy: {0}', focusedStarter.candy)}
                      </span>
                      {focusedStarter.golden_owned && (
                        <span className="inline-flex items-center gap-0.5 font-bold text-[#ffdd72]">
                          <GameIcon name="star" className="h-3.5 w-3.5" />
                          {t('Shiny (+{0} Luck)', focusedStarter.shiny_luck_bonus)}
                        </span>
                      )}
                      {focusedStarter.tower_ribbon ? (
                        <span className="inline-flex items-center gap-0.5 font-bold text-[#f2c14e]">
                          <GameIcon name="check" className="h-3.5 w-3.5" />
                          {t('Tower Ribbon')}
                        </span>
                      ) : (
                        <span className="font-semibold text-[#9bf087]">
                          {t('No Ribbon (+1 Class Pack on F7)')}
                        </span>
                      )}
                    </div>
                    <p className="mt-0.5 text-[12px] font-semibold text-[#dcc299]">
                      <span className={focusedStarter.passive_unlocked ? 'text-[#7ae054]' : ''}>
                        {t('Passive: {0}', t(focusedStarter.passive.name))}
                      </span>{' '}
                      — {t(focusedStarter.passive.description)}
                    </p>
                  </div>

                  {onUpgradeMastery && (
                    <div className="flex flex-wrap items-center gap-1.5">
                      <button
                        type="button"
                        data-testid="tower-upgrade-reduce-cost"
                        disabled={
                          isBusy ||
                          focusedStarter.next_cost_reduction_candy == null ||
                          focusedStarter.candy < focusedStarter.next_cost_reduction_candy
                        }
                        onClick={() => {
                          matchAudio.playUiSelect();
                          onUpgradeMastery(focusedStarter.card_id, 'reduce_cost');
                        }}
                        className="pk-btn pk-btn--stone pk-btn--small !min-h-8 !px-2.5 text-[12px] disabled:opacity-45"
                      >
                        {focusedStarter.next_cost_reduction_candy != null
                          ? t('Cost -1pt ({0})', focusedStarter.next_cost_reduction_candy)
                          : t('Cost Min')}
                      </button>

                      <button
                        type="button"
                        data-testid="tower-upgrade-passive"
                        disabled={
                          isBusy ||
                          focusedStarter.passive_unlocked ||
                          focusedStarter.candy < focusedStarter.passive_unlock_candy
                        }
                        onClick={() => {
                          matchAudio.playUiSelect();
                          onUpgradeMastery(focusedStarter.card_id, 'unlock_passive');
                        }}
                        className="pk-btn pk-btn--stone pk-btn--small !min-h-8 !px-2.5 text-[12px] disabled:opacity-45"
                      >
                        {focusedStarter.passive_unlocked
                          ? t('Passive Active')
                          : t('Unlock Passive ({0})', focusedStarter.passive_unlock_candy)}
                      </button>

                      {!focusedStarter.golden_owned && focusedStarter.can_awaken_shiny && (
                        <button
                          type="button"
                          data-testid="tower-upgrade-shiny"
                          disabled={isBusy || focusedStarter.candy < focusedStarter.shiny_awaken_candy}
                          onClick={() => {
                            matchAudio.playCoinClink();
                            onUpgradeMastery(focusedStarter.card_id, 'awaken_shiny');
                          }}
                          className="pk-btn pk-btn--small !min-h-8 !px-2.5 text-[12px] disabled:opacity-45"
                        >
                          {t('Awaken Shiny ({0})', focusedStarter.shiny_awaken_candy)}
                        </button>
                      )}
                    </div>
                  )}
                </div>
              )}
            </>
          )}
        </div>
        </div>

        <div className="pk-note flex shrink-0 flex-wrap items-center justify-between gap-3 px-4 py-3 max-sm:order-first">
          <div>
            <h3 className="font-[family-name:var(--pk-display)] text-[20px]">
              {t('Battle Tower Expedition')}
            </h3>
            <p className="text-[14px] font-semibold text-[#dcc299]">
              {activeSelectedStarters.length > 0
                ? t(
                    '{0} custom starters ready ({1}/{2} pt) · Luck {3} · Rerolls: {4}',
                    activeSelectedStarters.length,
                    usedStarterPoints,
                    starterBudget,
                    previewLuckTier,
                    1 + Math.floor(previewLuckScore / 4),
                  )
                : t('Start with 12 cards. Draft 3-card packs, Held-Item Relics & Campfire Trim/Forge!')}
            </p>
            {status?.daily_key_today && (
              <p className="mt-0.5 text-[13px] font-bold text-[#dcc299]">
                {t(
                  'Daily Seed ({0}): Best F{1}',
                  status.daily_key_today,
                  status.daily_best_floor_today ?? 0,
                )}
                {dailyBoard && dailyBoard.entries.length > 0
                  ? ` · ${t('Leader: {0} (F{1})', dailyBoard.entries[0].nickname, dailyBoard.entries[0].highest_floor)}`
                  : ''}
              </p>
            )}
          </div>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              data-testid="tower-start-run-button"
              disabled={isBusy}
              onClick={() => {
                matchAudio.playUiSelect();
                if (activeSelectedStarters.length > 0) {
                  onStartRun(selectedClass, 'standard', activeSelectedStarters);
                } else {
                  onStartRun(selectedClass);
                }
              }}
              className="pk-btn min-w-[165px] text-[17px]"
            >
              {isBusy ? t('Starting...') : t('Enter Tower (Free)')}
            </button>
            <button
              type="button"
              data-testid="tower-start-daily-button"
              disabled={isBusy}
              onClick={() => {
                matchAudio.playUiSelect();
                if (activeSelectedStarters.length > 0) {
                  onStartRun(selectedClass, 'daily', activeSelectedStarters);
                } else {
                  onStartRun(selectedClass, 'daily');
                }
              }}
              className="pk-btn pk-btn--stone min-w-[155px] text-[16px]"
            >
              {t('Daily Seed')}
            </button>
          </div>
        </div>
      </div>
    );
  }

  const runHero = getStarterClassOption(activeRun.hero_class);
  const nextOppHero = getStarterClassOption(activeRun.next_opponent_class);
  const draft = activeRun.pending_draft;

  // Floor 7 cleared milestone -> player decides: Claim Victory or Enter Endless Floor 8+!
  if (activeRun.status === 'awaiting_endless_choice') {
    return (
      <div data-testid="tower-endless-choice" className="flex h-full flex-col justify-center gap-4 px-2">
        <div className="pk-note flex flex-col items-center gap-3 px-6 py-6 text-center">
          <h3 className="font-[family-name:var(--pk-display)] text-[30px] text-[#fff1cf]">
            {t('Tower Floor 7 Conquered!')}
          </h3>
          <p className="max-w-[500px] text-[17px] font-semibold text-[#dcc299]">
            {t('You defeated the Tower Tycoon! Claim your Victory rewards now, or push into Endless Mode (Floor 8+) for scaling bosses and higher records.')}
          </p>
          <div className="mt-2 flex flex-wrap justify-center gap-3">
            <button
              type="button"
              data-testid="tower-enter-endless-button"
              disabled={isBusy}
              onClick={() => {
                matchAudio.playUiSelect();
                onContinueEndless(activeRun.id);
              }}
              className="pk-btn text-[19px]"
            >
              {t('Enter Endless Mode (F8+)')}
            </button>
            <button
              type="button"
              data-testid="tower-claim-victory-button"
              disabled={isBusy}
              onClick={() => {
                matchAudio.playCoinClink();
                onAbandonRun(activeRun.id);
              }}
              className="pk-btn pk-btn--stone text-[18px]"
            >
              {t('Claim Victory & Finish')}
            </button>
          </div>
        </div>
      </div>
    );
  }

  // Post-battle 3-Pick Card Bucket + Held-Item Relic + Campfire Node Draft!
  if (activeRun.status === 'awaiting_draft' && draft) {
    const hasRelics = draft.relic_choices.length > 0;
    const shinySet = new Set(activeRun.shiny_indices ?? []);
    const canTrim = activeRun.deck.length > 8;
    const canForge = activeRun.deck.some((_, i) => !shinySet.has(i));
    const campStepNum = hasRelics ? 3 : 2;
    const safeBucket = Math.min(pickedBucket, Math.max(0, draft.card_buckets.length - 1));
    const safeRelic = Math.min(pickedRelic, Math.max(0, draft.relic_choices.length - 1));
    const safeCardIndex = Math.min(campCardIndex, Math.max(0, activeRun.deck.length - 1));
    const forgeAlreadyShiny = campAction === 'forge' && shinySet.has(safeCardIndex);

    const rerollsRemaining = activeRun.rerolls_remaining ?? 0;
    const luckTier = activeRun.luck_tier ?? 'D';

    return (
      <div data-testid="tower-draft-panel" className="pk-scroll flex h-full flex-col gap-3 pr-1">
        <div className="pk-socket flex flex-wrap items-center justify-between gap-2 px-3 py-2">
          <div className="flex flex-wrap items-center gap-2">
            <span className="pk-title text-[20px]">
              {t('Floor {0} Cleared — Draft Your Rewards', draft.cleared_floor)}
            </span>
            <span className="inline-flex items-center gap-1 rounded bg-[#2b1a0d] px-2 py-0.5 font-[family-name:var(--pk-display)] text-[13px] text-[#ffdd72] shadow-[0_0_0_1px_#8c6623]">
              <GameIcon name="star" className="h-3.5 w-3.5" />
              {t('Luck: {0}', luckTier)}
            </span>
            {draft.bonus_reroll_granted && (
              <span className="rounded bg-[#1d4515] px-2 py-0.5 text-[12px] font-bold text-[#c7ffba]">
                {t('Shiny Luck Bonus: +1 Free Draft Reroll!')}
              </span>
            )}
          </div>
          <div className="flex items-center gap-2.5">
            <span className="text-[15px] font-semibold text-[#dcc299]">
              {t('Deck: {0} cards', activeRun.deck.length)}
            </span>
            {onRerollDraft && (
              <button
                type="button"
                data-testid="tower-reroll-button"
                disabled={isBusy || rerollsRemaining <= 0}
                onClick={() => {
                  matchAudio.playCardFlip();
                  onRerollDraft(activeRun.id);
                }}
                className="pk-btn pk-btn--stone pk-btn--small !min-h-8 text-[13px] disabled:opacity-45"
              >
                {t('Reroll ({0})', rerollsRemaining)}
              </button>
            )}
          </div>
        </div>

        <div>
          <h4 className="pk-title mb-1.5 text-[17px]">{t('1. Choose a 3-Card Pack')}</h4>
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
            {draft.card_buckets.map((bucket, idx) => {
              const tierStyle = BUCKET_TIER_STYLE[bucket.tier ?? 'poke'] ?? BUCKET_TIER_STYLE.poke;
              const ballIcon = assetManifest.items[tierStyle.itemKey]?.iconUrl;
              const shinyCard =
                typeof bucket.shiny_slot === 'number' ? bucket.cards[bucket.shiny_slot] : null;
              return (
                <button
                  key={`${bucket.title}-${idx}`}
                  type="button"
                  data-testid={`tower-draft-bucket-${idx}`}
                  aria-pressed={pickedBucket === idx}
                  onClick={() => {
                    matchAudio.playUiSelect();
                    setPickedBucket(idx);
                  }}
                  className={`pk-note flex flex-col gap-2 border-2 px-3 pb-3 pt-2.5 text-left transition-all ${tierStyle.ring} ${
                    pickedBucket === idx
                      ? 'ring-2 ring-[#f2c14e]'
                      : 'opacity-85 hover:opacity-100'
                  }`}
                >
                  <div className="flex flex-wrap items-center justify-between gap-1">
                    <span
                      className={`inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-bold ${tierStyle.badge}`}
                    >
                      {ballIcon && <img src={ballIcon} alt="" className="h-4 w-4 object-contain" />}
                      {t(tierStyle.label)}
                    </span>
                    {bucket.upgraded_by_luck && (
                      <span className="inline-flex items-center gap-0.5 text-[11px] font-bold text-[#ffdd72]">
                        <GameIcon name="star" className="h-3 w-3" />
                        {t('Luck Upgrade!')}
                      </span>
                    )}
                  </div>
                  <span className="font-[family-name:var(--pk-display)] text-[17px] text-[#fff1cf]">
                    {t(bucket.title)}
                  </span>
                  <CardRowList cardIds={bucket.cards} />
                  {shinyCard && (
                    <span className="inline-flex items-center gap-1 text-[12px] font-bold text-[#ffdd72]">
                      <GameIcon name="star" className="h-3.5 w-3.5" />
                      {t(
                        'Includes Shiny +1/+1: {0}',
                        getCatalogCard(shinyCard)?.name ?? shinyCard,
                      )}
                    </span>
                  )}
                </button>
              );
            })}
          </div>
        </div>

        {hasRelics && (
          <div>
            <div className="mb-1.5 flex items-center gap-2">
              <h4 className="pk-title text-[17px]">{t('2. Choose a Held-Item Relic')}</h4>
              {draft.relic_upgraded_by_luck && (
                <span className="inline-flex items-center gap-0.5 rounded bg-[#4a320b] px-2 py-0.5 text-[12px] font-bold text-[#ffdd72]">
                  <GameIcon name="star" className="h-3.5 w-3.5" />
                  {t('Luck Upgrade!')}
                </span>
              )}
            </div>
            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
              {draft.relic_choices.map((relic, idx) => {
                const itemIcon = assetManifest.items[relic.item_key]?.iconUrl;
                const tierStyle =
                  BUCKET_TIER_STYLE[relic.tier ?? 'great'] ?? BUCKET_TIER_STYLE.great;
                const tierBallIcon = assetManifest.items[tierStyle.itemKey]?.iconUrl;
                return (
                  <button
                    key={relic.id}
                    type="button"
                    data-testid={`tower-draft-relic-${idx}`}
                    aria-pressed={pickedRelic === idx}
                    onClick={() => {
                      matchAudio.playUiSelect();
                      setPickedRelic(idx);
                    }}
                    className={`pk-note flex flex-col gap-1.5 border-2 px-3 py-2.5 text-left transition-all ${tierStyle.ring} ${
                      pickedRelic === idx
                        ? 'ring-2 ring-[#f2c14e]'
                        : 'opacity-85 hover:opacity-100'
                    }`}
                  >
                    <span
                      className={`inline-flex w-fit items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-bold ${tierStyle.badge}`}
                    >
                      {tierBallIcon && (
                        <img src={tierBallIcon} alt="" className="h-3.5 w-3.5 object-contain" />
                      )}
                      {t(tierStyle.label)}
                    </span>
                    <div className="flex items-start gap-2.5">
                      {itemIcon && (
                        <img src={itemIcon} alt="" className="h-9 w-9 shrink-0 object-contain" />
                      )}
                      <div>
                        <div className="font-[family-name:var(--pk-display)] text-[16px] text-[#fff1cf]">
                          {t(relic.name)}
                        </div>
                        <p className="text-[13px] font-semibold leading-snug text-[#dcc299]">
                          {t(relic.description)}
                        </p>
                      </div>
                    </div>
                  </button>
                );
              })}
            </div>
          </div>
        )}

        {/* Strategic Campfire Node: Trim 1 weak card or Shiny Forge (+1/+1) */}
        <div data-testid="tower-campfire-node" className="pk-socket flex flex-col gap-2 px-3 py-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h4 className="pk-title text-[16px]">
              {t('{0}. Campfire Node (Optional)', campStepNum)}
            </h4>
            <div className="flex flex-wrap gap-1.5">
              <button
                type="button"
                data-testid="tower-camp-none"
                aria-pressed={campAction === 'none'}
                onClick={() => {
                  matchAudio.playUiClick();
                  setCampAction('none');
                }}
                className="pk-tab"
              >
                {t('Skip')}
              </button>
              <button
                type="button"
                data-testid="tower-camp-trim"
                aria-pressed={campAction === 'trim'}
                disabled={!canTrim}
                onClick={() => {
                  matchAudio.playUiSelect();
                  setCampAction('trim');
                }}
                className="pk-tab disabled:opacity-45"
              >
                {t('Trim 1 Card')}
              </button>
              <button
                type="button"
                data-testid="tower-camp-forge"
                aria-pressed={campAction === 'forge'}
                disabled={!canForge}
                onClick={() => {
                  matchAudio.playUiSelect();
                  setCampAction('forge');
                  const firstNonShiny = activeRun.deck.findIndex((_, i) => !shinySet.has(i));
                  if (firstNonShiny >= 0) setCampCardIndex(firstNonShiny);
                }}
                className="pk-tab disabled:opacity-45"
              >
                {t('Shiny Forge (+1/+1)')}
              </button>
            </div>
          </div>

          {campAction !== 'none' && (
            <div className="flex flex-wrap gap-1.5 pt-1">
              {activeRun.deck.map((cid, idx) => {
                const card = getCatalogCard(cid);
                const isShiny = shinySet.has(idx);
                const disabled = campAction === 'forge' && isShiny;
                const selected = safeCardIndex === idx && !disabled;
                return (
                  <button
                    key={`${cid}-${idx}`}
                    type="button"
                    data-testid={`tower-camp-card-${idx}`}
                    disabled={disabled}
                    aria-pressed={selected}
                    onClick={() => {
                      matchAudio.playUiClick();
                      setCampCardIndex(idx);
                    }}
                    className={`pk-chip inline-flex items-center ${
                      selected
                        ? 'pk-chip--on'
                        : isShiny
                          ? '!text-[#ffe899]'
                          : ''
                    } disabled:opacity-45`}
                  >
                    {isShiny ? '[★] ' : ''}
                    <span className="mr-1.5 text-[#9cc9f5]">{card?.cost ?? 0}</span>
                    {card?.name ?? cid}
                  </button>
                );
              })}
            </div>
          )}
        </div>

        <div className="mt-auto flex justify-end pt-1">
          <button
            type="button"
            data-testid="tower-confirm-draft-button"
            disabled={isBusy || forgeAlreadyShiny}
            onClick={() => {
              matchAudio.playCardFlip();
              if (campAction === 'none') {
                onSubmitDraft(activeRun.id, safeBucket, hasRelics ? safeRelic : undefined);
              } else {
                onSubmitDraft(
                  activeRun.id,
                  safeBucket,
                  hasRelics ? safeRelic : undefined,
                  campAction,
                  safeCardIndex,
                );
              }
            }}
            className="pk-btn min-w-[210px] text-[18px]"
          >
            {isBusy ? t('Saving...') : t('Confirm Draft → Floor {0}', activeRun.floor + 1)}
          </button>
        </div>
      </div>
    );
  }

  // Active floor ready for battle!
  return (
    <div data-testid="tower-active-run" className="flex h-full flex-col gap-3">
      <div className="pk-socket flex flex-wrap items-center justify-between gap-2 px-3 py-2">
        <div className="flex items-center gap-2.5">
          {runHero && <HeroPortrait option={runHero} className="h-10 w-10 !border-[3px]" />}
          <div>
            <div className="pk-title text-[20px] leading-none">
              {activeRun.run_kind === 'daily' ? `[${t('Daily')}] ` : ''}
              {activeRun.endless_mode
                ? t('ENDLESS · Floor {0}', activeRun.floor)
                : t('Battle Tower · Floor {0} / 7', activeRun.floor)}
            </div>
            <span className="text-[14px] font-semibold text-[#dcc299]">
              {t('Deck: {0} cards · Relics: {1}', activeRun.deck.length, activeRun.relics.length)}
              {(activeRun.shiny_indices?.length ?? 0) > 0
                ? ` · ${t('Shiny: {0}', activeRun.shiny_indices?.length ?? 0)}`
                : ''}
              {` · ${t('Luck: {0}', activeRun.luck_tier ?? 'D')}`}
              {` · ${t('Rerolls: {0}', activeRun.rerolls_remaining ?? 0)}`}
            </span>
          </div>
        </div>

        <button
          type="button"
          data-testid="tower-abandon-button"
          disabled={isBusy}
          onClick={() => {
            matchAudio.playUiClick();
            onAbandonRun(activeRun.id);
          }}
          className="pk-btn pk-btn--stone pk-btn--small"
        >
          {activeRun.highest_floor_cleared >= 7 ? t('Cash Out & Finish') : t('Abandon Run')}
        </button>
      </div>

      <div className="flex min-h-0 flex-1 flex-col gap-3 lg:flex-row">
        <ol className="pk-climb" aria-label={t('Tower Floors')}>
          {[1, 2, 3, 4, 5, 6, 7].map((f) => {
            const done = activeRun.highest_floor_cleared >= f;
            const current = activeRun.floor === f;
            return (
              <li
                key={f}
                aria-current={current ? 'step' : undefined}
                data-state={done ? 'done' : current ? 'current' : 'ahead'}
                className="pk-climb__floor"
              >
                {f}
              </li>
            );
          })}
          {activeRun.endless_mode && (
            <li data-state="current" aria-current="step" className="pk-climb__floor">
              ∞ {activeRun.floor}
            </li>
          )}
        </ol>

        <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-3">
          <div className="pk-socket flex flex-wrap items-center gap-2 px-3 py-2">
            <span className="text-[14px] font-bold text-[#dcc299]">{t('Held Items')}:</span>
            {activeRun.relics.length === 0 ? (
              <span className="text-[14px] text-[#dcc299]">
                {t('Clear Floor 1 to draft your first Held-Item Relic.')}
              </span>
            ) : (
              activeRun.relics.map((rid, idx) => {
                const def = relicMap.get(rid);
                const icon = def ? assetManifest.items[def.item_key]?.iconUrl : undefined;
                return (
                  <span
                    key={`${rid}-${idx}`}
                    title={def ? t(def.description) : rid}
                    className="inline-flex items-center gap-1 rounded bg-[#2b1a0d] px-2 py-0.5 text-[14px] font-semibold text-[#ffe8b3] shadow-[0_0_0_1px_#6d4c26]"
                  >
                    {icon && <img src={icon} alt="" className="h-5 w-5 object-contain" />}
                    {def ? t(def.name) : rid}
                  </span>
                );
              })
            )}
            {(activeRun.active_starter_passives?.length ?? 0) > 0 && (
              <>
                <span className="ml-2 text-[14px] font-bold text-[#7ae054]">
                  {t('Starter Passives')}:
                </span>
                {activeRun.active_starter_passives!.map((p, idx) => (
                  <span
                    key={`${p.name}-${idx}`}
                    title={t(p.description)}
                    className="inline-flex items-center gap-1 rounded bg-[#183814] px-2 py-0.5 text-[13px] font-semibold text-[#c5ffba] shadow-[0_0_0_1px_#3f7d33]"
                  >
                    <GameIcon name="power" className="h-3.5 w-3.5 text-[#7ae054]" />
                    {t(p.name)}
                  </span>
                ))}
              </>
            )}
          </div>
          <div className="pk-socket pk-scroll flex-1 px-4 pb-4 pt-3">
            <h3 className="pk-title mb-2.5 text-[18px]">{t('Your Run Deck')}</h3>
            <CardRowList cardIds={activeRun.deck} className="sm:grid-cols-2 lg:grid-cols-3" />
          </div>
        </div>
      </div>

      {/* Next Opponent Card + Launch */}
      <div className="pk-note flex flex-col items-center justify-between gap-3 px-5 py-4 max-sm:order-first sm:flex-row">
        <div className="flex items-center gap-3">
          {nextOppHero && (
            <HeroPortrait option={nextOppHero} className="h-16 w-16 shrink-0 !border-[5px]" />
          )}
          <div>
            <div className="text-[13px] font-bold uppercase tracking-wider text-[#dcc299]">
              {t('Next Challenger')}
            </div>
            <h3 className="font-[family-name:var(--pk-display)] text-[22px] leading-tight">
              {serverText(activeRun.next_opponent_name)}
            </h3>
            <p className="text-[15px] font-bold text-[#ff9d8c]">
              {t('{0} HP · {1}', activeRun.next_opponent_hp, nextOppHero?.displayLabel ?? activeRun.next_opponent_class)}
            </p>
          </div>
        </div>

        <button
          type="button"
          data-testid="tower-battle-button"
          disabled={!isConnected || isBusy}
          onClick={() => {
            matchAudio.playUiSelect();
            onLaunchFloorBattle(activeRun.id);
          }}
          className="pk-btn min-w-[190px] text-[19px]"
        >
          {t('Battle Floor {0}', activeRun.floor)}
        </button>
      </div>
    </div>
  );
};
