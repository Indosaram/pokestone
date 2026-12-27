import { useEffect, useState } from 'react';
import { assetManifest } from './assets/manifest';
import { CardsShowcase } from './components/CardsShowcase';
import { AuthPage } from './pages/AuthPage';
import { DeckBuilderPage } from './pages/DeckBuilderPage';
import { LobbyPage } from './pages/LobbyPage';
import { MatchPage } from './pages/MatchPage';
import { MockupPage } from './pages/MockupPage';
import { ShopPage } from './pages/ShopPage';
import {
  getStarterClassOption,
  hydrateSession,
  logoutTrainer,
  useAuthStore,
} from './state/authStore';
import { matchClient, useMatchClient } from './state/matchClient';

type TavernTab = 'hall' | 'shop' | 'decks';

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

  // Seamlessly transition to full-viewport 16:9 MatchPage whenever a live match is active.
  if (matchState.activeMatch) {
    return (
      <MatchPage
        match={matchState.activeMatch}
        onReturnToLobby={() => setActiveTab('hall')}
      />
    );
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
                <span>League Lobby</span>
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

          {activeTab === 'hall' && (
            <LobbyPage
              onNavigateToShop={() => setActiveTab('shop')}
              onNavigateToDeckBuilder={() => setActiveTab('decks')}
              onEnterActiveMatch={() => setActiveTab('hall')}
            />
          )}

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
