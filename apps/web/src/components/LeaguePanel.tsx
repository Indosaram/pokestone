import React, { useMemo, useState } from 'react';
import { getBadgeIcon, getLeagueBossPortrait } from '../assets/manifest';
import { HeroPortrait, classTone } from './HeroPortrait';
import { getStarterClassOption } from '../state/authStore';
import type {
  LeagueBossStatus,
  LeagueDifficulty,
  LeagueStatusResponse,
} from '../state/metaApi';
import { matchAudio } from '../audio/matchAudio';
import { serverText, t } from '../i18n';

export interface LeaguePanelProps {
  status: LeagueStatusResponse | null;
  isLoading: boolean;
  canLaunch: boolean;
  hasDeck: boolean;
  onChallengeBoss: (bossId: string, difficulty: LeagueDifficulty) => void;
  onNavigateToDeckBuilder: () => void;
}

export const LeaguePanel: React.FC<LeaguePanelProps> = ({
  status,
  isLoading,
  canLaunch,
  hasDeck,
  onChallengeBoss,
  onNavigateToDeckBuilder,
}) => {
  const [region, setRegion] = useState<'kanto' | 'elite_four'>('kanto');
  const [difficulty, setDifficulty] = useState<LeagueDifficulty>('normal');
  const [selectedBossId, setSelectedBossId] = useState<string>('gym_1_steven');

  const allBosses = status?.bosses ?? [];
  const bosses = useMemo(
    () => allBosses.filter((b) => (b.region ?? 'kanto') === region),
    [allBosses, region],
  );
  const selectedBoss: LeagueBossStatus | undefined = useMemo(
    () => bosses.find((b) => b.id === selectedBossId) ?? bosses[0],
    [bosses, selectedBossId],
  );

  const isElite = difficulty === 'elite';
  const eliteUnlocked = status?.elite_unlocked ?? false;
  const activeBadges = isElite ? (status?.elite_badges ?? 0) : (status?.normal_badges ?? 0);
  const eliteFourClears = useMemo(
    () =>
      allBosses
        .filter((b) => b.region === 'elite_four')
        .filter((b) => (isElite ? b.elite_cleared : b.normal_cleared)).length,
    [allBosses, isElite],
  );
  const hasEliteFour = allBosses.some((b) => b.region === 'elite_four');

  const selectedUnlocked = selectedBoss
    ? isElite
      ? selectedBoss.elite_unlocked
      : selectedBoss.normal_unlocked
    : false;
  const selectedCleared = selectedBoss
    ? isElite
      ? selectedBoss.elite_cleared
      : selectedBoss.normal_cleared
    : false;
  const selectedGimmick = selectedBoss
    ? isElite
      ? selectedBoss.elite_gimmick
      : selectedBoss.normal_gimmick
    : '';
  const selectedHero = selectedBoss ? getStarterClassOption(selectedBoss.hero_class) : undefined;

  if (isLoading && !status) {
    return (
      <div className="m-auto py-12 text-center text-[19px] font-semibold text-[#f3dcae]">
        {t('Preparing Pokemon League roster...')}
      </div>
    );
  }

  return (
    <div data-testid="league-panel" className="flex h-full flex-col gap-3">
      {/* Header strip: Region Tabs + Badge Case + Normal/Elite switch */}
      <div className="pk-socket flex flex-wrap items-center justify-between gap-2 px-3 py-2">
        <div className="flex flex-wrap items-center gap-2">
          {hasEliteFour && (
            <div className="flex items-center gap-1" role="group" aria-label={t('League region')}>
              <button
                type="button"
                data-testid="league-region-kanto"
                aria-pressed={region === 'kanto'}
                onClick={() => {
                  matchAudio.playUiSelect();
                  setRegion('kanto');
                }}
                className="pk-tab !min-h-8 !px-2.5 !py-1 text-[14px]"
              >
                {t('Kanto')}
              </button>
              <button
                type="button"
                data-testid="league-region-elite_four"
                aria-pressed={region === 'elite_four'}
                disabled={!eliteUnlocked}
                title={
                  eliteUnlocked
                    ? t('Indigo Elite Four')
                    : t('Defeat Champion Red in Normal mode to unlock the Indigo Elite Four.')
                }
                onClick={() => {
                  matchAudio.playUiSelect();
                  setRegion('elite_four');
                }}
                className="pk-tab !min-h-8 !px-2.5 !py-1 text-[14px] disabled:opacity-45"
              >
                {t('Elite Four')}
              </button>
            </div>
          )}

          {region === 'kanto' ? (
            <>
              <span className="pk-title text-[17px]">
                {isElite ? t('Elite Badges') : t('Gym Badges')} ({activeBadges}/8)
              </span>
              <div className="flex items-center gap-1">
                {bosses
                  .filter((b) => !b.is_champion && b.badge_key)
                  .map((b) => {
                    const earned = isElite ? b.elite_cleared : b.normal_cleared;
                    const badge = b.badge_key ? getBadgeIcon(b.badge_key) : undefined;
                    return (
                      <img
                        key={b.id}
                        src={badge?.iconUrl}
                        alt={b.badge_name ?? b.trainer_name}
                        title={b.badge_name ?? b.trainer_name}
                        data-earned={earned ? 'true' : 'false'}
                        className={`h-6 w-6 object-contain transition-all ${
                          earned
                            ? 'drop-shadow-[0_0_6px_rgba(242,193,78,0.85)]'
                            : 'opacity-25 grayscale'
                        }`}
                      />
                    );
                  })}
              </div>
            </>
          ) : (
            <span className="pk-title text-[17px]">
              {t('Indigo Elite Four')} ({eliteFourClears}/4)
            </span>
          )}
        </div>

        <div className="flex items-center gap-1" role="group" aria-label={t('League difficulty')}>
          <button
            type="button"
            data-testid="league-diff-normal"
            aria-pressed={!isElite}
            onClick={() => {
              matchAudio.playUiSelect();
              setDifficulty('normal');
            }}
            className="pk-tab !min-h-8 !px-3 !py-1 text-[15px]"
          >
            {t('Normal')}
          </button>
          <button
            type="button"
            data-testid="league-diff-elite"
            aria-pressed={isElite}
            disabled={!eliteUnlocked}
            title={eliteUnlocked ? t('Elite League') : t('Defeat Champion Red in Normal mode to unlock Elite League.')}
            onClick={() => {
              matchAudio.playUiSelect();
              setDifficulty('elite');
            }}
            className="pk-tab !min-h-8 !px-3 !py-1 text-[15px] disabled:opacity-45"
          >
            {t('Elite')}
          </button>
        </div>
      </div>

      {/* Boss grid: Kanto (8 Gyms + Champion Red) or Indigo Elite Four (4 Masters) */}
      <div
        className={`pk-scroll grid flex-1 gap-2.5 ${
          region === 'elite_four' ? 'grid-cols-2' : 'grid-cols-2 sm:grid-cols-3'
        }`}
      >
        {bosses.map((boss) => {
          const hero = getStarterClassOption(boss.hero_class);
          const unlocked = isElite ? boss.elite_unlocked : boss.normal_unlocked;
          const cleared = isElite ? boss.elite_cleared : boss.normal_cleared;
          const badge = boss.badge_key ? getBadgeIcon(boss.badge_key) : undefined;
          const isSelected = selectedBoss?.id === boss.id;

          return (
            <button
              key={boss.id}
              type="button"
              data-testid={`league-boss-${boss.id}`}
              aria-pressed={isSelected}
              onClick={() => {
                matchAudio.playUiSelect();
                setSelectedBossId(boss.id);
              }}
              className={`pk-tile relative ${
                region === 'elite_four'
                  ? 'h-[155px]'
                  : boss.is_champion
                    ? 'sm:col-span-3 !h-[112px]'
                    : 'h-[126px]'
              } ${!unlocked ? 'opacity-55 grayscale' : ''}`}
              style={hero ? classTone(hero) : undefined}
            >
              {hero && (
                <img
                  src={getLeagueBossPortrait(boss.id) ?? hero.hero.trainerPortrait}
                  alt={boss.trainer_name}
                  className={`absolute inset-0 h-full w-full object-cover ${
                    region !== 'elite_four' && boss.is_champion
                      ? 'object-[50%_38%]'
                      : 'object-[50%_15%]'
                  }`}
                />
              )}
              <div className="absolute right-2 top-2 flex items-center gap-1">
                {badge && (
                  <img
                    src={badge.iconUrl}
                    alt=""
                    className={`h-6 w-6 object-contain ${cleared ? '' : 'opacity-35 grayscale'}`}
                  />
                )}
                {cleared && (
                  <span className="rounded bg-[#2b6b1c]/90 px-1.5 py-0.5 text-[12px] font-bold text-[#e6ffd8] shadow-[0_0_0_1px_#142a0d]">
                    {t('Cleared')}
                  </span>
                )}
                {!unlocked && (
                  <span className="rounded bg-[#1f1005]/90 px-1.5 py-0.5 text-[12px] font-bold text-[#dcc299]">
                    {t('Locked')}
                  </span>
                )}
              </div>
              <span className="pk-tile__name">
                {boss.is_champion
                  ? `${t('Champion')} · ${t(boss.trainer_name)}`
                  : `#${boss.order} ${t(boss.trainer_name)}`}
              </span>
            </button>
          );
        })}
      </div>

      {/* Selected Boss detail card & Challenge action */}
      {selectedBoss && (
        <div className="pk-paper flex flex-col gap-2 px-4 py-3 sm:flex-row sm:items-center sm:justify-between">
          <div className="flex items-center gap-3">
            {selectedHero && (
              <HeroPortrait
                option={selectedHero}
                portraitSrc={getLeagueBossPortrait(selectedBoss.id)}
                className="h-14 w-14 shrink-0 !border-[4px]"
              />
            )}
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-2">
                <h3 className="font-[family-name:var(--pk-display)] text-[21px] leading-none">
                  {isElite ? `${t('Elite')} ` : ''}
                  {t(selectedBoss.trainer_name)}
                </h3>
                <span className="text-[14px] font-bold text-[#7a4b14]">
                  {selectedHero?.displayLabel}
                </span>
              </div>
              <p className="mt-0.5 text-[15px] font-semibold leading-snug text-[#4d2c10]">
                {serverText(selectedGimmick)}
              </p>
              <p className="mt-0.5 text-[14px] font-bold text-[#7c4d0f]">
                {selectedCleared
                  ? t('Rematch bonus: +{0}G · +{1} Dust', isElite ? 40 : 20, isElite ? 25 : 10)
                  : t(
                      'First clear: +{0}G · +{1} Dust · {2} Class Pack',
                      isElite ? selectedBoss.elite_first_reward_gold : selectedBoss.normal_first_reward_gold,
                      isElite ? selectedBoss.elite_first_reward_dust : selectedBoss.normal_first_reward_dust,
                      isElite ? selectedBoss.elite_first_reward_packs : selectedBoss.normal_first_reward_packs,
                    )}
              </p>
            </div>
          </div>

          <div className="flex shrink-0 flex-col items-end gap-1">
            {!hasDeck ? (
              <button
                type="button"
                onClick={() => {
                  matchAudio.playUiSelect();
                  onNavigateToDeckBuilder();
                }}
                className="pk-btn pk-btn--small"
              >
                {t('Build a Deck')}
              </button>
            ) : (
              <button
                type="button"
                data-testid="league-challenge-button"
                disabled={!canLaunch || !selectedUnlocked}
                onClick={() => {
                  matchAudio.playUiSelect();
                  onChallengeBoss(selectedBoss.id, difficulty);
                }}
                className="pk-btn min-w-[170px] text-[18px]"
              >
                {selectedCleared ? t('Rematch') : t('Challenge')}
              </button>
            )}
            {status && status.hall_of_fame_classes.length > 0 && (
              <span className="text-[13px] font-bold text-[#5b3a1c]">
                {t('Hall of Fame: {0}/9 classes', status.hall_of_fame_classes.length)}
              </span>
            )}
          </div>
        </div>
      )}
    </div>
  );
};
