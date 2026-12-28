import React, { useState } from 'react';
import { assetManifest } from '../assets/manifest';
import { CardRowList } from './CardRow';
import { HeroPortrait, classTone } from './HeroPortrait';
import { STARTER_CLASS_OPTIONS, getStarterClassOption } from '../state/authStore';
import { getCatalogCard } from '../state/collectionApi';
import type { DailyTowerLeaderboardResponse, TowerStatusResponse } from '../state/metaApi';
import { matchAudio } from '../audio/matchAudio';
import { serverText, t } from '../i18n';

export interface TowerPanelProps {
  status: TowerStatusResponse | null;
  dailyBoard?: DailyTowerLeaderboardResponse | null;
  isLoading: boolean;
  isBusy: boolean;
  isConnected: boolean;
  onStartRun: (heroClassSlug: string, runKind?: 'standard' | 'daily') => void;
  onLaunchFloorBattle: (runId: number) => void;
  onSubmitDraft: (
    runId: number,
    bucketIndex: number,
    relicIndex?: number,
    campAction?: 'trim' | 'forge' | null,
    campCardIndex?: number,
  ) => void;
  onContinueEndless: (runId: number) => void;
  onAbandonRun: (runId: number) => void;
}

export const TowerPanel: React.FC<TowerPanelProps> = ({
  status,
  dailyBoard,
  isLoading,
  isBusy,
  isConnected,
  onStartRun,
  onLaunchFloorBattle,
  onSubmitDraft,
  onContinueEndless,
  onAbandonRun,
}) => {
  const [selectedClass, setSelectedClass] = useState<string>('fire');
  const [pickedBucket, setPickedBucket] = useState<number>(0);
  const [pickedRelic, setPickedRelic] = useState<number>(0);
  const [campAction, setCampAction] = useState<'none' | 'trim' | 'forge'>('none');
  const [campCardIndex, setCampCardIndex] = useState<number>(0);

  if (isLoading && !status) {
    return (
      <div className="m-auto py-12 text-center text-[19px] font-semibold text-[#dcc299]">
        {t('Opening Battle Tower gates...')}
      </div>
    );
  }

  const activeRun = status?.active_run ?? null;
  const relicMap = new Map((status?.relic_catalog ?? []).map((r) => [r.id, r]));

  // No active run -> pick any of 9 classes for a free infinite-replayability roguelike climb!
  if (!activeRun) {
    return (
      <div data-testid="tower-panel-start" className="flex h-full flex-col gap-3">
        <div className="pk-socket flex flex-wrap items-center justify-between gap-2 px-3 py-2 text-[14px] font-semibold text-[#dcc299]">
          <span>{t('Free Roguelike Climb · No cards required · 7 Floors + Endless 8+')}</span>
          <span className="font-[family-name:var(--pk-display)] text-[#f2c14e]">
            {t('Best Floor: F{0} · Clears: {1}', status?.best_floor ?? 0, status?.total_clears ?? 0)}
            {(status?.endless_best_floor ?? 0) > 0
              ? ` · ${t('Endless Record: F{0}', status?.endless_best_floor ?? 0)}`
              : ''}
          </span>
        </div>

        <div className="pk-scroll pk-roster flex-1">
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

        <div className="pk-note flex shrink-0 flex-wrap items-center justify-between gap-3 px-4 py-3 max-sm:order-first">
          <div>
            <h3 className="font-[family-name:var(--pk-display)] text-[20px]">
              {t('Battle Tower Expedition')}
            </h3>
            <p className="text-[14px] font-semibold text-[#dcc299]">
              {t('Start with 12 cards. Draft 3-card packs, Held-Item Relics & Campfire Trim/Forge!')}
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
                onStartRun(selectedClass);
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
                onStartRun(selectedClass, 'daily');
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
    const canTrim = activeRun.deck.length > 6;
    const campStepNum = hasRelics ? 3 : 2;
    const safeCardIndex = Math.min(campCardIndex, Math.max(0, activeRun.deck.length - 1));
    const forgeAlreadyShiny = campAction === 'forge' && shinySet.has(safeCardIndex);

    return (
      <div data-testid="tower-draft-panel" className="pk-scroll flex h-full flex-col gap-3 pr-1">
        <div className="pk-socket flex items-center justify-between px-3 py-2">
          <span className="pk-title text-[20px]">
            {t('Floor {0} Cleared — Draft Your Rewards', draft.cleared_floor)}
          </span>
          <span className="text-[15px] font-semibold text-[#dcc299]">
            {t('Deck: {0} cards', activeRun.deck.length)}
          </span>
        </div>

        <div>
          <h4 className="pk-title mb-1.5 text-[17px]">{t('1. Choose a 3-Card Pack')}</h4>
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
            {draft.card_buckets.map((bucket, idx) => (
              <button
                key={`${bucket.title}-${idx}`}
                type="button"
                data-testid={`tower-draft-bucket-${idx}`}
                aria-pressed={pickedBucket === idx}
                onClick={() => {
                  matchAudio.playUiSelect();
                  setPickedBucket(idx);
                }}
                className={`pk-note flex flex-col gap-2 px-3 pb-3 pt-2.5 text-left transition-all ${
                  pickedBucket === idx
                    ? 'ring-2 ring-[#f2c14e]'
                    : 'opacity-85 hover:opacity-100'
                }`}
              >
                <span className="font-[family-name:var(--pk-display)] text-[17px] text-[#fff1cf]">
                  {t(bucket.title)}
                </span>
                <CardRowList cardIds={bucket.cards} />
              </button>
            ))}
          </div>
        </div>

        {hasRelics && (
          <div>
            <h4 className="pk-title mb-1.5 text-[17px]">{t('2. Choose a Held-Item Relic')}</h4>
            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
              {draft.relic_choices.map((relic, idx) => {
                const itemIcon = assetManifest.items[relic.item_key]?.iconUrl;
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
                    className={`pk-note flex items-start gap-2.5 px-3 py-2.5 text-left transition-all ${
                      pickedRelic === idx
                        ? 'ring-2 ring-[#f2c14e]'
                        : 'opacity-85 hover:opacity-100'
                    }`}
                  >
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
                onClick={() => {
                  matchAudio.playUiSelect();
                  setCampAction('forge');
                  const firstNonShiny = activeRun.deck.findIndex((_, i) => !shinySet.has(i));
                  if (firstNonShiny >= 0) setCampCardIndex(firstNonShiny);
                }}
                className="pk-tab"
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
                onSubmitDraft(activeRun.id, pickedBucket, hasRelics ? pickedRelic : undefined);
              } else {
                onSubmitDraft(
                  activeRun.id,
                  pickedBucket,
                  hasRelics ? pickedRelic : undefined,
                  campAction,
                  safeCardIndex,
                );
              }
              setCampAction('none');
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
