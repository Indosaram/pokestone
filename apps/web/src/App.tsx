import { useEffect, useState } from 'react';
import { assetManifest } from './assets/manifest';
import { CardsShowcase } from './components/CardsShowcase';
import { AuthPage } from './pages/AuthPage';
import { DeckBuilderPage } from './pages/DeckBuilderPage';
import { MockupPage } from './pages/MockupPage';
import { ShopPage } from './pages/ShopPage';
import {
  getStarterClassOption,
  hydrateSession,
  logoutTrainer,
  useAuthStore,
} from './state/authStore';

type TavernTab = 'hall' | 'shop' | 'decks';

export default function App() {
  const auth = useAuthStore();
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

  if (isMockup) {
    return <MockupPage />;
  }

  if (isCardsPreview) {
    return <CardsShowcase />;
  }

  // Show AuthPage until authenticated AND one-time secret key has been acknowledged.
  if (auth.status !== 'authenticated' || !auth.account || auth.pendingSecretKey) {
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
                  'cursor-pointer rounded-lg px-3 py-1 transition',
                  activeTab === 'hall' ? 'pkst-tab-active' : 'pkst-tab-inactive',
                ].join(' ')}
              >
                League Hall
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
            <main className="flex flex-1 flex-col items-center justify-center gap-5 p-6 text-center overflow-y-auto">
              <div className="pkst-parchment-well flex max-w-2xl flex-col items-center rounded-2xl p-6">
                {starterOption && (
                  <div className="pkst-spotlight-pedestal flex h-36 w-36 items-center justify-center rounded-full p-2.5">
                    <img
                      src={starterOption.hero.assets.officialArtworkRegular}
                      alt={starterOption.hero.pokemonName}
                      className="h-28 w-28 object-contain"
                    />
                  </div>
                )}
                <h2 className="mt-4 text-2xl font-bold text-[#2b1a0e]">
                  Welcome to the League Tavern, {auth.account.nickname}!
                </h2>
                <p className="mt-1.5 text-sm text-[#55381c]">
                  Starter Class:{' '}
                  <strong>
                    {starterOption
                      ? `${starterOption.hero.trainerName} & ${starterOption.hero.pokemonName} (${starterOption.displayLabel})`
                      : auth.account.starter_class}
                  </strong>
                </p>

                <div className="mt-4 flex flex-wrap justify-center gap-3 text-xs font-bold">
                  <span
                    className="rounded-lg border border-[#a98144] bg-[#f8efd9] px-3.5 py-2 text-[#472c12]"
                    data-testid="hall-welcome-packs"
                  >
                    Welcome Packs Ready: {auth.account.welcome_packs_remaining}
                  </span>
                  <span className="rounded-lg border border-[#a98144] bg-[#f8efd9] px-3.5 py-2 text-[#472c12]">
                    Gold: {auth.account.gold}
                  </span>
                  <span
                    className="rounded-lg border border-[#a98144] bg-[#f8efd9] px-3.5 py-2 font-mono text-[#5e4123]"
                    data-testid="hall-public-id"
                  >
                    ID: {auth.account.public_id}
                  </span>
                </div>

                <div className="mt-5 flex flex-wrap justify-center gap-3">
                  <button
                    type="button"
                    data-testid="hall-open-shop-cta"
                    onClick={() => setActiveTab('shop')}
                    className="pkst-bronze-button cursor-pointer rounded-xl px-5 py-2.5 text-sm font-extrabold"
                  >
                    {auth.account.welcome_packs_remaining > 0
                      ? `Open Welcome Packs (${auth.account.welcome_packs_remaining})`
                      : 'Visit Pack Shop'}
                  </button>
                  <button
                    type="button"
                    data-testid="hall-open-decks-cta"
                    onClick={() => setActiveTab('decks')}
                    className="pkst-secondary-button cursor-pointer rounded-xl px-5 py-2.5 text-sm font-extrabold"
                  >
                    Open Deck Builder
                  </button>
                </div>
              </div>
            </main>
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
