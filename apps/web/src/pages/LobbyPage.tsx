import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { BOARD_THEMES, type BoardThemeId } from '../boards/boardThemes';
import {
  STARTER_CLASS_OPTIONS,
  getStarterClassOption,
  useAuthStore,
} from '../state/authStore';
import {
  DECK_SIZE,
  fetchDecks,
  type DeckResponse,
} from '../state/collectionApi';
import {
  matchClient,
  useMatchClient,
  type BoardThemeSelection,
  type MatchClient,
} from '../state/matchClient';

export interface LobbyPageProps {
  onNavigateToShop: () => void;
  onNavigateToDeckBuilder: () => void;
  onEnterActiveMatch?: () => void;
  client?: MatchClient;
  fetchImpl?: typeof fetch;
}

type LobbyMode = 'room' | 'quick' | 'ai';

export const LobbyPage: React.FC<LobbyPageProps> = ({
  onNavigateToShop,
  onNavigateToDeckBuilder,
  onEnterActiveMatch,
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
  const [joinCode, setJoinCode] = useState('');
  const [aiClass, setAiClass] = useState<string>('auto');
  const [copiedCode, setCopiedCode] = useState(false);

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
      const legal = decks.filter((d) => d.cards.length === DECK_SIZE);
      setSelectedDeckId((prev) => {
        if (prev !== null && legal.some((d) => d.id === prev)) {
          return prev;
        }
        return legal.length > 0 ? legal[0].id : null;
      });
    } catch (err) {
      setDeckLoadError(
        err instanceof Error ? err.message : 'Could not load your saved League decks.',
      );
    } finally {
      setIsLoadingDecks(false);
    }
  }, [sessionToken, fetchImpl]);

  useEffect(() => {
    void loadDecks();
  }, [loadDecks]);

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

  const handleCreateRoom = () => {
    if (!selectedDeck || !canLaunchMatch) return;
    client.clearError();
    client.createRoom(selectedDeck.id, selectedTheme);
  };

  const handleJoinRoom = (e: React.FormEvent) => {
    e.preventDefault();
    if (!selectedDeck || !isConnected || isBusyWaiting) return;
    const normalized = joinCode.trim().toUpperCase();
    if (!normalized) return;
    client.clearError();
    client.joinRoom(normalized, selectedDeck.id);
  };

  const handleCopyRoomCode = async (code: string) => {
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
    client.clearError();
    client.queueQuickMatch(selectedDeck.id, selectedTheme);
  };

  const handleStartAiMatch = () => {
    if (!selectedDeck || !canLaunchMatch) return;
    client.clearError();
    client.startAiMatch(selectedDeck.id, selectedTheme, aiClass === 'auto' ? null : aiClass);
  };

  const connectionBadge = (() => {
    switch (matchState.connectionStatus) {
      case 'authenticated':
        return { label: 'Tavern Table Online', tone: 'bg-[#e9f2db] border-[#5f8240] text-[#284518]' };
      case 'connecting':
      case 'authenticating':
        return { label: 'Connecting to League...', tone: 'bg-[#f8ecd0] border-[#a87c32] text-[#5e3a0c]' };
      case 'reconnecting':
        return {
          label: `Reconnecting (Attempt ${matchState.reconnectAttempt})...`,
          tone: 'bg-[#fae4c3] border-[#b36717] text-[#663106]',
        };
      case 'auth_failed':
        return { label: 'Session Expired', tone: 'bg-[#f8dfd8] border-[#a63426] text-[#6e1a10]' };
      default:
        return { label: 'Offline', tone: 'bg-[#ebe0cd] border-[#8c7352] text-[#4e3820]' };
    }
  })();

  const welcomePacksRemaining = auth.account?.welcome_packs_remaining ?? 0;

  return (
    <main
      data-testid="lobby-page"
      className="flex flex-1 flex-col gap-3 overflow-y-auto p-3.5 sm:p-4 text-[#2b1a0e]"
    >
      {/* Top Tavern Status Strip */}
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[#b38c4e] bg-[#f4e5c4]/90 px-3.5 py-2 shadow-sm">
        <div className="flex flex-wrap items-center gap-2">
          <span
            data-testid="lobby-connection-status"
            className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] font-bold ${connectionBadge.tone}`}
          >
            <span
              aria-hidden="true"
              className={`h-2 w-2 rounded-full ${
                isConnected ? 'bg-[#4b7d2b]' : 'bg-[#b56b1b]'
              }`}
            />
            {connectionBadge.label}
          </span>
          <span
            data-testid="hall-welcome-packs"
            className="rounded-full border border-[#a98144] bg-[#fbf3df] px-2.5 py-0.5 text-[11px] font-bold text-[#4a2e12]"
          >
            Welcome Packs Ready: {welcomePacksRemaining}
          </span>
          <span className="rounded-full border border-[#a98144] bg-[#fbf3df] px-2.5 py-0.5 text-[11px] font-semibold text-[#5b3b1b]">
            Legal 30-Card Decks: {validDecks.length}
          </span>
        </div>

        <div className="flex items-center gap-2">
          {!isConnected && sessionToken && matchState.connectionStatus !== 'connecting' && (
            <button
              type="button"
              data-testid="lobby-reconnect-button"
              onClick={() => client.connect(sessionToken)}
              className="pkst-secondary-button cursor-pointer rounded-lg px-2.5 py-1 text-[11px] font-bold"
            >
              Reconnect
            </button>
          )}
          <button
            type="button"
            data-testid="lobby-refresh-decks"
            onClick={() => void loadDecks()}
            className="pkst-secondary-button cursor-pointer rounded-lg px-2.5 py-1 text-[11px] font-bold"
          >
            Refresh Decks
          </button>
        </div>
      </div>

      {/* Reconnecting / Active Match Banner */}
      {matchState.connectionStatus === 'reconnecting' && (
        <div
          role="status"
          data-testid="lobby-reconnecting-banner"
          className="pkst-wax-warning flex flex-wrap items-center justify-between gap-2 rounded-xl px-4 py-2 text-xs font-bold"
        >
          <span>
            Connection interrupted — automatically reconnecting within the 60s grace window
            (attempt #{matchState.reconnectAttempt}
            {matchState.nextRetryInMs !== null
              ? `, next retry in ${(matchState.nextRetryInMs / 1000).toFixed(1)}s`
              : ''}
            ).
          </span>
          {sessionToken && (
            <button
              type="button"
              onClick={() => client.connect(sessionToken)}
              className="pkst-secondary-button cursor-pointer rounded-lg px-2.5 py-1 text-[11px] font-bold"
            >
              Retry Now
            </button>
          )}
        </div>
      )}

      {matchState.activeMatchId && !matchState.activeMatch && (
        <div
          role="status"
          data-testid="lobby-active-match-banner"
          className="pkst-match-banner flex flex-wrap items-center justify-between gap-2 rounded-xl px-4 py-2.5 text-xs"
        >
          <div>
            <p className="font-bold text-[#fae6aa]">Active League Duel In Progress</p>
            <p className="text-[11px] text-[#e8cf9b]">
              Match <span className="font-mono">{matchState.activeMatchId}</span> is still live
              inside your 60s reconnect grace window.
            </p>
          </div>
          <button
            type="button"
            data-testid="lobby-resume-match-button"
            onClick={() => {
              client.requestReconnect(matchState.activeMatchId);
              onEnterActiveMatch?.();
            }}
            className="pkst-bronze-button cursor-pointer rounded-lg px-3.5 py-1.5 text-xs font-extrabold"
          >
            Resume Match
          </button>
        </div>
      )}

      {/* Non-blocking Error Toast (e.g., invalid room code) */}
      {(matchState.lastError || deckLoadError) && (
        <div
          role="alert"
          data-testid="lobby-error-toast"
          className="pkst-wax-error flex items-center justify-between gap-3 rounded-xl px-4 py-2 text-xs font-bold"
        >
          <span>
            {matchState.lastError
              ? matchState.lastError.message
              : deckLoadError}
          </span>
          <button
            type="button"
            data-testid="lobby-dismiss-error"
            onClick={() => {
              client.clearError();
              setDeckLoadError(null);
            }}
            className="cursor-pointer underline"
          >
            Dismiss
          </button>
        </div>
      )}

      {/* Main 16:9 Two-Column Tavern Tabletop */}
      <div className="grid flex-1 grid-cols-1 gap-3.5 lg:grid-cols-12 min-h-0">
        {/* LEFT COLUMN (5 cols): Valid 30-Card Deckbox Shelf */}
        <section
          aria-label="Choose a 30-card League deck"
          data-testid="lobby-deck-selector"
          className="pkst-parchment-well flex flex-col rounded-2xl p-3.5 lg:col-span-5 min-h-0"
        >
          <div className="flex items-center justify-between gap-2 border-b border-[#c5a269] pb-2">
            <div>
              <h2 className="text-base font-bold text-[#2b1a0e]">Your Deckboxes</h2>
              <p className="text-[11px] text-[#664522]">
                Only server-verified 30-card League decks can enter battle.
              </p>
            </div>
            <button
              type="button"
              onClick={onNavigateToDeckBuilder}
              className="pkst-secondary-button cursor-pointer rounded-lg px-2.5 py-1 text-[11px] font-bold"
            >
              Deck Builder
            </button>
          </div>

          <div className="mt-2.5 flex flex-1 flex-col gap-2 overflow-y-auto pr-1">
            {isLoadingDecks ? (
              <div className="flex flex-1 items-center justify-center text-xs font-semibold text-[#6b4b28]">
                Unpacking your deckboxes...
              </div>
            ) : validDecks.length === 0 ? (
              <div
                data-testid="lobby-no-decks-cta"
                className="flex flex-1 flex-col items-center justify-center rounded-xl border border-dashed border-[#a98144] bg-[#fbf3df]/80 p-4 text-center"
              >
                <p className="text-sm font-bold text-[#3b2109]">
                  No Valid 30-Card Deck Yet
                </p>
                <p className="mt-1 text-xs text-[#61401e]">
                  {welcomePacksRemaining > 0
                    ? `Open your ${welcomePacksRemaining} free Welcome Packs in the Pack Shop, then auto-build a 30-card starter deck in the Deck Builder.`
                    : 'Craft or auto-build a legal 30-card deck in the Deck Builder to enter PvP or AI duels.'}
                </p>
                <div className="mt-3.5 flex flex-wrap justify-center gap-2">
                  <button
                    type="button"
                    data-testid="lobby-cta-shop"
                    onClick={onNavigateToShop}
                    className="pkst-bronze-button cursor-pointer rounded-xl px-3.5 py-2 text-xs font-extrabold"
                  >
                    {welcomePacksRemaining > 0
                      ? `Open Welcome Packs (${welcomePacksRemaining})`
                      : 'Visit Pack Shop'}
                  </button>
                  <button
                    type="button"
                    data-testid="lobby-cta-deckbuilder"
                    onClick={onNavigateToDeckBuilder}
                    className="pkst-secondary-button cursor-pointer rounded-xl px-3.5 py-2 text-xs font-extrabold"
                  >
                    Auto-Build in Deck Builder
                  </button>
                </div>
              </div>
            ) : (
              validDecks.map((deck) => {
                const isSelected = deck.id === selectedDeckId;
                const starterOpt = getStarterClassOption(deck.hero_class);
                return (
                  <button
                    key={deck.id}
                    type="button"
                    aria-pressed={isSelected}
                    data-testid={`lobby-deck-${deck.id}`}
                    onClick={() => setSelectedDeckId(deck.id)}
                    className="pkst-deckbox-card flex cursor-pointer items-center gap-3 rounded-xl px-3 py-2.5 text-left"
                  >
                    <div className="pkst-spotlight-pedestal flex h-12 w-12 shrink-0 items-center justify-center rounded-full p-1">
                      {starterOpt ? (
                        <img
                          src={starterOpt.hero.assets.officialArtworkRegular}
                          alt={starterOpt.hero.pokemonName}
                          className="h-10 w-10 object-contain"
                        />
                      ) : (
                        <span className="text-xs font-black text-[#4b2d10]">30</span>
                      )}
                    </div>
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-sm font-bold text-[#2b1a0e]">{deck.name}</p>
                      <p className="text-[11px] font-semibold text-[#664522]">
                        {starterOpt
                          ? `${starterOpt.displayLabel} · ${starterOpt.hero.trainerName} & ${starterOpt.hero.pokemonName}`
                          : deck.hero_class}
                      </p>
                    </div>
                    <span className="shrink-0 rounded-full border border-[#8f6a2e] bg-[#f8ecd0] px-2 py-0.5 font-mono text-[10px] font-extrabold text-[#4b2d0d]">
                      30 / 30
                    </span>
                  </button>
                );
              })
            )}
          </div>
        </section>

        {/* RIGHT COLUMN (7 cols): Mode Selector + 9-Board Battlefield Picker */}
        <section className="flex flex-col gap-3 lg:col-span-7 min-h-0">
          {/* Mode Selector Card */}
          <div className="pkst-parchment-well flex flex-col gap-3 rounded-2xl p-3.5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="text-base font-bold text-[#2b1a0e]">Battle Mode</h2>
              <div
                role="tablist"
                aria-label="Match mode selector"
                className="pkst-tab-rail flex items-center gap-1 rounded-xl p-1 text-xs font-bold"
              >
                <button
                  type="button"
                  role="tab"
                  aria-selected={mode === 'room'}
                  data-testid="lobby-mode-room"
                  onClick={() => setMode('room')}
                  className={`cursor-pointer rounded-lg px-3 py-1 transition ${
                    mode === 'room' ? 'pkst-tab-active' : 'pkst-tab-inactive'
                  }`}
                >
                  Room Code
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={mode === 'quick'}
                  data-testid="lobby-mode-quick"
                  onClick={() => setMode('quick')}
                  className={`cursor-pointer rounded-lg px-3 py-1 transition ${
                    mode === 'quick' ? 'pkst-tab-active' : 'pkst-tab-inactive'
                  }`}
                >
                  Quick Match
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={mode === 'ai'}
                  data-testid="lobby-mode-ai"
                  onClick={() => setMode('ai')}
                  className={`cursor-pointer rounded-lg px-3 py-1 transition ${
                    mode === 'ai' ? 'pkst-tab-active' : 'pkst-tab-inactive'
                  }`}
                >
                  Play vs. AI
                </button>
              </div>
            </div>

            {/* Active Waiting Room Plaque */}
            {matchState.lobbyStatus.kind === 'room_waiting' ? (
              <div
                data-testid="lobby-room-waiting"
                className="pkst-room-plaque flex flex-wrap items-center justify-between gap-3 rounded-xl px-4 py-3"
              >
                <div>
                  <p className="text-[11px] font-bold uppercase tracking-wider text-[#e2be76]">
                    Private Tavern Table Open — Awaiting Challenger
                  </p>
                  <div className="mt-1 flex items-center gap-2.5">
                    <span
                      data-testid="lobby-room-code"
                      className="font-mono text-2xl font-black tracking-[0.22em] text-[#fff1c2]"
                    >
                      {matchState.lobbyStatus.roomCode}
                    </span>
                    <button
                      type="button"
                      data-testid="lobby-copy-room-code"
                      onClick={() => {
                        if (matchState.lobbyStatus.kind === 'room_waiting') {
                          void handleCopyRoomCode(matchState.lobbyStatus.roomCode);
                        }
                      }}
                      className="pkst-secondary-button cursor-pointer rounded-lg px-2.5 py-1 text-[11px] font-extrabold"
                    >
                      {copiedCode ? 'Copied!' : 'Copy Code'}
                    </button>
                  </div>
                  <p className="mt-1 text-[11px] text-[#d9bc86]">
                    Battlefield: <strong className="text-[#fae6aa]">{matchState.lobbyStatus.boardTheme}</strong>
                  </p>
                </div>
                <button
                  type="button"
                  data-testid="lobby-cancel-room-button"
                  onClick={() => client.cancelRoom()}
                  className="pkst-secondary-button cursor-pointer rounded-xl px-3.5 py-2 text-xs font-extrabold"
                >
                  Cancel Room
                </button>
              </div>
            ) : matchState.lobbyStatus.kind === 'queueing' ? (
              <div
                data-testid="lobby-queue-status"
                className="pkst-room-plaque flex flex-wrap items-center justify-between gap-3 rounded-xl px-4 py-3"
              >
                <div>
                  <p className="text-[11px] font-bold uppercase tracking-wider text-[#e2be76]">
                    Quick Match Queue Active
                  </p>
                  <p className="mt-0.5 text-sm font-bold text-[#fff1c2]">
                    Searching for a worthy opponent... (Queue Position #{matchState.lobbyStatus.position})
                  </p>
                </div>
                <button
                  type="button"
                  data-testid="lobby-cancel-queue-button"
                  onClick={() => client.cancelQueue()}
                  className="pkst-secondary-button cursor-pointer rounded-xl px-3.5 py-2 text-xs font-extrabold"
                >
                  Cancel Queue
                </button>
              </div>
            ) : mode === 'room' ? (
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                {/* Host Private Room */}
                <div className="flex flex-col justify-between rounded-xl border border-[#b58c4d] bg-[#fbf3df]/90 p-3">
                  <div>
                    <p className="text-xs font-extrabold text-[#3b2109]">Host Private Table</p>
                    <p className="mt-0.5 text-[11px] text-[#664522]">
                      Generate a 6-character Room Code and invite a friend to duel on your chosen battlefield.
                    </p>
                  </div>
                  <button
                    type="button"
                    data-testid="lobby-create-room-button"
                    disabled={!canLaunchMatch}
                    onClick={handleCreateRoom}
                    className="pkst-bronze-button mt-3 w-full cursor-pointer rounded-xl px-4 py-2 text-xs font-extrabold"
                  >
                    Create Room Code
                  </button>
                </div>

                {/* Join Private Room */}
                <form
                  onSubmit={handleJoinRoom}
                  className="flex flex-col justify-between rounded-xl border border-[#b58c4d] bg-[#fbf3df]/90 p-3"
                >
                  <div>
                    <label
                      htmlFor="lobby-join-code"
                      className="block text-xs font-extrabold text-[#3b2109]"
                    >
                      Join by Room Code
                    </label>
                    <input
                      id="lobby-join-code"
                      type="text"
                      data-testid="lobby-join-code-input"
                      value={joinCode}
                      onChange={(e) => setJoinCode(e.target.value.toUpperCase())}
                      placeholder="e.g. K7M4P2"
                      maxLength={6}
                      autoComplete="off"
                      className="pkst-input mt-1.5 w-full rounded-lg px-3 py-1.5 font-mono text-sm font-bold uppercase tracking-[0.18em]"
                    />
                  </div>
                  <button
                    type="submit"
                    data-testid="lobby-join-room-button"
                    disabled={!canLaunchMatch || joinCode.trim().length < 4}
                    className="pkst-bronze-button mt-2.5 w-full cursor-pointer rounded-xl px-4 py-2 text-xs font-extrabold"
                  >
                    Join Room
                  </button>
                </form>
              </div>
            ) : mode === 'quick' ? (
              <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[#b58c4d] bg-[#fbf3df]/90 p-3.5">
                <div className="max-w-md">
                  <p className="text-sm font-bold text-[#3b2109]">FIFO Quick Match Queue</p>
                  <p className="mt-0.5 text-xs text-[#664522]">
                    Enter the tavern matchmaking queue and duel the next challenger online with your selected 30-card deck.
                  </p>
                </div>
                <button
                  type="button"
                  data-testid="lobby-quick-match-button"
                  disabled={!canLaunchMatch}
                  onClick={handleQueueQuickMatch}
                  className="pkst-bronze-button cursor-pointer rounded-xl px-5 py-2.5 text-xs font-extrabold"
                >
                  Find Opponent
                </button>
              </div>
            ) : (
              <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[#b58c4d] bg-[#fbf3df]/90 p-3.5">
                <div className="flex flex-col gap-1.5">
                  <p className="text-sm font-bold text-[#3b2109]">Practice Duel vs. League AI</p>
                  <div className="flex flex-wrap items-center gap-2 text-xs">
                    <label htmlFor="lobby-ai-class" className="font-semibold text-[#5a3b1b]">
                      AI Opponent Class:
                    </label>
                    <select
                      id="lobby-ai-class"
                      data-testid="lobby-ai-class-select"
                      value={aiClass}
                      onChange={(e) => setAiClass(e.target.value)}
                      className="pkst-input rounded-lg px-2.5 py-1 text-xs font-bold"
                    >
                      <option value="auto">Auto (Balanced Rival)</option>
                      {STARTER_CLASS_OPTIONS.map((opt) => (
                        <option key={opt.slug} value={opt.slug}>
                          {opt.displayLabel} ({opt.hero.trainerName})
                        </option>
                      ))}
                    </select>
                  </div>
                </div>
                <button
                  type="button"
                  data-testid="lobby-start-ai-button"
                  disabled={!canLaunchMatch}
                  onClick={handleStartAiMatch}
                  className="pkst-bronze-button cursor-pointer rounded-xl px-5 py-2.5 text-xs font-extrabold"
                >
                  Start AI Duel
                </button>
              </div>
            )}
          </div>

          {/* 9-Board Battlefield Theme Picker + Random */}
          <div
            data-testid="lobby-board-picker"
            className="pkst-parchment-well flex flex-1 flex-col rounded-2xl p-3.5 min-h-0"
          >
            <div className="flex items-center justify-between gap-2 pb-2">
              <div>
                <h3 className="text-sm font-bold text-[#2b1a0e]">Battlefield Arena Theme</h3>
                <p className="text-[11px] text-[#664522]">
                  Choose from all 9 Pokémon tabletop arenas or let fate decide.
                </p>
              </div>
              <span className="rounded-full border border-[#a98144] bg-[#fbf3df] px-2.5 py-0.5 text-[10px] font-bold text-[#5a3b1b]">
                {selectedTheme === 'random'
                  ? 'Random Arena'
                  : BOARD_THEMES.find((t) => t.id === selectedTheme)?.name ?? selectedTheme}
              </span>
            </div>

            <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-5 overflow-y-auto pr-0.5">
              {/* Random Option */}
              <button
                type="button"
                aria-pressed={selectedTheme === 'random'}
                data-testid="board-theme-random"
                onClick={() => setSelectedTheme('random')}
                className="pkst-board-badge flex cursor-pointer flex-col justify-between rounded-xl p-2 text-left"
              >
                <div className="flex h-2.5 w-full overflow-hidden rounded-full border border-[#8f6a30]">
                  <span className="flex-1 bg-[#d4a144]" />
                  <span className="flex-1 bg-[#8e5ea2]" />
                  <span className="flex-1 bg-[#d96b27]" />
                  <span className="flex-1 bg-[#3e7d47]" />
                </div>
                <div className="mt-1.5">
                  <p className="truncate text-[11px] font-extrabold text-[#2b1a0e]">Random Arena</p>
                  <p className="truncate text-[10px] text-[#664522]">Any of 9 Boards</p>
                </div>
              </button>

              {/* All 9 Pokémon Battlefield Themes */}
              {BOARD_THEMES.map((theme) => {
                const isSelected = selectedTheme === (theme.id as BoardThemeId);
                return (
                  <button
                    key={theme.id}
                    type="button"
                    aria-pressed={isSelected}
                    data-testid={`board-theme-${theme.id}`}
                    onClick={() => setSelectedTheme(theme.id)}
                    className="pkst-board-badge flex cursor-pointer flex-col justify-between rounded-xl p-2 text-left"
                  >
                    <div className="flex h-2.5 w-full overflow-hidden rounded-full border border-[#8f6a30]">
                      <span
                        className="flex-1"
                        style={{ backgroundColor: theme.palette.surfacePrimary }}
                      />
                      <span
                        className="flex-1"
                        style={{ backgroundColor: theme.palette.inlayAccent }}
                      />
                      <span
                        className="flex-1"
                        style={{ backgroundColor: theme.palette.trimMetal }}
                      />
                    </div>
                    <div className="mt-1.5">
                      <p className="truncate text-[11px] font-extrabold text-[#2b1a0e]">
                        {theme.name}
                      </p>
                      <p className="truncate text-[10px] text-[#664522]">
                        {theme.trainerName} · {theme.primaryType}
                      </p>
                    </div>
                  </button>
                );
              })}
            </div>
          </div>
        </section>
      </div>
    </main>
  );
};
