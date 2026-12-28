import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { assetManifest } from '../assets/manifest';
import { matchAudio } from '../audio/matchAudio';
import { BOARD_THEMES, getBoardArtUrl } from '../boards/boardThemes';
import { ArenaPanel } from '../components/ArenaPanel';
import { HeroPortrait, HeroPowerPreview, classTone } from '../components/HeroPortrait';
import { LeaguePanel } from '../components/LeaguePanel';
import { TowerPanel } from '../components/TowerPanel';
import {
  STARTER_CLASS_OPTIONS,
  getStarterClassOption,
  syncAccountEconomy,
  useAuthStore,
} from '../state/authStore';
import {
  DECK_SIZE,
  fetchDecks,
  type DeckResponse,
} from '../state/collectionApi';
import {
  abandonArenaRun,
  abandonTowerRun,
  claimSeasonReward,
  continueTowerEndless,
  fetchArenaStatus,
  fetchDailyTowerLeaderboard,
  fetchLeagueStatus,
  fetchLobbyPresence,
  fetchRankedStatus,
  fetchTowerStatus,
  pickArenaDraft,
  startArenaRun,
  startTowerRun,
  submitTowerDraft,
  type ArenaStatusResponse,
  type DailyTowerLeaderboardResponse,
  type LeagueDifficulty,
  type LeagueStatusResponse,
  type LobbyPresenceResponse,
  type RankedStatusResponse,
  type TowerStatusResponse,
} from '../state/metaApi';
import {
  matchClient,
  useMatchClient,
  type BoardThemeSelection,
  type MatchClient,
} from '../state/matchClient';
import { t } from '../i18n';

export interface LobbyPageProps {
  onNavigateToShop: () => void;
  onNavigateToDeckBuilder: () => void;
  onEnterActiveMatch?: () => void;
  onTowerModeChange?: (inTower: boolean) => void;
  deckRefreshKey?: number;
  onDecksLoaded?: (decks: DeckResponse[]) => void;
  client?: MatchClient;
  fetchImpl?: typeof fetch;
}

type LobbyMode = 'room' | 'league' | 'tower' | 'arena' | 'ranked' | 'quick' | 'ai';

const ROOM_MUTATOR_OPTIONS: Array<{ id: string; label: string }> = [
  { id: 'inverse_room', label: 'Inverse Room' },
  { id: 'turbo_mana', label: 'Turbo Mana +2' },
  { id: 'unlimited_burst', label: 'Type Burst +8' },
  { id: 'rare_candy_party', label: 'Rare Candy Party' },
  { id: 'choice_band_brawl', label: 'Choice Band +2' },
  { id: 'master_ball_chaos', label: 'Master Ball Chaos' },
];

export const LobbyPage: React.FC<LobbyPageProps> = ({
  onNavigateToShop,
  onNavigateToDeckBuilder,
  onEnterActiveMatch,
  onTowerModeChange,
  deckRefreshKey = 0,
  onDecksLoaded,
  client = matchClient,
  fetchImpl = fetch,
}) => {
  const auth = useAuthStore();
  const matchState = useMatchClient(client);
  const sessionToken = auth.sessionToken;

  const [allDecks, setAllDecks] = useState<DeckResponse[]>([]);
  const [isLoadingDecks, setIsLoadingDecks] = useState(true);
  const [deckLoadError, setDeckLoadError] = useState<string | null>(null);
  const [selectedDeckId, setSelectedDeckId] = useState<number | null>(null);

  const [mode, setMode] = useState<LobbyMode>('room');
  const [selectedTheme, setSelectedTheme] = useState<BoardThemeSelection>('random');
  const [selectedMutators, setSelectedMutators] = useState<string[]>([]);
  const [joinCode, setJoinCode] = useState('');
  const [aiClass, setAiClass] = useState<string>('auto');
  const [copiedCode, setCopiedCode] = useState(false);

  const [leagueStatus, setLeagueStatus] = useState<LeagueStatusResponse | null>(null);
  const [towerStatus, setTowerStatus] = useState<TowerStatusResponse | null>(null);
  const [dailyTowerBoard, setDailyTowerBoard] = useState<DailyTowerLeaderboardResponse | null>(null);
  const [arenaStatus, setArenaStatus] = useState<ArenaStatusResponse | null>(null);
  const [rankedStatus, setRankedStatus] = useState<RankedStatusResponse | null>(null);
  const [presence, setPresence] = useState<LobbyPresenceResponse | null>(null);
  const [isLoadingMeta, setIsLoadingMeta] = useState(false);
  const [isTowerBusy, setIsTowerBusy] = useState(false);
  const [isArenaBusy, setIsArenaBusy] = useState(false);
  const [isSeasonClaiming, setIsSeasonClaiming] = useState(false);
  const [metaNotice, setMetaNotice] = useState<string | null>(null);

  const validDecks = useMemo(
    () => allDecks.filter((deck) => deck.cards.length === DECK_SIZE),
    [allDecks],
  );

  const loadDecks = useCallback(async () => {
    if (!sessionToken) {
      setIsLoadingDecks(false);
      return;
    }
    setIsLoadingDecks(true);
    setDeckLoadError(null);
    try {
      const decks = await fetchDecks(sessionToken, fetchImpl);
      setAllDecks(decks);
      onDecksLoaded?.(decks);
      const legal = decks.filter((d) => d.cards.length === DECK_SIZE);
      setSelectedDeckId((prev) => {
        if (prev !== null && legal.some((d) => d.id === prev)) {
          return prev;
        }
        return legal.length > 0 ? legal[0].id : null;
      });
    } catch (err) {
      setDeckLoadError(
        err instanceof Error ? err.message : t('Could not load your saved League decks.'),
      );
    } finally {
      setIsLoadingDecks(false);
    }
  }, [sessionToken, fetchImpl, onDecksLoaded]);

  const loadMetaStatus = useCallback(async () => {
    if (!sessionToken) return;
    setIsLoadingMeta(true);
    try {
      const [league, tower, dailyBoard, arena, ranked, livePresence] = await Promise.all([
        fetchLeagueStatus(sessionToken, fetchImpl).catch(() => null),
        fetchTowerStatus(sessionToken, fetchImpl).catch(() => null),
        fetchDailyTowerLeaderboard(sessionToken, fetchImpl).catch(() => null),
        fetchArenaStatus(sessionToken, fetchImpl).catch(() => null),
        fetchRankedStatus(sessionToken, fetchImpl).catch(() => null),
        fetchLobbyPresence(sessionToken, fetchImpl).catch(() => null),
      ]);
      if (league) setLeagueStatus(league);
      if (tower) setTowerStatus(tower);
      if (dailyBoard) setDailyTowerBoard(dailyBoard);
      if (arena) setArenaStatus(arena);
      if (ranked) setRankedStatus(ranked);
      if (livePresence) setPresence(livePresence);
    } finally {
      setIsLoadingMeta(false);
    }
  }, [sessionToken, fetchImpl]);

  useEffect(() => {
    void loadDecks();
    void loadMetaStatus();
  }, [loadDecks, loadMetaStatus, deckRefreshKey]);

  const selectedDeck = useMemo(
    () => validDecks.find((d) => d.id === selectedDeckId) ?? null,
    [validDecks, selectedDeckId],
  );

  const isConnected = matchState.connectionStatus === 'authenticated';
  const isBusyWaiting =
    matchState.lobbyStatus.kind === 'room_waiting' ||
    matchState.lobbyStatus.kind === 'queueing';
  const canLaunchMatch =
    isConnected && selectedDeck !== null && !isBusyWaiting && matchState.activeMatch === null;

  useEffect(() => {
    if (matchState.lastError || deckLoadError) {
      matchAudio.playUiError();
    }
  }, [matchState.lastError, deckLoadError]);

  const toggleRoomMutator = (mutatorId: string) => {
    matchAudio.playUiClick();
    setSelectedMutators((prev) =>
      prev.includes(mutatorId) ? prev.filter((id) => id !== mutatorId) : [...prev, mutatorId],
    );
  };

  const handleCreateRoom = () => {
    if (!selectedDeck || !canLaunchMatch) return;
    matchAudio.playUiSelect();
    client.clearError();
    client.createRoom(selectedDeck.id, selectedTheme, selectedMutators);
  };

  const handleJoinRoom = (e: React.FormEvent) => {
    e.preventDefault();
    if (!selectedDeck || !isConnected || isBusyWaiting) return;
    const normalized = joinCode.trim().toUpperCase();
    if (!normalized) return;
    matchAudio.playUiSelect();
    client.clearError();
    client.joinRoom(normalized, selectedDeck.id);
  };

  const handleCopyRoomCode = async (code: string) => {
    matchAudio.playUiClick();
    try {
      if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(code);
      }
      setCopiedCode(true);
      setTimeout(() => setCopiedCode(false), 1800);
    } catch {
      setCopiedCode(false);
    }
  };

  const handleQueueQuickMatch = () => {
    if (!selectedDeck || !canLaunchMatch) return;
    matchAudio.playUiSelect();
    client.clearError();
    client.queueQuickMatch(selectedDeck.id, selectedTheme);
  };

  const handleQueueRankedMatch = () => {
    if (!selectedDeck || !canLaunchMatch) return;
    matchAudio.playUiSelect();
    client.clearError();
    client.queueRankedMatch(selectedDeck.id, selectedTheme);
  };

  const handleStartAiMatch = () => {
    if (!selectedDeck || !canLaunchMatch) return;
    matchAudio.playUiSelect();
    client.clearError();
    client.startAiMatch(selectedDeck.id, selectedTheme, aiClass === 'auto' ? null : aiClass);
  };

  const handleChallengeLeagueBoss = (bossId: string, difficulty: LeagueDifficulty) => {
    if (!selectedDeck || !canLaunchMatch) return;
    client.clearError();
    client.startLeagueMatch(selectedDeck.id, bossId, difficulty);
  };

  const handleStartTowerRun = async (
    heroClassSlug: string,
    runKind: 'standard' | 'daily' = 'standard',
  ) => {
    if (!sessionToken || isTowerBusy) return;
    setIsTowerBusy(true);
    setDeckLoadError(null);
    setMetaNotice(null);
    try {
      await startTowerRun(sessionToken, heroClassSlug, runKind, fetchImpl);
      await loadMetaStatus();
    } catch (err) {
      setDeckLoadError(err instanceof Error ? err.message : t('Could not start Battle Tower run.'));
    } finally {
      setIsTowerBusy(false);
    }
  };

  const handleSubmitTowerDraft = async (
    runId: number,
    bucketIndex: number,
    relicIndex?: number,
    campAction?: 'trim' | 'forge' | null,
    campCardIndex?: number,
  ) => {
    if (!sessionToken || isTowerBusy) return;
    setIsTowerBusy(true);
    setDeckLoadError(null);
    try {
      await submitTowerDraft(
        sessionToken,
        runId,
        bucketIndex,
        relicIndex,
        campAction,
        campCardIndex,
        fetchImpl,
      );
      await loadMetaStatus();
    } catch (err) {
      setDeckLoadError(err instanceof Error ? err.message : t('Could not save Tower draft.'));
    } finally {
      setIsTowerBusy(false);
    }
  };

  const handleContinueTowerEndless = async (runId: number) => {
    if (!sessionToken || isTowerBusy) return;
    setIsTowerBusy(true);
    setDeckLoadError(null);
    try {
      await continueTowerEndless(sessionToken, runId, fetchImpl);
      await loadMetaStatus();
    } catch (err) {
      setDeckLoadError(err instanceof Error ? err.message : t('Could not enter Endless Mode.'));
    } finally {
      setIsTowerBusy(false);
    }
  };

  const handleAbandonTowerRun = async (runId: number) => {
    if (!sessionToken || isTowerBusy) return;
    setIsTowerBusy(true);
    setDeckLoadError(null);
    try {
      const res = await abandonTowerRun(sessionToken, runId, fetchImpl);
      syncAccountEconomy({ gold: res.gold_balance, dust: res.dust_balance });
      setMetaNotice(
        t('Battle Tower run settled: +{0}G · +{1} Dust!', res.bonus_gold, res.bonus_dust),
      );
      await loadMetaStatus();
    } catch (err) {
      setDeckLoadError(err instanceof Error ? err.message : t('Could not finish Battle Tower run.'));
    } finally {
      setIsTowerBusy(false);
    }
  };

  const handleLaunchTowerBattle = (runId: number) => {
    if (!isConnected || isBusyWaiting || matchState.activeMatch !== null) return;
    client.clearError();
    client.startTowerMatch(runId);
  };

  const handleStartArenaRun = async (heroClassSlug: string) => {
    if (!sessionToken || isArenaBusy) return;
    setIsArenaBusy(true);
    setDeckLoadError(null);
    setMetaNotice(null);
    try {
      await startArenaRun(sessionToken, heroClassSlug, fetchImpl);
      await loadMetaStatus();
    } catch (err) {
      setDeckLoadError(err instanceof Error ? err.message : t('Could not start Draft Arena run.'));
    } finally {
      setIsArenaBusy(false);
    }
  };

  const handlePickArenaDraft = async (runId: number, optionIndex: number) => {
    if (!sessionToken || isArenaBusy) return;
    setIsArenaBusy(true);
    setDeckLoadError(null);
    try {
      await pickArenaDraft(sessionToken, runId, optionIndex, fetchImpl);
      await loadMetaStatus();
    } catch (err) {
      setDeckLoadError(err instanceof Error ? err.message : t('Could not save Arena pick.'));
    } finally {
      setIsArenaBusy(false);
    }
  };

  const handleAbandonArenaRun = async (runId: number) => {
    if (!sessionToken || isArenaBusy) return;
    setIsArenaBusy(true);
    setDeckLoadError(null);
    try {
      const res = await abandonArenaRun(sessionToken, runId, fetchImpl);
      syncAccountEconomy({ gold: res.gold_balance, dust: res.dust_balance });
      setMetaNotice(
        t(
          'Draft Arena settled: +{0}G · +{1} Dust{2}',
          res.bonus_gold,
          res.bonus_dust,
          res.class_packs_awarded > 0 ? ` · +${res.class_packs_awarded} ${t('Class Pack')}` : '',
        ),
      );
      await loadMetaStatus();
    } catch (err) {
      setDeckLoadError(err instanceof Error ? err.message : t('Could not settle Draft Arena run.'));
    } finally {
      setIsArenaBusy(false);
    }
  };

  const handleQueueArenaPvp = (runId: number) => {
    if (!isConnected || isBusyWaiting || matchState.activeMatch !== null) return;
    client.clearError();
    client.queueArenaMatch(runId);
  };

  const handleStartArenaAi = (runId: number) => {
    if (!isConnected || isBusyWaiting || matchState.activeMatch !== null) return;
    client.clearError();
    client.startArenaAiMatch(runId);
  };

  const handleClaimSeasonReward = async (seasonId: string) => {
    if (!sessionToken || isSeasonClaiming) return;
    setIsSeasonClaiming(true);
    setDeckLoadError(null);
    try {
      const res = await claimSeasonReward(sessionToken, seasonId, fetchImpl);
      syncAccountEconomy({ gold: res.gold_balance, dust: res.dust_balance });
      matchAudio.playCoinClink();
      setMetaNotice(
        t('Season {0} reward claimed: +{1}G · +{2} Dust!', res.season_id, res.reward_gold, res.reward_dust),
      );
      await loadMetaStatus();
    } catch (err) {
      setDeckLoadError(err instanceof Error ? err.message : t('Could not claim season reward.'));
    } finally {
      setIsSeasonClaiming(false);
    }
  };

  useEffect(() => {
    onTowerModeChange?.(mode === 'tower');
    return () => onTowerModeChange?.(false);
  }, [mode, onTowerModeChange]);

  const connectionBadge = (() => {
    switch (matchState.connectionStatus) {
      case 'authenticated':
        return { label: t('Pokémon Center Online') };
      case 'connecting':
      case 'authenticating':
        return { label: t('Connecting to League...') };
      case 'reconnecting':
        return {
          label: t('Reconnecting (Attempt {0})...', matchState.reconnectAttempt),
        };
      case 'auth_failed':
        return { label: t('Session Expired') };
      default:
        return { label: t('Offline') };
    }
  })();

  const welcomePacksRemaining = auth.account?.welcome_packs_remaining ?? 0;

  const selectedHero = selectedDeck ? getStarterClassOption(selectedDeck.hero_class) : undefined;
  const modes: Array<{ id: LobbyMode; label: string }> = [
    { id: 'league', label: t('League') },
    { id: 'tower', label: t('Tower') },
    { id: 'arena', label: t('Arena') },
    { id: 'ranked', label: t('Ranked') },
    { id: 'room', label: t('Friend') },
    { id: 'quick', label: t('Quick') },
    { id: 'ai', label: t('Practice') },
  ];

  const unclaimedSeason = rankedStatus?.season_history?.find((s) => !s.reward_claimed) ?? null;

  return (
    <main data-testid="lobby-page" className="pk-stage flex flex-col gap-2.5 px-4 pb-4 pt-3">
      <div className="flex flex-wrap items-center justify-center gap-x-5 gap-y-1 text-[16px] font-semibold text-[#ffe6b4] [text-shadow:0_2px_3px_#000]">
        <span data-testid="lobby-connection-status" className="inline-flex items-center gap-2">
          <span
            aria-hidden="true"
            className={`h-3 w-3 rounded-full shadow-[0_0_0_2px_#1f1005] ${isConnected ? 'bg-[#7ae054]' : 'bg-[#f0a030]'}`}
          />
          {connectionBadge.label}
        </span>
        {presence && (
          <span data-testid="lobby-presence-badge">
            {t('Online: {0} · Ranked Queue: {1}', presence.online_trainers, presence.ranked_queue_size)}
          </span>
        )}
        {leagueStatus && (
          <button
            type="button"
            onClick={() => {
              matchAudio.playUiSelect();
              setMode('league');
            }}
            className="pk-link"
          >
            {t('Badges: {0}/8', leagueStatus.normal_badges)}
          </button>
        )}
        {towerStatus && (
          <button
            type="button"
            onClick={() => {
              matchAudio.playUiSelect();
              setMode('tower');
            }}
            className="pk-link"
          >
            {towerStatus.active_run
              ? t('Tower: F{0}', towerStatus.active_run.floor)
              : t('Tower Best: F{0}', towerStatus.best_floor)}
          </button>
        )}
        <span data-testid="hall-welcome-packs">{t('Welcome Packs: {0}', welcomePacksRemaining)}</span>
        {!isConnected && sessionToken && matchState.connectionStatus !== 'connecting' && (
          <button
            type="button"
            data-testid="lobby-reconnect-button"
            onClick={() => {
              matchAudio.playUiClick();
              client.connect(sessionToken);
            }}
            className="pk-link"
          >{t('Reconnect')}</button>
        )}
        <button
          type="button"
          data-testid="lobby-refresh-decks"
          onClick={() => {
            matchAudio.playUiClick();
            void loadDecks();
            void loadMetaStatus();
          }}
          className="pk-link"
        >{t('Refresh Decks')}</button>
      </div>

      {metaNotice && (
        <div role="status" className="pk-message pk-message--good">
          <span>{metaNotice}</span>
          <button
            type="button"
            onClick={() => {
              matchAudio.playUiClick();
              setMetaNotice(null);
            }}
            className="pk-link"
          >
            {t('Dismiss')}
          </button>
        </div>
      )}

      {matchState.connectionStatus === 'reconnecting' && (
        <div role="status" data-testid="lobby-reconnecting-banner" className="pk-message">
          <span>{t('Connection interrupted. Reconnecting within the 60s grace window (attempt #{0}{1}).', matchState.reconnectAttempt, matchState.nextRetryInMs !== null
              ? t(', next retry in {0}s', (matchState.nextRetryInMs / 1000).toFixed(1))
              : '')}</span>
          {sessionToken && (
            <button
              type="button"
              onClick={() => {
                matchAudio.playUiClick();
                client.connect(sessionToken);
              }}
              className="pk-btn pk-btn--stone pk-btn--small"
            >{t('Retry Now')}</button>
          )}
        </div>
      )}

      {matchState.activeMatchId && !matchState.activeMatch && (
        <div role="status" data-testid="lobby-active-match-banner" className="pk-message">
          <span>{t('Your match {0} is still live.', matchState.activeMatchId)}</span>
          <button
            type="button"
            data-testid="lobby-resume-match-button"
            onClick={() => {
              matchAudio.playUiSelect();
              client.requestReconnect(matchState.activeMatchId);
              onEnterActiveMatch?.();
            }}
            className="pk-btn pk-btn--small"
          >{t('Resume Match')}</button>
        </div>
      )}

      {(matchState.lastError || deckLoadError) && (
        <div role="alert" data-testid="lobby-error-toast" className="pk-message pk-message--error">
          <span>{matchState.lastError ? matchState.lastError.message : deckLoadError}</span>
          <button
            type="button"
            data-testid="lobby-dismiss-error"
            onClick={() => {
              matchAudio.playUiClick();
              client.clearError();
              setDeckLoadError(null);
            }}
            className="pk-link"
          >{t('Dismiss')}</button>
        </div>
      )}

      <div className="mx-auto grid w-full max-w-[1320px] flex-1 grid-cols-1 gap-5 pt-2 lg:min-h-0 lg:grid-cols-[minmax(0,1fr)_390px]">
        <div className="pk-wood flex flex-col items-center px-4 pb-4 lg:min-h-0">
          <h2 className="pk-ribbon -mt-3 shrink-0">
            {mode === 'league'
              ? t('Pokemon League')
              : mode === 'tower'
                ? t('Battle Tower')
                : mode === 'arena'
                  ? t('Draft Arena')
                  : t('Choose a Deck')}
          </h2>

          {mode === 'league' ? (
            <div className="flex w-full flex-1 flex-col overflow-hidden px-2 pt-3">
              <LeaguePanel
                status={leagueStatus}
                isLoading={isLoadingMeta}
                canLaunch={canLaunchMatch}
                hasDeck={selectedDeck !== null}
                onChallengeBoss={handleChallengeLeagueBoss}
                onNavigateToDeckBuilder={onNavigateToDeckBuilder}
              />
            </div>
          ) : mode === 'tower' ? (
            <div className="flex w-full flex-1 flex-col overflow-hidden px-2 pt-3">
              <TowerPanel
                status={towerStatus}
                dailyBoard={dailyTowerBoard}
                isLoading={isLoadingMeta}
                isBusy={isTowerBusy}
                isConnected={isConnected}
                onStartRun={(slug, runKind) => void handleStartTowerRun(slug, runKind)}
                onLaunchFloorBattle={handleLaunchTowerBattle}
                onSubmitDraft={(runId, bIdx, rIdx, campAction, campCardIdx) =>
                  void handleSubmitTowerDraft(runId, bIdx, rIdx, campAction, campCardIdx)
                }
                onContinueEndless={(runId) => void handleContinueTowerEndless(runId)}
                onAbandonRun={(runId) => void handleAbandonTowerRun(runId)}
              />
            </div>
          ) : mode === 'arena' ? (
            <div className="flex w-full flex-1 flex-col overflow-hidden px-2 pt-3">
              <ArenaPanel
                status={arenaStatus}
                isLoading={isLoadingMeta}
                isBusy={isArenaBusy}
                isConnected={isConnected}
                onStartRun={(slug) => void handleStartArenaRun(slug)}
                onPickDraft={(runId, optIdx) => void handlePickArenaDraft(runId, optIdx)}
                onQueueArenaPvp={handleQueueArenaPvp}
                onStartArenaAi={handleStartArenaAi}
                onAbandonRun={(runId) => void handleAbandonArenaRun(runId)}
              />
            </div>
          ) : (
            <>
              <section
                aria-label={t('Choose a 30-card League deck')}
                data-testid="lobby-deck-selector"
                className="pk-scroll flex w-full flex-1 flex-col px-4 py-4"
              >
                {isLoadingDecks ? (
                  <p className="m-auto text-[19px] font-semibold">{t('Unpacking your deckboxes...')}</p>
                ) : validDecks.length === 0 ? (
                  <div
                    data-testid="lobby-no-decks-cta"
                    className="m-auto flex max-w-[560px] flex-col items-center gap-4 text-center sm:flex-row sm:text-left"
                  >
                    <img src="/scenes/pack.webp" alt="" className="h-[190px] shrink-0 drop-shadow-[0_12px_12px_rgba(0,0,0,0.6)]" />
                    <div className="flex flex-col items-center gap-3 sm:items-start">
                      <p className="pk-title text-[25px] leading-tight">{t('No 30-Card Deck Yet')}</p>
                      <p className="text-[18px] font-semibold leading-snug text-[#f3dcae]">
                        {welcomePacksRemaining > 0
                          ? t('Open your {0} free Welcome Packs, then build your first deck from the cards.', welcomePacksRemaining)
                          : t('Build a 30-card deck in your Collection to start dueling.')}
                      </p>
                      <button
                        type="button"
                        data-testid="lobby-cta-shop"
                        onClick={() => {
                          matchAudio.playUiSelect();
                          onNavigateToShop();
                        }}
                        className="pk-btn text-[19px]"
                      >
                        {welcomePacksRemaining > 0
                          ? t('Open Welcome Packs ({0})', welcomePacksRemaining)
                          : t('Visit the Shop')}
                      </button>
                      <button
                        type="button"
                        data-testid="lobby-cta-deckbuilder"
                        onClick={() => {
                          matchAudio.playUiSelect();
                          onNavigateToDeckBuilder();
                        }}
                        className="pk-link text-[17px] font-semibold"
                      >{t('Build a deck in your Collection')}</button>
                    </div>
                  </div>
                ) : (
                  <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 xl:grid-cols-4">
                    {validDecks.map((deck) => {
                      const option = getStarterClassOption(deck.hero_class);
                      return (
                        <button
                          key={deck.id}
                          type="button"
                          aria-pressed={deck.id === selectedDeckId}
                          data-testid={`lobby-deck-${deck.id}`}
                          onClick={() => {
                            matchAudio.playUiSelect();
                            setSelectedDeckId(deck.id);
                          }}
                          className="pk-tile h-[168px]"
                          style={option ? classTone(option) : undefined}
                        >
                          {option && (
                            <img
                              src={option.hero.trainerPortrait}
                              alt={option.hero.trainerName}
                              className="absolute inset-0 h-full w-full object-cover object-[50%_15%]"
                            />
                          )}
                          <span className="pk-tile__name">{deck.name}</span>
                        </button>
                      );
                    })}
                    <button
                      type="button"
                      onClick={() => {
                        matchAudio.playUiSelect();
                        onNavigateToDeckBuilder();
                      }}
                      className="pk-socket h-[168px] cursor-pointer px-3 font-[family-name:var(--pk-display)] text-[18px] text-[#dcc299] hover:text-[#fff8e2]"
                    >{t('+ New Deck')}</button>
                  </div>
                )}
              </section>

              <div data-testid="lobby-board-picker" className="pk-socket w-full shrink-0 px-3 pb-3 pt-2">
                <h3 className="pk-title mb-2 text-center text-[18px]">{t('Arena: {0}', selectedTheme === 'random'
                    ? t('Random')
                    : BOARD_THEMES.find((t) => t.id === selectedTheme)?.name ?? selectedTheme)}</h3>
                <div className="grid grid-cols-3 gap-2.5 sm:grid-cols-5">
                  <button
                    type="button"
                    aria-pressed={selectedTheme === 'random'}
                    aria-label={t('Random arena')}
                    data-testid="board-theme-random"
                    onClick={() => {
                      matchAudio.playUiSelect();
                      setSelectedTheme('random');
                    }}
                    className="pk-tile aspect-[16/8] !border-[3px]"
                  >
                    <span className="pk-title text-[38px] leading-none">?</span>
                  </button>
                  {BOARD_THEMES.map((theme) => (
                    <button
                      key={theme.id}
                      type="button"
                      aria-pressed={selectedTheme === theme.id}
                      aria-label={theme.name}
                      title={theme.name}
                      data-testid={`board-theme-${theme.id}`}
                      onClick={() => {
                        matchAudio.playUiSelect();
                        setSelectedTheme(theme.id);
                      }}
                      className="pk-tile aspect-[16/8] !border-[3px]"
                    >
                      <img src={getBoardArtUrl(theme.id)} alt="" className="h-full w-full object-cover" />
                    </button>
                  ))}
                </div>
              </div>
            </>
          )}
        </div>

        <section className="pk-wood flex flex-col items-center gap-3 px-5 pb-6 pt-5 lg:min-h-0 lg:overflow-y-auto">
          <div role="tablist" aria-label={t('Match mode selector')} className="pk-socket flex w-full shrink-0 flex-wrap justify-center gap-1 p-1">
            {modes.map((m) => (
              <button
                key={m.id}
                type="button"
                role="tab"
                aria-selected={mode === m.id}
                data-testid={`lobby-mode-${m.id}`}
                onClick={() => {
                  if (mode !== m.id) matchAudio.playUiSelect();
                  setMode(m.id);
                }}
                className="pk-tab !min-h-8 flex-1 basis-[28%] !px-2 !py-1 text-[14px]"
              >
                {m.label}
              </button>
            ))}
          </div>

          <div className="flex shrink-0 flex-col items-center">
            {selectedHero ? (
              <>
                <div className="flex items-center justify-center gap-3">
                  <HeroPortrait option={selectedHero} className="h-[112px] w-[112px] !border-[7px]" />
                  <HeroPowerPreview
                    heroClass={selectedHero.heroClass}
                    size="sm"
                    tipPlacement="below"
                    testId="lobby-hero-power-coin"
                  />
                </div>
                <span className="pk-title relative mt-5 max-w-[300px] truncate text-[21px]">{selectedDeck?.name}</span>
              </>
            ) : (
              <span className="pk-medallion flex h-[150px] w-[150px] items-center justify-center !border-[7px] [--tone-light:#7a6a58] [--tone:#3f3226]">
                <span className="pk-title text-[60px] opacity-60">?</span>
              </span>
            )}
          </div>

          {matchState.lobbyStatus.kind === 'room_waiting' ? (
            <div data-testid="lobby-room-waiting" className="my-auto flex flex-col items-center gap-3 text-center">
              <p className="text-[18px] font-semibold">{t('Waiting for your friend. Share this code:')}</p>
              <span
                data-testid="lobby-room-code"
                className="pk-paper px-6 py-2 font-[family-name:var(--pk-display)] text-[38px] tracking-[0.14em]"
              >
                {matchState.lobbyStatus.roomCode}
              </span>
              {(matchState.lobbyStatus.mutators?.length ?? 0) > 0 && (
                <div className="flex flex-wrap justify-center gap-1">
                  {matchState.lobbyStatus.mutators?.map((mId) => {
                    const opt = ROOM_MUTATOR_OPTIONS.find((o) => o.id === mId);
                    return (
                      <span
                        key={mId}
                        className="rounded bg-[#5c350a] px-2 py-0.5 text-[13px] font-bold text-[#ffe599]"
                      >
                        {t(opt?.label ?? mId)}
                      </span>
                    );
                  })}
                </div>
              )}
              <div className="flex gap-3">
                <button
                  type="button"
                  data-testid="lobby-copy-room-code"
                  onClick={() => {
                    if (matchState.lobbyStatus.kind === 'room_waiting') {
                      void handleCopyRoomCode(matchState.lobbyStatus.roomCode);
                    }
                  }}
                  className="pk-btn"
                >
                  {copiedCode ? t('Copied!') : t('Copy Code')}
                </button>
                <button
                  type="button"
                  data-testid="lobby-cancel-room-button"
                  onClick={() => {
                    matchAudio.playUiClick();
                    client.cancelRoom();
                  }}
                  className="pk-btn pk-btn--stone"
                >{t('Cancel')}</button>
              </div>
            </div>
          ) : matchState.lobbyStatus.kind === 'queueing' ? (
            <div data-testid="lobby-queue-status" className="my-auto flex flex-col items-center gap-4 text-center">
              <p className="pk-title text-[23px] leading-tight">{t('Finding a worthy opponent...')}</p>
              <p className="text-[18px] font-semibold">{t('Queue position #{0}', matchState.lobbyStatus.position)}</p>
              <button
                type="button"
                data-testid="lobby-cancel-queue-button"
                onClick={() => {
                  matchAudio.playUiClick();
                  client.cancelQueue();
                }}
                className="pk-btn pk-btn--stone"
              >{t('Cancel')}</button>
            </div>
          ) : mode === 'league' ? (
            <div className="my-auto flex w-full flex-col gap-3">
              <div className="pk-socket flex flex-col gap-2 px-3 py-2.5">
                <span className="pk-title text-center text-[17px]">{t('Your Challenge Deck')}</span>
                {validDecks.length === 0 ? (
                  <button
                    type="button"
                    onClick={() => {
                      matchAudio.playUiSelect();
                      onNavigateToDeckBuilder();
                    }}
                    className="pk-btn pk-btn--small w-full"
                  >
                    {t('Build a Deck')}
                  </button>
                ) : (
                  <select
                    aria-label={t('Choose a 30-card League deck')}
                    value={selectedDeckId ?? ''}
                    onChange={(e) => {
                      matchAudio.playUiSelect();
                      setSelectedDeckId(Number(e.target.value));
                    }}
                    className="pk-input text-[15px]"
                  >
                    {validDecks.map((d) => (
                      <option key={d.id} value={d.id}>
                        {d.name}
                      </option>
                    ))}
                  </select>
                )}
              </div>
              {leagueStatus && leagueStatus.hall_of_fame.length > 0 && (
                <div className="pk-paper px-3 py-2.5 text-[14px]">
                  <h4 className="font-[family-name:var(--pk-display)] text-[17px] text-[#6d3d0c]">
                    {t('Hall of Fame')} ({leagueStatus.hall_of_fame.length})
                  </h4>
                  <ul className="mt-1 flex flex-col gap-1 font-semibold">
                    {leagueStatus.hall_of_fame.slice(0, 4).map((entry) => (
                      <li key={entry.id} className="flex justify-between gap-2">
                        <span className="truncate">
                          {entry.difficulty === 'elite' ? `[${t('Elite')}] ` : ''}
                          {entry.deck_name}
                        </span>
                        <span className="shrink-0 text-[#7c4d0f]">{entry.turns}T</span>
                      </li>
                    ))}
                  </ul>
                </div>
              )}
              <p className="text-center text-[15px] font-semibold text-[#f3dcae]">
                {t('Pick any Gym Leader on the left to earn Badges & free Class Packs. Collect all 8 to face Champion Red!')}
              </p>
            </div>
          ) : mode === 'tower' ? (
            <div className="my-auto flex w-full flex-col gap-3 text-center">
              <div className="pk-paper flex flex-col gap-1.5 px-4 py-3 text-left text-[15px] font-semibold">
                <h4 className="font-[family-name:var(--pk-display)] text-[19px] text-[#6d3d0c]">
                  {t('Tower Records')}
                </h4>
                <p>{t('Best Floor: F{0}', towerStatus?.best_floor ?? 0)}</p>
                <p>{t('7-Floor Clears: {0}', towerStatus?.total_clears ?? 0)}</p>
                <p>{t('Endless Record: F{0}', towerStatus?.endless_best_floor ?? 0)}</p>
                {towerStatus?.daily_key_today && (
                  <p className="text-[#7c4d0f]">
                    {t(
                      'Daily Seed ({0}): Best F{1}',
                      towerStatus.daily_key_today,
                      towerStatus.daily_best_floor_today ?? 0,
                    )}
                  </p>
                )}
              </div>
              <p className="text-[15px] font-semibold text-[#f3dcae]">
                {t('Infinite free roguelike mode. Draft 3-card bundles, Held-Item Relics & Campfire Trim/Forge!')}
              </p>
            </div>
          ) : mode === 'arena' ? (
            <div className="my-auto flex w-full flex-col gap-3 text-center">
              <div className="pk-paper flex flex-col gap-1.5 px-4 py-3 text-left text-[15px] font-semibold">
                <h4 className="font-[family-name:var(--pk-display)] text-[19px] text-[#6d3d0c]">
                  {t('Draft Arena Records')}
                </h4>
                <p>{t('Best Run: {0} / 7 Wins', arenaStatus?.best_wins ?? 0)}</p>
                <p>{t('7-Win Trophies: {0}', arenaStatus?.seven_win_runs ?? 0)}</p>
                {presence && (
                  <p className="text-[#7c4d0f]">
                    {t('Arena PvP Queue: {0}', presence.arena_queue_size ?? 0)}
                  </p>
                )}
              </div>
              <p className="text-[15px] font-semibold text-[#f3dcae]">
                {t('Draft 30 fresh cards on equal footing—zero owned cards required! Reach 5+ wins for free Class Packs.')}
              </p>
            </div>
          ) : mode === 'ranked' ? (
            <div data-testid="lobby-ranked-panel" className="my-auto flex w-full flex-col items-center gap-3 text-center">
              {unclaimedSeason && (
                <div
                  data-testid="ranked-season-reward-card"
                  className="pk-paper flex w-full flex-col items-center gap-1.5 border-2 border-[#d49b24] px-3 py-2.5"
                >
                  <div className="font-[family-name:var(--pk-display)] text-[16px] text-[#6d3d0c]">
                    {t('Season {0} Ended ({1})', unclaimedSeason.season_id, t(unclaimedSeason.final_tier_name))}
                  </div>
                  <div className="text-[14px] font-bold text-[#2c6b1c]">
                    +{unclaimedSeason.reward_gold}G · +{unclaimedSeason.reward_dust} {t('Dust')}
                  </div>
                  <button
                    type="button"
                    data-testid="ranked-claim-season-button"
                    disabled={isSeasonClaiming}
                    onClick={() => void handleClaimSeasonReward(unclaimedSeason.season_id)}
                    className="pk-btn pk-btn--small w-full"
                  >
                    {isSeasonClaiming ? t('Claiming...') : t('Claim Season Reward')}
                  </button>
                </div>
              )}
              {rankedStatus && (
                <div className="pk-paper flex w-full flex-col items-center gap-1.5 px-4 py-3">
                  {rankedStatus.season_id && (
                    <span className="text-[12px] font-bold uppercase tracking-wider text-[#7c4d0f]">
                      {t('Season {0}', rankedStatus.season_id)}
                    </span>
                  )}
                  <div className="flex items-center gap-2">
                    {assetManifest.items[rankedStatus.tier.item_key] && (
                      <img
                        src={assetManifest.items[rankedStatus.tier.item_key].iconUrl}
                        alt={rankedStatus.tier.name}
                        className="h-10 w-10 object-contain"
                      />
                    )}
                    <div className="text-left">
                      <div className="font-[family-name:var(--pk-display)] text-[21px] leading-none text-[#5e3107]">
                        {t(rankedStatus.tier.name)}
                      </div>
                      <div className="text-[15px] font-bold text-[#7c4d0f]">
                        {rankedStatus.rp} RP · {rankedStatus.wins}W / {rankedStatus.losses}L
                        {rankedStatus.win_streak >= 2 ? ` · ${t('{0} Streak', rankedStatus.win_streak)}` : ''}
                      </div>
                    </div>
                  </div>
                  {rankedStatus.tier.next_tier_rp && (
                    <span className="pkst-meter w-full">
                      <span
                        style={{
                          width: `${Math.min(
                            100,
                            Math.max(
                              0,
                              ((rankedStatus.rp - rankedStatus.tier.min_rp) /
                                Math.max(1, rankedStatus.tier.next_tier_rp - rankedStatus.tier.min_rp)) *
                                100,
                            ),
                          )}%`,
                        }}
                      />
                      <b>
                        {rankedStatus.rp} / {rankedStatus.tier.next_tier_rp} RP
                      </b>
                    </span>
                  )}
                </div>
              )}
              <button
                type="button"
                data-testid="lobby-ranked-match-button"
                disabled={!canLaunchMatch}
                onClick={handleQueueRankedMatch}
                className="pk-play"
              >
                {t('Ranked')}
              </button>
              <p className="text-[16px] font-semibold text-[#f3dcae]">
                {t('Climb Poké → Great → Ultra → Premier → Master Ball for promotion rewards!')}
              </p>
            </div>
          ) : mode === 'room' ? (
            <div className="my-auto flex w-full flex-col items-center gap-3">
              <div data-testid="lobby-room-mutators" className="pk-socket flex w-full flex-col gap-1.5 px-2.5 py-2">
                <span className="text-center text-[13px] font-bold text-[#f3dcae]">
                  {t('Special Rule Mutators (Optional)')}
                </span>
                <div className="flex flex-wrap justify-center gap-1">
                  {ROOM_MUTATOR_OPTIONS.map((mut) => {
                    const active = selectedMutators.includes(mut.id);
                    return (
                      <button
                        key={mut.id}
                        type="button"
                        data-testid={`room-mutator-${mut.id}`}
                        aria-pressed={active}
                        onClick={() => toggleRoomMutator(mut.id)}
                        className={`rounded px-2 py-0.5 text-[12px] font-bold transition-all ${
                          active
                            ? 'bg-[#f2c14e] text-[#2a170a] shadow-[0_0_0_1px_#fff8e2]'
                            : 'bg-[#2b1a0d] text-[#d9bc92] hover:bg-[#3f2715]'
                        }`}
                      >
                        {t(mut.label)}
                      </button>
                    );
                  })}
                </div>
              </div>
              <button
                type="button"
                data-testid="lobby-create-room-button"
                disabled={!canLaunchMatch}
                onClick={handleCreateRoom}
                className="pk-play"
              >{t('Create Room')}</button>
              <form onSubmit={handleJoinRoom} className="flex w-full flex-col gap-1.5">
                <label htmlFor="lobby-join-code" className="text-center text-[17px] font-semibold">{t('Or join with a room code')}</label>
                <div className="flex items-center gap-3">
                  <input
                    id="lobby-join-code"
                    type="text"
                    data-testid="lobby-join-code-input"
                    value={joinCode}
                    onChange={(e) => setJoinCode(e.target.value.toUpperCase())}
                    placeholder="K7M4P2"
                    maxLength={6}
                    autoComplete="off"
                    className="pk-input uppercase tracking-[0.12em]"
                  />
                  <button
                    type="submit"
                    data-testid="lobby-join-room-button"
                    disabled={!canLaunchMatch || joinCode.trim().length < 4}
                    className="pk-btn"
                  >{t('Join')}</button>
                </div>
              </form>
            </div>
          ) : mode === 'quick' ? (
            <div className="my-auto flex flex-col items-center gap-4 text-center">
              <button
                type="button"
                data-testid="lobby-quick-match-button"
                disabled={!canLaunchMatch}
                onClick={handleQueueQuickMatch}
                className="pk-play"
              >{t('Play')}</button>
              <p className="text-[18px] font-semibold">{t('Duel the next trainer online.')}</p>
            </div>
          ) : (
            <div className="my-auto flex w-full flex-col items-center gap-3">
              <button
                type="button"
                data-testid="lobby-start-ai-button"
                disabled={!canLaunchMatch}
                onClick={handleStartAiMatch}
                className="pk-play"
              >{t('Play')}</button>
              <div className="flex w-full flex-col gap-1.5">
                <label htmlFor="lobby-ai-class" className="text-center text-[17px] font-semibold">{t('AI opponent')}</label>
                <select
                  id="lobby-ai-class"
                  data-testid="lobby-ai-class-select"
                  value={aiClass}
                  onChange={(e) => {
                    matchAudio.playUiSelect();
                    setAiClass(e.target.value);
                  }}
                  className="pk-input"
                >
                  <option value="auto">{t('Any class')}</option>
                  {STARTER_CLASS_OPTIONS.map((opt) => (
                    <option key={opt.slug} value={opt.slug}>
                      {opt.displayLabel} ({opt.hero.trainerName})
                    </option>
                  ))}
                </select>
              </div>
            </div>
          )}
        </section>
      </div>
    </main>
  );
};
