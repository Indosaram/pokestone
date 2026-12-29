import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { assetManifest } from '../assets/manifest';
import { GameIcon } from '../components/GameIcon';
import { PartnerSprite } from '../components/PartnerCompanion';
import { getStarterClassOption, syncAccountEconomy, useAuthStore } from '../state/authStore';
import {
  equipCosmetic,
  fetchCosmetics,
  fetchDailyTowerLeaderboard,
  fetchLeaderboard,
  type CosmeticsResponse,
  type DailyTowerLeaderboardResponse,
  type LeaderboardResponse,
} from '../state/metaApi';
import { matchAudio } from '../audio/matchAudio';
import { pokemonName, t } from '../i18n';

export interface LeaderboardPageProps {
  fetchImpl?: typeof fetch;
  initialTab?: BoardTab;
}

type BoardTab = 'pvp' | 'tower' | 'daily' | 'league' | 'cosmetics';

const TITLE_LABELS: Record<string, string> = {
  rookie_trainer: 'Rookie Trainer',
  kanto_badge_master: 'Kanto Badge Master',
  indigo_champion: 'Indigo Champion',
  elite_conqueror: 'Elite Conqueror',
  tower_tycoon: 'Tower Tycoon',
  endless_legend: 'Endless Legend',
  master_ball_ace: 'Master Ball Ace',
  pokedex_professor: 'Pokédex Professor',
  arena_architect: 'Arena Architect',
  journey_master: 'Journey Master',
  battle_veteran: 'Battle Veteran',
  master_esper: 'Esper Master',
  master_steel_rock: 'Steel-Rock Master',
  master_fire: 'Fire Master',
  master_electric: 'Electric Master',
  master_fairy: 'Fairy Master',
  master_dark_poison: 'Dark-Poison Master',
  master_water: 'Water Master',
  master_ghost: 'Ghost Master',
  master_grass: 'Grass Master',
};

function formatTitle(titleId?: string): string | null {
  if (!titleId || titleId === 'rookie_trainer') return null;
  return t(TITLE_LABELS[titleId] ?? titleId);
}

export const LeaderboardPage: React.FC<LeaderboardPageProps> = ({
  fetchImpl = fetch,
  initialTab = 'pvp',
}) => {
  const auth = useAuthStore();
  const [tab, setTab] = useState<BoardTab>(initialTab);
  const [data, setData] = useState<LeaderboardResponse | null>(null);
  const [dailyData, setDailyData] = useState<DailyTowerLeaderboardResponse | null>(null);
  const [cosmetics, setCosmetics] = useState<CosmeticsResponse | null>(null);
  const [isLoading, setIsLoading] = useState(true);
  const [isEquipping, setIsEquipping] = useState(false);
  const [partnerSearch, setPartnerSearch] = useState('');
  const [partnerOwnedOnly, setPartnerOwnedOnly] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setTab(initialTab);
  }, [initialTab]);

  const loadBoard = useCallback(async () => {
    if (!auth.sessionToken) return;
    setIsLoading(true);
    setError(null);
    try {
      const [lbResult, dailyResult, cosResult] = await Promise.allSettled([
        fetchLeaderboard(auth.sessionToken, fetchImpl),
        fetchDailyTowerLeaderboard(auth.sessionToken, fetchImpl),
        fetchCosmetics(auth.sessionToken, fetchImpl),
      ]);
      if (lbResult.status === 'fulfilled') {
        setData(lbResult.value);
      } else {
        setError(
          lbResult.reason instanceof Error
            ? lbResult.reason.message
            : t('Could not load Hall of Fame rankings.'),
        );
      }
      if (dailyResult.status === 'fulfilled') setDailyData(dailyResult.value);
      if (cosResult.status === 'fulfilled') setCosmetics(cosResult.value);
    } finally {
      setIsLoading(false);
    }
  }, [auth.sessionToken, fetchImpl]);

  useEffect(() => {
    void loadBoard();
  }, [loadBoard]);

  const handleEquipCosmetic = async (payload: {
    title?: string;
    card_back?: string;
    partner_dex_id?: number;
    partner_shiny?: boolean;
  }) => {
    if (!auth.sessionToken || isEquipping) return;
    setIsEquipping(true);
    setError(null);
    try {
      const updated = await equipCosmetic(auth.sessionToken, payload, fetchImpl);
      setCosmetics(updated);
      syncAccountEconomy({
        equipped_title: updated.equipped_title,
        equipped_card_back: updated.equipped_card_back,
        ...(typeof updated.equipped_partner_dex_id === 'number' &&
        updated.equipped_partner_dex_id > 0
          ? { equipped_partner_dex_id: updated.equipped_partner_dex_id }
          : {}),
        ...(typeof updated.equipped_partner_shiny === 'boolean'
          ? { equipped_partner_shiny: updated.equipped_partner_shiny }
          : {}),
      });
      matchAudio.playUiSelect();
    } catch (err) {
      setError(err instanceof Error ? err.message : t('Could not equip cosmetic.'));
    } finally {
      setIsEquipping(false);
    }
  };

  const partnerList = useMemo(() => cosmetics?.partners ?? [], [cosmetics?.partners]);
  const equippedPartner = useMemo(
    () =>
      partnerList.find((p) => p.equipped) ??
      partnerList.find((p) => p.dex_id === cosmetics?.equipped_partner_dex_id) ??
      null,
    [partnerList, cosmetics?.equipped_partner_dex_id],
  );
  const unlockedPartnerCount = useMemo(
    () => partnerList.filter((p) => p.unlocked).length,
    [partnerList],
  );
  const filteredPartners = useMemo(() => {
    const q = partnerSearch.trim().toLowerCase();
    return partnerList.filter((item) => {
      if (partnerOwnedOnly && !item.unlocked) return false;
      if (!q) return true;
      const localized = pokemonName(item.name, item.dex_id).toLowerCase();
      return (
        localized.includes(q) ||
        item.name.toLowerCase().includes(q) ||
        String(item.dex_id).includes(q)
      );
    });
  }, [partnerList, partnerOwnedOnly, partnerSearch]);

  const myNick = auth.account?.nickname;
  const totalCollectible = data?.total_collectible ?? 247;

  return (
    <main data-testid="leaderboard-page" className="pk-stage flex flex-col gap-3 px-4 pb-4 pt-5">
      <div className="mx-auto flex w-full max-w-[1100px] flex-1 flex-col pk-panel px-5 pb-5 lg:min-h-0">
        <h2 className="pk-heading self-center">{t('Hall of Fame')}</h2>

        <div className="mt-3 flex flex-wrap items-center justify-between gap-3">
          <div role="tablist" aria-label={t('Leaderboard category')} className="pk-socket flex flex-wrap gap-1 p-1">
            {(
              [
                { id: 'pvp', label: t('PvP Ranked') },
                { id: 'tower', label: t('Battle Tower') },
                { id: 'daily', label: t('Daily Tower') },
                { id: 'league', label: t('League & Pokédex') },
                { id: 'cosmetics', label: t('Partner & Cosmetics') },
              ] as const
            ).map((item) => (
              <button
                key={item.id}
                type="button"
                role="tab"
                data-testid={`leaderboard-tab-${item.id}`}
                aria-selected={tab === item.id}
                onClick={() => {
                  matchAudio.playUiSelect();
                  setTab(item.id);
                }}
                className="pk-tab"
              >
                {item.label}
              </button>
            ))}
          </div>

          <div className="flex items-center gap-2.5">
            {data?.season_id && (
              <span
                data-testid="leaderboard-season-badge"
                className="pk-socket px-3 py-1 text-[14px] font-bold text-[#f2c14e]"
              >
                {t('Season {0}', data.season_id)}
              </span>
            )}
            <button
              type="button"
              onClick={() => {
                matchAudio.playUiClick();
                void loadBoard();
              }}
              className="pk-btn pk-btn--stone pk-btn--small"
            >
              {t('Refresh')}
            </button>
          </div>
        </div>

        {error && (
          <div role="alert" className="pk-message pk-message--error mt-3">
            {error}
          </div>
        )}

        <div className="pk-paper pk-scroll mt-3 flex-1 overflow-y-auto px-5 py-4">
          {isLoading && !data ? (
            <p className="py-12 text-center text-[19px] font-semibold">{t('Loading rankings...')}</p>
          ) : tab === 'pvp' ? (
            <table data-testid="leaderboard-pvp-table" className="w-full text-left text-[16px]">
              <thead>
                <tr className="border-b-2 border-[#b9925c] font-[family-name:var(--pk-display)] text-[17px] text-[#6d3d0c]">
                  <th className="py-2 pr-3">#</th>
                  <th className="py-2 pr-3">{t('Trainer')}</th>
                  <th className="py-2 pr-3">{t('Tier')}</th>
                  <th className="py-2 pr-3 text-right">RP</th>
                  <th className="py-2 text-right">{t('W / L')}</th>
                </tr>
              </thead>
              <tbody>
                {(data?.pvp_ranked ?? []).map((row) => {
                  const ballIcon = assetManifest.items[row.tier_id]?.iconUrl;
                  const isMe = row.nickname === myNick;
                  const titleText = formatTitle(row.equipped_title);
                  return (
                    <tr
                      key={`${row.rank}-${row.nickname}`}
                      className={`border-b border-[#d6b785] font-semibold ${
                        isMe ? 'bg-[#f4d78b]/45' : ''
                      }`}
                    >
                      <td className="py-2 pr-3 font-[family-name:var(--pk-display)] text-[18px]">
                        {row.rank}
                      </td>
                      <td className="py-2 pr-3">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span>{row.nickname}</span>
                          {titleText && (
                            <span className="rounded bg-[#5c350a] px-1.5 py-0.5 text-[11px] font-bold text-[#ffe599]">
                              {titleText}
                            </span>
                          )}
                        </div>
                      </td>
                      <td className="py-2 pr-3">
                        <span className="inline-flex items-center gap-1.5">
                          {ballIcon && <img src={ballIcon} alt="" className="h-6 w-6 object-contain" />}
                          {t(row.tier_name)}
                        </span>
                      </td>
                      <td className="py-2 pr-3 text-right font-[family-name:var(--pk-display)] text-[#7c4d0f]">
                        {row.rp}
                      </td>
                      <td className="py-2 text-right tabular-nums">
                        {row.wins} / {row.losses}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          ) : tab === 'tower' ? (
            (data?.battle_tower ?? []).length === 0 ? (
              <p className="py-12 text-center text-[18px] font-semibold">
                {t('No Battle Tower climbers recorded yet. Be the first to enter!')}
              </p>
            ) : (
              <table data-testid="leaderboard-tower-table" className="w-full text-left text-[16px]">
                <thead>
                  <tr className="border-b-2 border-[#b9925c] font-[family-name:var(--pk-display)] text-[17px] text-[#6d3d0c]">
                    <th className="py-2 pr-3">#</th>
                    <th className="py-2 pr-3">{t('Trainer')}</th>
                    <th className="py-2 pr-3">{t('Class')}</th>
                    <th className="py-2 pr-3 text-right">{t('Highest Floor')}</th>
                    <th className="py-2 text-right">{t('7F Clears')}</th>
                  </tr>
                </thead>
                <tbody>
                  {(data?.battle_tower ?? []).map((row) => {
                    const cls = getStarterClassOption(row.hero_class);
                    const isMe = row.nickname === myNick;
                    return (
                      <tr
                        key={`${row.rank}-${row.nickname}`}
                        className={`border-b border-[#d6b785] font-semibold ${
                          isMe ? 'bg-[#f4d78b]/45' : ''
                        }`}
                      >
                        <td className="py-2 pr-3 font-[family-name:var(--pk-display)] text-[18px]">
                          {row.rank}
                        </td>
                        <td className="py-2 pr-3">{row.nickname}</td>
                        <td className="py-2 pr-3">{cls?.displayLabel ?? row.hero_class}</td>
                        <td className="py-2 pr-3 text-right font-[family-name:var(--pk-display)] text-[#7c4d0f]">
                          {row.endless_mode ? `∞ F${row.highest_floor}` : `F${row.highest_floor}`}
                        </td>
                        <td className="py-2 text-right tabular-nums">{row.total_clears}</td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            )
          ) : tab === 'daily' ? (
            <div data-testid="leaderboard-daily-section" className="flex flex-col gap-3">
              <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#c9a36a] pb-2">
                <h3 className="font-[family-name:var(--pk-display)] text-[19px] text-[#6d3d0c]">
                  {t('Daily Seed Battle Tower · {0}', dailyData?.daily_key ?? '')}
                </h3>
                <span className="text-[14px] font-semibold text-[#5a3714]">
                  {t('Every trainer shares the exact same RNG seed, draft buckets & boss order today.')}
                </span>
              </div>
              {(dailyData?.entries ?? []).length === 0 ? (
                <p className="py-10 text-center text-[18px] font-semibold">
                  {t('No Daily Seed runs recorded today yet. Start a Daily Seed run in the Battle Tower!')}
                </p>
              ) : (
                <table data-testid="leaderboard-daily-table" className="w-full text-left text-[16px]">
                  <thead>
                    <tr className="border-b-2 border-[#b9925c] font-[family-name:var(--pk-display)] text-[17px] text-[#6d3d0c]">
                      <th className="py-2 pr-3">#</th>
                      <th className="py-2 pr-3">{t('Trainer')}</th>
                      <th className="py-2 pr-3">{t('Class')}</th>
                      <th className="py-2 pr-3 text-right">{t('Highest Floor')}</th>
                      <th className="py-2 text-right">{t('Wins')}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {(dailyData?.entries ?? []).map((row) => {
                      const cls = getStarterClassOption(row.hero_class);
                      const isMe = row.nickname === myNick;
                      return (
                        <tr
                          key={`${row.rank}-${row.nickname}`}
                          className={`border-b border-[#d6b785] font-semibold ${
                            isMe ? 'bg-[#f4d78b]/45' : ''
                          }`}
                        >
                          <td className="py-2 pr-3 font-[family-name:var(--pk-display)] text-[18px]">
                            {row.rank}
                          </td>
                          <td className="py-2 pr-3">{row.nickname}</td>
                          <td className="py-2 pr-3">{cls?.displayLabel ?? row.hero_class}</td>
                          <td className="py-2 pr-3 text-right font-[family-name:var(--pk-display)] text-[#7c4d0f]">
                            {row.endless_mode ? `∞ F${row.highest_floor}` : `F${row.highest_floor}`}
                          </td>
                          <td className="py-2 text-right tabular-nums">{row.wins}</td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              )}
            </div>
          ) : tab === 'league' ? (
            <table data-testid="leaderboard-league-table" className="w-full text-left text-[16px]">
              <thead>
                <tr className="border-b-2 border-[#b9925c] font-[family-name:var(--pk-display)] text-[17px] text-[#6d3d0c]">
                  <th className="py-2 pr-3">#</th>
                  <th className="py-2 pr-3">{t('Trainer')}</th>
                  <th className="py-2 pr-3 text-right">{t('Badges')}</th>
                  <th className="py-2 pr-3 text-right">{t('Hall of Fame')}</th>
                  <th className="py-2 text-right">{t('Pokédex')}</th>
                </tr>
              </thead>
              <tbody>
                {(data?.league_masters ?? []).map((row) => {
                  const isMe = row.nickname === myNick;
                  const titleText = formatTitle(row.equipped_title);
                  return (
                    <tr
                      key={`${row.rank}-${row.nickname}`}
                      className={`border-b border-[#d6b785] font-semibold ${
                        isMe ? 'bg-[#f4d78b]/45' : ''
                      }`}
                    >
                      <td className="py-2 pr-3 font-[family-name:var(--pk-display)] text-[18px]">
                        {row.rank}
                      </td>
                      <td className="py-2 pr-3">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span>{row.nickname}</span>
                          {titleText && (
                            <span className="rounded bg-[#5c350a] px-1.5 py-0.5 text-[11px] font-bold text-[#ffe599]">
                              {titleText}
                            </span>
                          )}
                        </div>
                      </td>
                      <td className="py-2 pr-3 text-right tabular-nums">{row.badges_count}/8</td>
                      <td className="py-2 pr-3 text-right font-[family-name:var(--pk-display)] text-[#7c4d0f]">
                        {row.hof_count}
                        {row.elite_hof_count > 0 ? ` (${t('Elite')} ${row.elite_hof_count})` : ''}
                      </td>
                      <td className="py-2 text-right tabular-nums">
                        {row.pokedex_unique}/{totalCollectible}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          ) : (
            <div data-testid="leaderboard-cosmetics-panel" className="flex flex-col gap-5">
              {partnerList.length > 0 && (
                <div data-testid="partner-cosmetics-section" className="flex flex-col gap-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div>
                      <h3 className="font-[family-name:var(--pk-display)] text-[20px] text-[#6d3d0c]">
                        {t('Partner Pokémon')}
                      </h3>
                      <p className="text-[13px] font-semibold text-[#5b3a1c]">
                        {t(
                          'Cosmetic tabletop companion — unlocked by collecting Pokémon cards ({0}/{1} unlocked).',
                          unlockedPartnerCount,
                          partnerList.length,
                        )}
                      </p>
                    </div>

                    {equippedPartner && (
                      <div className="flex items-center gap-3 rounded-lg border-2 border-[#c88a1c] bg-[#f7e2a8]/75 px-3 py-2">
                        <PartnerSprite
                          dexId={equippedPartner.dex_id}
                          shiny={equippedPartner.equipped_shiny}
                          name={pokemonName(equippedPartner.name, equippedPartner.dex_id)}
                          size={52}
                        />
                        <div className="flex flex-col gap-1">
                          <span className="font-[family-name:var(--pk-display)] text-[16px] text-[#4a2305]">
                            {pokemonName(equippedPartner.name, equippedPartner.dex_id)}
                          </span>
                          <button
                            type="button"
                            data-testid="partner-shiny-toggle"
                            disabled={!equippedPartner.shiny_unlocked || isEquipping}
                            onClick={() =>
                              void handleEquipCosmetic({
                                partner_dex_id: equippedPartner.dex_id,
                                partner_shiny: !equippedPartner.equipped_shiny,
                              })
                            }
                            className="pk-btn pk-btn--small inline-flex items-center gap-1 disabled:opacity-55"
                          >
                            <GameIcon name="star" className="h-3.5 w-3.5" />
                            <span>
                              {equippedPartner.equipped_shiny
                                ? t('Shiny Active')
                                : equippedPartner.shiny_unlocked
                                  ? t('Switch to Shiny')
                                  : t('Golden Card Required')}
                            </span>
                          </button>
                        </div>
                      </div>
                    )}
                  </div>

                  <div className="flex flex-wrap items-center gap-2">
                    <input
                      type="search"
                      data-testid="partner-search-input"
                      value={partnerSearch}
                      onChange={(e) => setPartnerSearch(e.target.value)}
                      placeholder={t('Search Pokémon...')}
                      className="rounded border-2 border-[#b9925c] bg-[#fff7e3] px-3 py-1.5 text-[14px] font-semibold text-[#2a170a] outline-none focus:border-[#c88a1c]"
                    />
                    <button
                      type="button"
                      data-testid="partner-owned-filter"
                      aria-pressed={partnerOwnedOnly}
                      onClick={() => setPartnerOwnedOnly((prev) => !prev)}
                      className={`rounded border-2 px-3 py-1.5 text-[13px] font-bold ${
                        partnerOwnedOnly
                          ? 'border-[#c88a1c] bg-[#f7e2a8] text-[#4a2305]'
                          : 'border-[#b9925c] bg-[#f6e6c5]/70 text-[#5b3a1c]'
                      }`}
                    >
                      {partnerOwnedOnly ? t('Showing Unlocked') : t('Showing All Species')}
                    </button>
                  </div>

                  <div className="grid max-h-[300px] grid-cols-2 gap-2.5 overflow-y-auto pr-1 sm:grid-cols-3 lg:grid-cols-4">
                    {filteredPartners.map((item) => {
                      const localized = pokemonName(item.name, item.dex_id);
                      return (
                        <div
                          key={item.dex_id}
                          data-testid={`partner-card-${item.dex_id}`}
                          className={`flex flex-col justify-between gap-2 rounded border-2 p-2.5 ${
                            item.equipped
                              ? 'border-[#c88a1c] bg-[#f7e2a8]/70'
                              : item.unlocked
                                ? 'border-[#b9925c] bg-[#f6e6c5]/75'
                                : 'border-[#c7ad82] bg-[#e6d3b1]/45 opacity-65'
                          }`}
                        >
                          <div className="flex items-center gap-2.5">
                            <PartnerSprite
                              dexId={item.dex_id}
                              shiny={item.equipped_shiny}
                              name={localized}
                              size={48}
                            />
                            <div className="min-w-0">
                              <div className="truncate font-[family-name:var(--pk-display)] text-[15px] text-[#5e3107]">
                                {localized}
                              </div>
                              <div className="flex items-center gap-1 text-[11px] font-bold text-[#6e4926]">
                                <span>{t(item.primary_type)}</span>
                                {item.shiny_unlocked && (
                                  <span
                                    title={t('Shiny form unlocked')}
                                    className="inline-flex items-center text-[#b57a09]"
                                  >
                                    <GameIcon name="star" className="h-3 w-3" />
                                  </span>
                                )}
                              </div>
                            </div>
                          </div>
                          <button
                            type="button"
                            data-testid={`equip-partner-${item.dex_id}`}
                            disabled={!item.unlocked || item.equipped || isEquipping}
                            onClick={() =>
                              void handleEquipCosmetic({
                                partner_dex_id: item.dex_id,
                                partner_shiny: false,
                              })
                            }
                            className="pk-btn pk-btn--small w-full disabled:opacity-55"
                          >
                            {item.equipped
                              ? t('Equipped')
                              : item.unlocked
                                ? t('Set Partner')
                                : t('Collect Card')}
                          </button>
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}

              <div>
                <h3 className="mb-2 font-[family-name:var(--pk-display)] text-[20px] text-[#6d3d0c]">
                  {t('Trainer Titles (Earned via Gameplay)')}
                </h3>
                <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3">
                  {(cosmetics?.titles ?? []).map((item) => (
                    <div
                      key={item.id}
                      className={`flex flex-col justify-between gap-2 rounded border-2 p-3 ${
                        item.equipped
                          ? 'border-[#c88a1c] bg-[#f7e2a8]/60'
                          : item.unlocked
                            ? 'border-[#b9925c] bg-[#f6e6c5]/70'
                            : 'border-[#c7ad82] bg-[#e6d3b1]/50 opacity-70'
                      }`}
                    >
                      <div>
                        <div className="font-[family-name:var(--pk-display)] text-[17px] text-[#5e3107]">
                          {t(item.name)}
                        </div>
                        <p className="mt-0.5 text-[13px] font-semibold text-[#4a2b0f]">
                          {t(item.requirement)}
                        </p>
                      </div>
                      <button
                        type="button"
                        data-testid={`equip-title-${item.id}`}
                        disabled={!item.unlocked || item.equipped || isEquipping}
                        onClick={() => void handleEquipCosmetic({ title: item.id })}
                        className="pk-btn pk-btn--small w-full disabled:opacity-55"
                      >
                        {item.equipped ? t('Equipped') : item.unlocked ? t('Equip') : t('Locked')}
                      </button>
                    </div>
                  ))}
                </div>
              </div>

              <div>
                <h3 className="mb-2 font-[family-name:var(--pk-display)] text-[20px] text-[#6d3d0c]">
                  {t('Card Backs')}
                </h3>
                <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3">
                  {(cosmetics?.card_backs ?? []).map((item) => (
                    <div
                      key={item.id}
                      className={`flex flex-col justify-between gap-2.5 rounded border-2 p-3 ${
                        item.equipped
                          ? 'border-[#c88a1c] bg-[#f7e2a8]/60'
                          : item.unlocked
                            ? 'border-[#b9925c] bg-[#f6e6c5]/70'
                            : 'border-[#c7ad82] bg-[#e6d3b1]/50 opacity-70'
                      }`}
                    >
                      <div className="flex items-start gap-3">
                        <div
                          data-testid={`card-back-preview-${item.id}`}
                          data-card-back={item.id}
                          aria-hidden="true"
                          className="pkst-card-back h-[68px] w-[48px] shrink-0 rounded-[6px]"
                        />
                        <div>
                          <div className="font-[family-name:var(--pk-display)] text-[17px] text-[#5e3107]">
                            {t(item.name)}
                          </div>
                          <p className="mt-0.5 text-[13px] font-semibold text-[#4a2b0f]">
                            {t(item.requirement)}
                          </p>
                        </div>
                      </div>
                      <button
                        type="button"
                        data-testid={`equip-card-back-${item.id}`}
                        disabled={!item.unlocked || item.equipped || isEquipping}
                        onClick={() => void handleEquipCosmetic({ card_back: item.id })}
                        className="pk-btn pk-btn--small w-full disabled:opacity-55"
                      >
                        {item.equipped ? t('Equipped') : item.unlocked ? t('Equip') : t('Locked')}
                      </button>
                    </div>
                  ))}
                </div>
              </div>
            </div>
          )}
        </div>
      </div>
    </main>
  );
};
