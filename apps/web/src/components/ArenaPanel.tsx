import React, { useState } from 'react';
import { HeroPortrait, classTone } from './HeroPortrait';
import { STARTER_CLASS_OPTIONS, getStarterClassOption } from '../state/authStore';
import { getCatalogCard } from '../state/collectionApi';
import type { ArenaStatusResponse } from '../state/metaApi';
import { matchAudio } from '../audio/matchAudio';
import { t } from '../i18n';

export interface ArenaPanelProps {
  status: ArenaStatusResponse | null;
  isLoading: boolean;
  isBusy: boolean;
  isConnected: boolean;
  onStartRun: (heroClassSlug: string) => void;
  onPickDraft: (runId: number, optionIndex: number) => void;
  onQueueArenaPvp: (runId: number) => void;
  onStartArenaAi: (runId: number) => void;
  onAbandonRun: (runId: number) => void;
}

export const ArenaPanel: React.FC<ArenaPanelProps> = ({
  status,
  isLoading,
  isBusy,
  isConnected,
  onStartRun,
  onPickDraft,
  onQueueArenaPvp,
  onStartArenaAi,
  onAbandonRun,
}) => {
  const [selectedClass, setSelectedClass] = useState<string>('electric');

  if (isLoading && !status) {
    return (
      <div className="m-auto py-12 text-center text-[19px] font-semibold text-[#f3dcae]">
        {t('Preparing Draft Arena tables...')}
      </div>
    );
  }

  const activeRun = status?.active_run ?? null;

  // Idle state: choose any of 9 classes for a free equal-footing 30-card draft!
  if (!activeRun) {
    return (
      <div data-testid="arena-panel-start" className="flex h-full flex-col gap-3">
        <div className="pk-socket flex flex-wrap items-center justify-between gap-2 px-3 py-2 text-[15px] font-semibold text-[#f3dcae]">
          <span>{t('Equal-Footing 30-Card Draft · Free Entry · Up to 7 Wins or 3 Losses')}</span>
          <span className="font-[family-name:var(--pk-display)] text-[#f2c14e]">
            {t('Best: {0}W · 7-Win Runs: {1}', status?.best_wins ?? 0, status?.seven_win_runs ?? 0)}
          </span>
        </div>

        <div className="pk-scroll grid flex-1 grid-cols-3 gap-2.5">
          {STARTER_CLASS_OPTIONS.map((opt) => (
            <button
              key={opt.slug}
              type="button"
              data-testid={`arena-class-${opt.slug}`}
              aria-pressed={selectedClass === opt.slug}
              onClick={() => {
                matchAudio.playUiSelect();
                setSelectedClass(opt.slug);
              }}
              className="pk-tile h-[126px]"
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

        <div className="pk-paper flex flex-wrap items-center justify-between gap-3 px-4 py-3">
          <div>
            <h3 className="font-[family-name:var(--pk-display)] text-[20px]">
              {t('30-Card Draft Arena')}
            </h3>
            <p className="text-[15px] font-semibold text-[#4d2c10]">
              {t('Draft 10 bundles (Round 10 Legendary Trio) using zero owned cards. Win 5+ for free Class Packs!')}
            </p>
          </div>
          <button
            type="button"
            data-testid="arena-start-run-button"
            disabled={isBusy}
            onClick={() => {
              matchAudio.playUiSelect();
              onStartRun(selectedClass);
            }}
            className="pk-btn min-w-[190px] text-[18px]"
          >
            {isBusy ? t('Starting...') : t('Enter Arena (Free)')}
          </button>
        </div>
      </div>
    );
  }

  const runHero = getStarterClassOption(activeRun.hero_class);

  // Drafting phase: 10 quick rounds of 3-card bundles
  if (activeRun.status === 'drafting') {
    const roundNum = activeRun.draft_step + 1;
    const isLegendaryRound = roundNum >= activeRun.total_draft_steps;

    return (
      <div data-testid="arena-draft-panel" className="pk-scroll flex h-full flex-col gap-3 pr-1">
        <div className="pk-socket flex flex-wrap items-center justify-between gap-2 px-3 py-2">
          <div className="flex items-center gap-2">
            {runHero && <HeroPortrait option={runHero} className="h-9 w-9 !border-[3px]" />}
            <span className="pk-title text-[20px]">
              {t('Draft Round {0} / {1}', roundNum, activeRun.total_draft_steps)}
              {isLegendaryRound ? ` · ${t('Legendary Trio!')}` : ''}
            </span>
          </div>
          <div className="flex items-center gap-3">
            <span className="text-[15px] font-bold text-[#f3dcae]">
              {t('Deck: {0}/30', activeRun.deck.length)}
            </span>
            <button
              type="button"
              data-testid="arena-abandon-draft-button"
              disabled={isBusy}
              onClick={() => {
                matchAudio.playUiClick();
                onAbandonRun(activeRun.id);
              }}
              className="pk-btn pk-btn--stone pk-btn--small"
            >
              {t('Retire')}
            </button>
          </div>
        </div>

        {/* 10-step draft progress dots */}
        <div className="flex items-center justify-center gap-1.5">
          {Array.from({ length: activeRun.total_draft_steps }, (_, i) => {
            const done = i < activeRun.draft_step;
            const current = i === activeRun.draft_step;
            const finalRound = i === activeRun.total_draft_steps - 1;
            return (
              <span
                key={i}
                className={`flex h-7 w-7 items-center justify-center rounded-full font-[family-name:var(--pk-display)] text-[13px] shadow-[0_0_0_2px_#1f1005] ${
                  done
                    ? 'bg-[#5ab83b] text-[#fff8e2]'
                    : current
                      ? finalRound
                        ? 'bg-[#e38f1c] text-[#fff8e2] ring-2 ring-[#ffe38a]'
                        : 'bg-[#f2c14e] text-[#2a170a]'
                      : 'bg-[#3e2918] text-[#a78d6a]'
                }`}
              >
                {i + 1}
              </span>
            );
          })}
        </div>

        <p className="text-center text-[15px] font-semibold text-[#f3dcae]">
          {isLegendaryRound
            ? t('Final pick! Each bundle includes a guaranteed Legendary Pokémon.')
            : t('Choose 1 of 3 bundles (+3 cards) to shape your 30-card Arena deck.')}
        </p>

        <div className="grid flex-1 grid-cols-1 gap-3 sm:grid-cols-3">
          {activeRun.choices.map((opt, idx) => (
            <button
              key={`${opt.title}-${idx}`}
              type="button"
              data-testid={`arena-draft-option-${idx}`}
              disabled={isBusy}
              onClick={() => {
                matchAudio.playCardFlip();
                onPickDraft(activeRun.id, idx);
              }}
              className={`pk-paper flex flex-col justify-between gap-2 px-3.5 py-3 text-left transition-all hover:-translate-y-0.5 hover:ring-4 hover:ring-[#f2c14e] disabled:opacity-50 ${
                isLegendaryRound ? 'ring-2 ring-[#e6a938]' : ''
              }`}
            >
              <div>
                <div className="font-[family-name:var(--pk-display)] text-[18px] text-[#6d3d0c]">
                  {t(opt.title)}
                </div>
                <ul className="mt-2 flex flex-col gap-1.5 text-[14px] font-bold text-[#2a170a]">
                  {opt.cards.map((cid, cidx) => {
                    const card = getCatalogCard(cid);
                    return (
                      <li
                        key={`${cid}-${cidx}`}
                        className="flex items-center justify-between gap-2 border-b border-[#d6b785]/70 pb-1 last:border-b-0"
                      >
                        <span className="truncate">{card?.name ?? cid}</span>
                        <span className="shrink-0 font-[family-name:var(--pk-display)] text-[#2363a6]">
                          {card?.cost ?? 0}M
                        </span>
                      </li>
                    );
                  })}
                </ul>
              </div>
              <span className="pk-btn pk-btn--small mt-2 w-full text-center">
                {t('Pick Bundle')}
              </span>
            </button>
          ))}
        </div>
      </div>
    );
  }

  // Ready state: play Arena PvP or Arena AI up to 7 Wins / 3 Losses!
  return (
    <div data-testid="arena-ready-panel" className="flex h-full flex-col gap-3">
      <div className="pk-socket flex flex-wrap items-center justify-between gap-2 px-3 py-2">
        <div className="flex items-center gap-2.5">
          {runHero && <HeroPortrait option={runHero} className="h-10 w-10 !border-[3px]" />}
          <div>
            <div className="pk-title text-[20px] leading-none">
              {t('Draft Arena · {0}', runHero?.displayLabel ?? activeRun.hero_class)}
            </div>
            <span className="text-[14px] font-semibold text-[#dcc299]">
              {t('30-Card Drafted Deck · {0}W - {1}L', activeRun.wins, activeRun.losses)}
            </span>
          </div>
        </div>

        <button
          type="button"
          data-testid="arena-abandon-button"
          disabled={isBusy}
          onClick={() => {
            matchAudio.playUiClick();
            onAbandonRun(activeRun.id);
          }}
          className="pk-btn pk-btn--stone pk-btn--small"
        >
          {t('Retire & Claim')}
        </button>
      </div>

      {/* Win / Loss tracker */}
      <div className="pk-paper flex flex-wrap items-center justify-around gap-4 px-4 py-3">
        <div className="flex flex-col items-center gap-1.5">
          <span className="font-[family-name:var(--pk-display)] text-[16px] text-[#2c6b1c]">
            {t('Wins ({0}/{1})', activeRun.wins, activeRun.max_wins)}
          </span>
          <div className="flex items-center gap-1.5">
            {Array.from({ length: activeRun.max_wins }, (_, i) => (
              <span
                key={i}
                className={`flex h-7 w-7 items-center justify-center rounded-full font-[family-name:var(--pk-display)] text-[13px] shadow-[0_0_0_2px_#1f1005] ${
                  i < activeRun.wins
                    ? 'bg-[#5ab83b] text-[#fff8e2]'
                    : 'bg-[#e3cfa9] text-[#7c5c34]'
                }`}
              >
                {i + 1}
              </span>
            ))}
          </div>
        </div>

        <div className="flex flex-col items-center gap-1.5">
          <span className="font-[family-name:var(--pk-display)] text-[16px] text-[#9c2419]">
            {t('Losses ({0}/{1})', activeRun.losses, activeRun.max_losses)}
          </span>
          <div className="flex items-center gap-1.5">
            {Array.from({ length: activeRun.max_losses }, (_, i) => (
              <span
                key={i}
                className={`flex h-7 w-7 items-center justify-center rounded-full font-[family-name:var(--pk-display)] text-[14px] shadow-[0_0_0_2px_#1f1005] ${
                  i < activeRun.losses
                    ? 'bg-[#c5301f] text-[#fff8e2]'
                    : 'bg-[#e3cfa9] text-[#7c5c34]'
                }`}
              >
                X
              </span>
            ))}
          </div>
        </div>
      </div>

      {/* Reward payout preview */}
      <div className="pk-socket flex flex-wrap items-center justify-between gap-2 px-3 py-2 text-[14px] font-semibold text-[#f3dcae]">
        <span>
          {t('Current Payout: +{0}G · +{1} Dust', 40 + activeRun.wins * 35, 25 + activeRun.wins * 25)}
          {activeRun.wins >= 5
            ? ` · ${t('+{0} Class Pack', activeRun.wins >= 7 ? 2 : 1)}`
            : ` · ${t('5W = +1 Class Pack · 7W = +2 Packs')}`}
        </span>
      </div>

      {/* Battle launch buttons */}
      <div className="pk-paper mt-auto flex flex-col items-center justify-between gap-3 px-5 py-4 sm:flex-row">
        <div className="text-center sm:text-left">
          <h3 className="font-[family-name:var(--pk-display)] text-[21px]">
            {t('Ready for Arena Battle')}
          </h3>
          <p className="text-[14px] font-semibold text-[#4d2c10]">
            {t('Queue against another Arena drafter online, or challenge an Arena AI deck immediately.')}
          </p>
        </div>

        <div className="flex shrink-0 flex-wrap justify-center gap-2.5">
          <button
            type="button"
            data-testid="arena-battle-pvp-button"
            disabled={!isConnected || isBusy}
            onClick={() => {
              matchAudio.playUiSelect();
              onQueueArenaPvp(activeRun.id);
            }}
            className="pk-btn text-[17px]"
          >
            {t('Arena PvP')}
          </button>
          <button
            type="button"
            data-testid="arena-battle-ai-button"
            disabled={!isConnected || isBusy}
            onClick={() => {
              matchAudio.playUiSelect();
              onStartArenaAi(activeRun.id);
            }}
            className="pk-btn pk-btn--stone text-[17px]"
          >
            {t('Arena AI')}
          </button>
        </div>
      </div>
    </div>
  );
};
