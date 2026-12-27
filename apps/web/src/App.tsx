import { useEffect, useState } from 'react';
import { assetManifest } from './assets/manifest';
import { BOARD_THEMES } from './boards/boardThemes';
import { CardsShowcase } from './components/CardsShowcase';
import { AuthPage } from './pages/AuthPage';
import { DeckBuilderPage } from './pages/DeckBuilderPage';
import { LobbyPage } from './pages/LobbyPage';
import { MockupPage } from './pages/MockupPage';
import { ShopPage } from './pages/ShopPage';
import {
  getStarterClassOption,
  hydrateSession,
  logoutTrainer,
  useAuthStore,
} from './state/authStore';
import {
  canEndTurn,
  matchClient,
  useMatchClient,
  type ActiveMatchState,
} from './state/matchClient';

type TavernTab = 'hall' | 'shop' | 'decks';

function ActiveMatchPreview({ match }: { match: ActiveMatchState }) {
  const viewerIdx = match.yourPlayerId === 'P1' ? 0 : 1;
  const opponentIdx = viewerIdx === 0 ? 1 : 0;
  const viewerState = match.state.players[viewerIdx];
  const opponentState = match.state.players[opponentIdx];
  const boardConfig = BOARD_THEMES.find((b) => b.id === match.boardTheme);
  const phaseLabel =
    typeof match.state.phase === 'string'
      ? match.state.phase
      : `Game Over (${match.state.phase.GameOver.winner ?? 'Draw'})`;
  const isYourTurn = match.state.active_player === match.yourPlayerId;

  return (
    <main
      data-testid="active-match-stage"
      className="flex flex-1 flex-col justify-between gap-3 overflow-y-auto p-4 sm:p-5 text-[#2b1a0e]"
    >
      <div className="pkst-match-banner flex flex-wrap items-center justify-between gap-3 rounded-2xl px-4 py-3">
        <div>
          <p className="text-[11px] font-bold uppercase tracking-widest text-[#e5c278]">
            {match.mode === 'pvp' ? 'Online PvP League Duel' : 'League AI Practice Duel'} ·{' '}
            {boardConfig?.name ?? match.boardTheme}
          </p>
          <h2 className="mt-0.5 text-xl font-black text-[#fff3cc]">
            Match Active — Turn {match.state.turn_number} ({phaseLabel})
          </h2>
          <p className="text-xs text-[#e7cf9e]">
            Match ID: <span className="font-mono" data-testid="active-match-id">{match.matchId}</span> ·
            Seat: <strong>{match.yourPlayerId}</strong> ·{' '}
            <strong>{isYourTurn ? 'Your Turn' : `${match.opponentNickname}'s Turn`}</strong>
          </p>
        </div>

        <div className="flex items-center gap-2">
          {!match.ended && canEndTurn(match.validActions) && (
            <button
              type="button"
              data-testid="active-match-end-turn"
              onClick={() =>
                matchClient.sendAction({ EndTurn: { player: match.yourPlayerId } })
              }
              className="pkst-bronze-button cursor-pointer rounded-xl px-4 py-2 text-xs font-extrabold"
            >
              End Turn
            </button>
          )}
          {!match.ended ? (
            <button
              type="button"
              data-testid="active-match-concede"
              onClick={() =>
                matchClient.sendAction({ Concede: { player: match.yourPlayerId } })
              }
              className="pkst-secondary-button cursor-pointer rounded-xl px-3.5 py-2 text-xs font-extrabold"
            >
              Concede
            </button>
          ) : (
            <button
              type="button"
              data-testid="active-match-return-lobby"
              onClick={() => matchClient.clearEndedMatch()}
              className="pkst-bronze-button cursor-pointer rounded-xl px-4 py-2 text-xs font-extrabold"
            >
              Return to Lobby
            </button>
          )}
        </div>
      </div>

      {match.opponentDisconnected && (
        <div
          role="status"
          data-testid="active-match-opponent-disconnected"
          className="pkst-wax-warning rounded-xl px-4 py-2 text-xs font-bold"
        >
          {match.opponentNickname} disconnected — waiting up to {match.opponentDisconnected.graceSeconds}s for reconnection.
        </div>
      )}

      {match.rope && (
        <div
          role="status"
          data-testid="active-match-rope-warning"
          className="pkst-wax-error rounded-xl px-4 py-2 text-xs font-bold"
        >
          Turn Rope Burning! {match.rope.secondsRemaining}s remaining on Turn {match.rope.turnNumber}.
        </div>
      )}

      <div className="grid flex-1 grid-cols-1 gap-4 md:grid-cols-2">
        {/* Viewer Hero Ledger */}
        <section
          data-testid="active-match-viewer-card"
          className="pkst-parchment-well flex flex-col justify-between rounded-2xl p-4"
        >
          <div>
            <span className="rounded-full border border-[#8f6a2e] bg-[#f8ecd0] px-2.5 py-0.5 text-[10px] font-extrabold uppercase tracking-wider text-[#4b2d0d]">
              Your Seat ({match.yourPlayerId})
            </span>
            <h3 className="mt-2 text-lg font-bold text-[#2b1a0e]">
              {viewerState.hero.class} Hero ({viewerState.hero.primary_type})
            </h3>
            <div className="mt-3 grid grid-cols-3 gap-2 text-center text-xs font-bold">
              <div className="rounded-xl border border-[#b38c4e] bg-[#fbf3df] p-2">
                <p className="text-[10px] text-[#6b4b28]">HP</p>
                <p className="text-base font-black text-[#8f2d24]">
                  {viewerState.hero.hp} / {viewerState.hero.max_hp}
                </p>
              </div>
              <div className="rounded-xl border border-[#b38c4e] bg-[#fbf3df] p-2">
                <p className="text-[10px] text-[#6b4b28]">Mana</p>
                <p className="text-base font-black text-[#1f4d7a]">
                  {viewerState.mana} / {viewerState.max_mana}
                </p>
              </div>
              <div className="rounded-xl border border-[#b38c4e] bg-[#fbf3df] p-2">
                <p className="text-[10px] text-[#6b4b28]">Hand / Deck</p>
                <p className="text-base font-black text-[#3b2109]">
                  {viewerState.hand_count} / {viewerState.deck_count}
                </p>
              </div>
            </div>
          </div>
          <p className="mt-3 text-xs font-semibold text-[#5a3b1b]">
            Valid actions ready: <strong data-testid="active-match-valid-actions">{match.validActions.length}</strong> ·
            Type Burst charges: <strong>{viewerState.hero.type_burst_charges}</strong>
          </p>
        </section>

        {/* Opponent Hero Ledger */}
        <section
          data-testid="active-match-opponent-card"
          className="pkst-parchment-well flex flex-col justify-between rounded-2xl p-4"
        >
          <div>
            <span className="rounded-full border border-[#8f6a2e] bg-[#f8ecd0] px-2.5 py-0.5 text-[10px] font-extrabold uppercase tracking-wider text-[#4b2d0d]">
              Opponent ({opponentState.id})
            </span>
            <h3 className="mt-2 text-lg font-bold text-[#2b1a0e]">
              {match.opponentNickname} · {match.opponentClass}
            </h3>
            <div className="mt-3 grid grid-cols-3 gap-2 text-center text-xs font-bold">
              <div className="rounded-xl border border-[#b38c4e] bg-[#fbf3df] p-2">
                <p className="text-[10px] text-[#6b4b28]">HP</p>
                <p className="text-base font-black text-[#8f2d24]">
                  {opponentState.hero.hp} / {opponentState.hero.max_hp}
                </p>
              </div>
              <div className="rounded-xl border border-[#b38c4e] bg-[#fbf3df] p-2">
                <p className="text-[10px] text-[#6b4b28]">Mana</p>
                <p className="text-base font-black text-[#1f4d7a]">
                  {opponentState.mana} / {opponentState.max_mana}
                </p>
              </div>
              <div className="rounded-xl border border-[#b38c4e] bg-[#fbf3df] p-2">
                <p className="text-[10px] text-[#6b4b28]">Hand / Deck</p>
                <p className="text-base font-black text-[#3b2109]">
                  {match.state.opponent_hand_count} / {match.state.opponent_deck_count}
                </p>
              </div>
            </div>
          </div>
          <p className="mt-3 text-xs text-[#664522]">
            Opponent hand cards remain strictly redacted (card backs only).
          </p>
        </section>
      </div>

      {match.ended && (
        <div
          data-testid="active-match-ended-summary"
          className="pkst-parchment-well flex flex-wrap items-center justify-between gap-3 rounded-2xl p-4"
        >
          <div>
            <p className="text-sm font-black text-[#3b2109]">
              {match.ended.winner === match.yourPlayerId
                ? 'Victory!'
                : match.ended.winner === null
                  ? 'Draw Match'
                  : 'Defeat'}{' '}
              ({match.ended.reason})
            </p>
            <p className="text-xs text-[#5a3b1b]">
              {match.ended.turnsPlayed} turns played · {match.ended.durationSecs}s
              {match.ended.reward
                ? ` · Reward: +${match.ended.reward.gold_earned}G (Balance: ${match.ended.reward.new_gold_balance}G)`
                : ''}
            </p>
          </div>
          <button
            type="button"
            onClick={() => matchClient.clearEndedMatch()}
            className="pkst-bronze-button cursor-pointer rounded-xl px-4 py-2 text-xs font-extrabold"
          >
            Back to League Lobby
          </button>
        </div>
      )}
    </main>
  );
}

export default function App() {
  const auth = useAuthStore();
  const matchState = useMatchClient(matchClient);
  const [activeTab, setActiveTab] = useState<TavernTab>('hall');

  const pathname = typeof window !== 'undefined' ? window.location.pathname : '/';
  const search = typeof window !== 'undefined' ? window.location.search : '';
  const hash = typeof window !== 'undefined' ? window.location.hash : '';
  const params = new URLSearchParams(search);

  const isMockup = pathname.startsWith('/mockup');
  const isCardsPreview =
    pathname.startsWith('/cards-preview') ||
    hash === '#/cards-preview' ||
    params.get('preview') === 'cards';

  useEffect(() => {
    if (!isMockup && !isCardsPreview && auth.status === 'idle') {
      void hydrateSession();
    }
  }, [isMockup, isCardsPreview, auth.status]);

  const isFullyAuthenticated =
    auth.status === 'authenticated' && auth.account !== null && !auth.pendingSecretKey;

  useEffect(() => {
    if (isMockup || isCardsPreview) return;
    if (isFullyAuthenticated && auth.sessionToken) {
      matchClient.connect(auth.sessionToken);
    } else {
      matchClient.disconnect(true);
    }
  }, [isMockup, isCardsPreview, isFullyAuthenticated, auth.sessionToken]);

  if (isMockup) {
    return <MockupPage />;
  }

  if (isCardsPreview) {
    return <CardsShowcase />;
  }

  // Show AuthPage until authenticated AND one-time secret key has been acknowledged.
  if (!isFullyAuthenticated || !auth.account) {
    return <AuthPage />;
  }

  const starterOption = getStarterClassOption(auth.account.starter_class);

  return (
    <div className="pkst-tavern-backdrop min-h-screen w-full flex items-center justify-center p-2 sm:p-4">
      <div
        className="pkst-codex-frame w-full max-w-[1320px] rounded-2xl p-[5px]"
        data-testid="trainer-hall"
      >
        <div className="pkst-codex-inner flex min-h-[660px] lg:aspect-[16/9] lg:min-h-0 flex-col overflow-hidden rounded-[12px]">
          <header className="pkst-wood-header flex flex-wrap items-center justify-between gap-2.5 px-4 py-2.5 text-[#f8e7c2]">
            <div className="flex items-center gap-2.5">
              <h1 className="text-lg font-bold tracking-wide text-[#fae8bc]">Pokestone</h1>
              <span className="hidden sm:inline-block rounded-full border border-[#c99538]/70 bg-[#2d180a]/75 px-2.5 py-0.5 text-[10px] font-semibold uppercase tracking-widest text-[#f1cb73]">
                Non-Commercial Fan-Game
              </span>
            </div>

            {/* Carved Tavern Navigation Rail */}
            <nav
              aria-label="Tavern navigation"
              data-testid="tavern-nav"
              className="pkst-tab-rail flex items-center gap-1 rounded-xl p-1 text-xs font-bold"
            >
              <button
                type="button"
                data-testid="nav-tab-hall"
                onClick={() => setActiveTab('hall')}
                className={[
                  'inline-flex cursor-pointer items-center gap-1.5 rounded-lg px-3 py-1 transition',
                  activeTab === 'hall' ? 'pkst-tab-active' : 'pkst-tab-inactive',
                ].join(' ')}
              >
                <span>{matchState.activeMatch ? 'Active Duel' : 'League Lobby'}</span>
                {matchState.activeMatch && (
                  <span className="h-2 w-2 rounded-full bg-[#3f7a28]" aria-hidden="true" />
                )}
              </button>
              <button
                type="button"
                data-testid="nav-tab-shop"
                onClick={() => setActiveTab('shop')}
                className={[
                  'inline-flex cursor-pointer items-center gap-1.5 rounded-lg px-3 py-1 transition',
                  activeTab === 'shop' ? 'pkst-tab-active' : 'pkst-tab-inactive',
                ].join(' ')}
              >
                <span>Pack Shop</span>
                {auth.account.welcome_packs_remaining > 0 && (
                  <span
                    data-testid="nav-welcome-badge"
                    className="rounded-full bg-[#8f2d24] px-1.5 py-[1px] text-[10px] font-black text-[#fff3d2]"
                  >
                    {auth.account.welcome_packs_remaining}
                  </span>
                )}
              </button>
              <button
                type="button"
                data-testid="nav-tab-decks"
                onClick={() => setActiveTab('decks')}
                className={[
                  'cursor-pointer rounded-lg px-3 py-1 transition',
                  activeTab === 'decks' ? 'pkst-tab-active' : 'pkst-tab-inactive',
                ].join(' ')}
              >
                Deck Builder
              </button>
              <a
                href="/mockup"
                data-testid="nav-tab-mockup"
                className="pkst-tab-inactive rounded-lg px-3 py-1 transition"
              >
                Mockup Arena
              </a>
            </nav>

            <div className="flex items-center gap-2">
              <span
                data-testid="header-gold-badge"
                className="rounded-lg border border-[#c99538] bg-[#361e0c] px-2.5 py-1 font-mono text-xs font-extrabold text-[#fae187]"
              >
                {auth.account.gold} G
              </span>
              <span
                className="rounded-lg border border-[#b58330] bg-[#2c1709] px-2.5 py-1 text-xs font-semibold text-[#f7dca0]"
                data-testid="hall-trainer-badge"
              >
                {auth.account.nickname} · {starterOption?.displayLabel ?? auth.account.starter_class}
              </span>
              <button
                type="button"
                data-testid="logout-button"
                onClick={() => {
                  matchClient.disconnect(true);
                  setActiveTab('hall');
                  logoutTrainer();
                }}
                className="pkst-secondary-button cursor-pointer rounded-lg px-3 py-1 text-xs font-bold"
              >
                Log Out
              </button>
            </div>
          </header>

          {activeTab === 'hall' &&
            (matchState.activeMatch ? (
              <ActiveMatchPreview match={matchState.activeMatch} />
            ) : (
              <LobbyPage
                onNavigateToShop={() => setActiveTab('shop')}
                onNavigateToDeckBuilder={() => setActiveTab('decks')}
                onEnterActiveMatch={() => setActiveTab('hall')}
              />
            ))}

          {activeTab === 'shop' && (
            <ShopPage onNavigateToDeckBuilder={() => setActiveTab('decks')} />
          )}

          {activeTab === 'decks' && <DeckBuilderPage />}

          <footer className="flex flex-wrap items-center justify-between gap-2 border-t border-[#b89458] bg-[#e3c998]/85 px-4 py-1.5 text-[11px] text-[#4b3119]">
            <p>
              <strong>Non-Commercial Fan-Game:</strong> Pokémon is a trademark of Nintendo,
              Creatures Inc., and GAME FREAK Inc.
            </p>
            <p className="flex items-center gap-2 font-semibold">
              <span>Open Assets:</span>
              <a
                href={assetManifest.attribution.models3d}
                target="_blank"
                rel="noreferrer"
                className="text-[#6e3a0c] underline underline-offset-2"
              >
                Pokemon-3D-api/assets
              </a>
              <span aria-hidden="true">·</span>
              <a
                href={assetManifest.attribution.sprites2d}
                target="_blank"
                rel="noreferrer"
                className="text-[#6e3a0c] underline underline-offset-2"
              >
                PokeAPI/sprites
              </a>
            </p>
          </footer>
        </div>
      </div>
    </div>
  );
}
