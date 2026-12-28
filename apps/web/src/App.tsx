import { useCallback, useEffect, useState } from 'react';
import { hallAmbience } from './fx/effects';
import { FxSurface } from './fx/FxSurface';
import { FanGameNotice } from './components/FanGameNotice';
import { HeroPortrait } from './components/HeroPortrait';
import { PartnerSprite } from './components/PartnerCompanion';
import {
  OnboardingGuide,
  loadOnboardingProgress,
  saveOnboardingProgress,
  type OnboardingProgressRecord,
} from './components/OnboardingGuide';
import { CardsShowcase } from './components/CardsShowcase';
import { AuthPage } from './pages/AuthPage';
import { DeckBuilderPage } from './pages/DeckBuilderPage';
import { LeaderboardPage } from './pages/LeaderboardPage';
import { LobbyPage } from './pages/LobbyPage';
import { MatchPage } from './pages/MatchPage';
import { MockupPage } from './pages/MockupPage';
import { ShopPage } from './pages/ShopPage';
import {
  dismissUnackedKeyWarning,
  getStarterClassOption,
  handleSessionExpired,
  hasStoredSessionToken,
  hydrateSession,
  logoutTrainer,
  resolveAccountPartner,
  useAuthStore,
} from './state/authStore';
import { DECK_SIZE, fetchDecks, type DeckResponse } from './state/collectionApi';
import { matchClient, useMatchClient } from './state/matchClient';
import { t } from './i18n';
import { matchAudio } from './audio/matchAudio';
import { AudioControl } from './components/AudioControl';
import { LanguageSwitch } from './components/LanguageSwitch';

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
};

type TavernTab = 'hall' | 'shop' | 'decks' | 'ranks';

export default function App() {
  const auth = useAuthStore();
  const matchState = useMatchClient(matchClient);
  const [activeTab, setActiveTab] = useState<TavernTab>('hall');
  const [ranksInitialTab, setRanksInitialTab] = useState<'pvp' | 'cosmetics'>('pvp');
  const [isOpeningPack, setIsOpeningPack] = useState(false);
  const [isTowerMode, setIsTowerMode] = useState(false);
  const [legalDecks, setLegalDecks] = useState<DeckResponse[]>([]);
  const [decksLoaded, setDecksLoaded] = useState(false);
  const [deckRefreshKey, setDeckRefreshKey] = useState(0);
  const [guideProgress, setGuideProgress] = useState<OnboardingProgressRecord>({
    started: false,
    dismissed: false,
    playedMatch: false,
  });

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
    if (isFullyAuthenticated && auth.sessionToken && auth.account) {
      matchClient.connect(auth.sessionToken);
      const saved = loadOnboardingProgress(auth.account.public_id);
      setGuideProgress(saved);
      setDecksLoaded(false);
      void fetchDecks(auth.sessionToken)
        .then((decks) => {
          setLegalDecks(decks.filter((d) => d.cards.length === DECK_SIZE));
          setDecksLoaded(true);
        })
        .catch(() => {
          setDecksLoaded(true);
        });
    } else {
      matchClient.disconnect(true);
      setLegalDecks([]);
      setDecksLoaded(false);
    }
  }, [isMockup, isCardsPreview, isFullyAuthenticated, auth.sessionToken, auth.account?.public_id]);

  // Automatically sign out and transition to login when the server rejects the live WS session.
  useEffect(() => {
    if (!isFullyAuthenticated) return;
    if (
      matchState.connectionStatus === 'auth_failed' &&
      (matchState.lastError?.code === 'invalid_session' ||
        matchState.lastError?.code === 'unauthenticated')
    ) {
      matchClient.disconnect(true);
      handleSessionExpired(matchState.lastError?.message);
    }
  }, [isFullyAuthenticated, matchState.connectionStatus, matchState.lastError]);

  // Activate in-game onboarding automatically for new trainers (still have welcome packs or no legal deck)
  useEffect(() => {
    if (!isFullyAuthenticated || !auth.account || !decksLoaded) return;
    const isFreshTrainer =
      auth.account.welcome_packs_remaining > 0 || legalDecks.length === 0;
    if (isFreshTrainer && !guideProgress.started && !guideProgress.dismissed && !guideProgress.playedMatch) {
      const next: OnboardingProgressRecord = { ...guideProgress, started: true };
      setGuideProgress(next);
      saveOnboardingProgress(auth.account.public_id, next);
    }
  }, [isFullyAuthenticated, auth.account, decksLoaded, legalDecks.length, guideProgress]);

  // Complete step 3 automatically as soon as the trainer enters their first match
  useEffect(() => {
    if (!matchState.activeMatch || !auth.account) return;
    if (!guideProgress.playedMatch) {
      const next: OnboardingProgressRecord = { ...guideProgress, playedMatch: true };
      setGuideProgress(next);
      saveOnboardingProgress(auth.account.public_id, next);
    }
  }, [matchState.activeMatch, auth.account, guideProgress]);

  const handleDecksSynced = useCallback((decks: DeckResponse[]) => {
    setLegalDecks(decks.filter((d) => d.cards.length === DECK_SIZE));
    setDecksLoaded(true);
  }, []);

  const handleGuideDeckCreated = useCallback((created: DeckResponse) => {
    setLegalDecks((prev) => [created, ...prev.filter((d) => d.id !== created.id)]);
    setDecksLoaded(true);
    setDeckRefreshKey((prev) => prev + 1);
  }, []);

  const handleDismissGuide = useCallback(() => {
    if (!auth.account) return;
    const next: OnboardingProgressRecord = { ...guideProgress, dismissed: true };
    setGuideProgress(next);
    saveOnboardingProgress(auth.account.public_id, next);
  }, [auth.account, guideProgress]);

  useEffect(() => {
    if (isMockup || isCardsPreview || matchState.activeMatch) return;
    const nextTrack =
      isOpeningPack && activeTab === 'shop'
        ? 'pack'
        : isTowerMode && activeTab === 'hall'
          ? 'tower'
          : 'center';
    matchAudio.setBgm(nextTrack);
  }, [isMockup, isCardsPreview, matchState.activeMatch, isOpeningPack, isTowerMode, activeTab]);

  if (isMockup) {
    return <MockupPage />;
  }

  if (isCardsPreview) {
    return <CardsShowcase />;
  }

  // While validating a stored session token, show a lounge loading screen instead of flashing AuthPage.
  if ((auth.status === 'idle' || auth.status === 'hydrating') && hasStoredSessionToken()) {
    return (
      <div className="pk-hall" data-testid="auth-hydrating">
        <FxSurface onReady={hallAmbience} />
        <header className="flex items-center justify-center px-5 pt-4 md:justify-between">
          <h1>
            <span className="sr-only">{t('Pokestone')}</span>
            <img src="/ui/logo.webp" alt="" className="pk-logo" />
          </h1>
        </header>
        <main className="pk-stage flex flex-col items-center justify-center px-4 py-3">
          <section className="pk-wood m-auto flex w-full max-w-[520px] flex-col items-center gap-4 px-8 pb-8 text-center">
            <h2 className="pk-ribbon -mt-3">{t('Signing you in…')}</h2>
            <p className="text-[18px] font-semibold text-[#ffe6b4]">
              {t('Checking your Trainer session with the Pokémon Center.')}
            </p>
          </section>
        </main>
        <FanGameNotice />
      </div>
    );
  }

  // Transient network/5xx error while a stored session token still exists: allow retry without wiping the session.
  if (auth.status === 'error') {
    return (
      <div className="pk-hall" data-testid="auth-hydration-error">
        <FxSurface onReady={hallAmbience} />
        <header className="flex items-center justify-center px-5 pt-4 md:justify-between">
          <h1>
            <span className="sr-only">{t('Pokestone')}</span>
            <img src="/ui/logo.webp" alt="" className="pk-logo" />
          </h1>
        </header>
        <main className="pk-stage flex flex-col items-center justify-center px-4 py-3">
          <section className="pk-wood m-auto flex w-full max-w-[560px] flex-col items-center gap-5 px-8 pb-8 text-center">
            <h2 className="pk-ribbon -mt-3">{t('Connection Issue')}</h2>
            {auth.error && (
              <div role="alert" data-testid="auth-error" className="pk-message pk-message--error w-full">
                {auth.error}
              </div>
            )}
            <div className="flex w-full flex-col gap-3 sm:flex-row">
              <button
                type="button"
                data-testid="auth-retry-btn"
                onClick={() => {
                  matchAudio.playUiClick();
                  void hydrateSession();
                }}
                className="pk-btn flex-1 text-[20px]"
              >
                {t('Retry')}
              </button>
              <button
                type="button"
                data-testid="auth-switch-trainer-btn"
                onClick={() => {
                  matchAudio.playUiClick();
                  logoutTrainer();
                }}
                className="pk-btn pk-btn--stone text-[17px]"
              >
                {t('Switch Trainer')}
              </button>
            </div>
          </section>
        </main>
        <FanGameNotice />
      </div>
    );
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

  const account = auth.account;
  const starterOption = getStarterClassOption(auth.account.starter_class);

  const tabs: Array<{ id: TavernTab; label: string }> = [
    { id: 'hall', label: t('Play') },
    { id: 'shop', label: t('Shop') },
    { id: 'decks', label: t('Collection') },
    { id: 'ranks', label: t('Ranks') },
  ];

  const showOnboardingGuide =
    decksLoaded &&
    !isOpeningPack &&
    !guideProgress.dismissed &&
    !guideProgress.playedMatch &&
    (guideProgress.started ||
      account.welcome_packs_remaining > 0 ||
      legalDecks.length === 0);

  return (
    <div className="pk-hall" data-testid="trainer-hall">
      <FxSurface onReady={hallAmbience} />
      <h1 className="sr-only">{t('Pokestone')}</h1>

      {auth.unackedKeyWarning && (
        <div
          role="alert"
          data-testid="unacked-key-warning"
          className="pk-message pk-message--error mx-auto mt-2 flex w-[min(960px,calc(100%-24px))] flex-wrap items-center justify-between gap-3 px-4 py-2.5 text-[15px]"
        >
          <span>
            {t(
              'Secret key not confirmed: this browser stays signed in while your session is active, but the one-time key cannot be shown again. If you log out or switch devices, this account cannot be recovered.',
            )}
          </span>
          <button
            type="button"
            data-testid="dismiss-unacked-key-warning"
            onClick={() => {
              matchAudio.playUiClick();
              dismissUnackedKeyWarning();
            }}
            className="pk-btn pk-btn--stone pk-btn--small shrink-0"
          >
            {t('Dismiss')}
          </button>
        </div>
      )}

      {showOnboardingGuide && (
        <OnboardingGuide
          account={account}
          sessionToken={auth.sessionToken}
          activeTab={activeTab}
          legalDecks={legalDecks}
          decksLoaded={decksLoaded}
          isMatchConnected={matchState.connectionStatus === 'authenticated'}
          onNavigateToShop={() => setActiveTab('shop')}
          onNavigateToDecks={() => setActiveTab('decks')}
          onNavigateToPractice={() => setActiveTab('hall')}
          onDeckCreated={handleGuideDeckCreated}
          onStartPracticeMatch={(deckId) => {
            matchClient.clearError();
            matchClient.startAiMatch(deckId, null);
          }}
          onDismiss={handleDismissGuide}
        />
      )}

      {activeTab === 'hall' && (
        <LobbyPage
          onNavigateToShop={() => setActiveTab('shop')}
          onNavigateToDeckBuilder={() => setActiveTab('decks')}
          onEnterActiveMatch={() => setActiveTab('hall')}
          onTowerModeChange={setIsTowerMode}
          deckRefreshKey={deckRefreshKey}
          onDecksLoaded={handleDecksSynced}
        />
      )}

      {activeTab === 'shop' && (
        <ShopPage
          onNavigateToDeckBuilder={() => setActiveTab('decks')}
          onPackOpeningChange={setIsOpeningPack}
        />
      )}

      {activeTab === 'decks' && (
        <DeckBuilderPage
          deckRefreshKey={deckRefreshKey}
          onDecksChanged={handleDecksSynced}
        />
      )}

      {activeTab === 'ranks' && <LeaderboardPage initialTab={ranksInitialTab} />}

      <div className="pk-bar">
        <div className="flex items-center gap-2.5" data-testid="hall-trainer-badge">
          {starterOption && <HeroPortrait option={starterOption} className="h-12 w-12 !border-[3px]" />}
          <button
            type="button"
            data-testid="hall-partner-badge"
            title={t('Change Partner Pokémon')}
            onClick={() => {
              matchAudio.playUiSelect();
              setRanksInitialTab('cosmetics');
              setActiveTab('ranks');
            }}
            className="relative flex h-12 w-12 shrink-0 items-center justify-center rounded-full border-2 border-[#c99a3e] bg-[#261408] shadow-inner transition-transform hover:scale-105"
          >
            <PartnerSprite
              dexId={resolveAccountPartner(auth.account).dexId}
              shiny={resolveAccountPartner(auth.account).shiny}
              size={40}
            />
          </button>
          <div className="flex flex-col leading-tight">
            <span className="pk-title max-w-[130px] sm:max-w-[180px] truncate text-[19px]">
              {auth.account.nickname}
            </span>
            {auth.account.equipped_title && (
              <span
                data-testid="hall-trainer-title"
                className="max-w-[150px] truncate text-[12px] font-bold text-[#f2c14e]"
              >
                {t(TITLE_LABELS[auth.account.equipped_title] ?? auth.account.equipped_title)}
              </span>
            )}
          </div>
        </div>

        <nav
          aria-label={t('Pokémon Center navigation')}
          data-testid="tavern-nav"
          className="pk-socket flex items-center gap-1 p-1 max-sm:order-last"
        >
          {tabs.map((tab) => (
            <button
              key={tab.id}
              type="button"
              data-testid={`nav-tab-${tab.id}`}
              aria-pressed={activeTab === tab.id}
              onClick={() => {
                if (activeTab !== tab.id) matchAudio.playUiSelect();
                if (tab.id === 'ranks') setRanksInitialTab('pvp');
                setActiveTab(tab.id);
              }}
              className="pk-tab inline-flex items-center gap-1.5"
            >
              {tab.label}
              {tab.id === 'shop' && account.welcome_packs_remaining > 0 && (
                <span
                  data-testid="nav-welcome-badge"
                  className="rounded-full bg-[#c5301f] px-2 text-[14px] text-[#fff6df] shadow-[0_0_0_2px_#1f1005]"
                >
                  {account.welcome_packs_remaining}
                </span>
              )}
            </button>
          ))}
        </nav>

        <div className="flex items-center gap-4">
          <span data-testid="header-gold-badge" className="pk-gold-text inline-flex items-center gap-1.5 text-[21px]">
            <span className="pk-coin" aria-hidden="true" />
            {auth.account.gold} G
          </span>
          <span
            data-testid="header-dust-badge"
            title={t('Pocket Dust (used to craft cards)')}
            className="inline-flex items-center gap-1.5 font-[family-name:var(--pk-display)] text-[20px] text-[#9edfff] [text-shadow:var(--pk-outline)]"
          >
            <span className="pk-dust !h-5 !w-5" aria-hidden="true" />
            {auth.account.dust ?? 0}
          </span>
          <LanguageSwitch />
          <AudioControl variant="bar" />
          <button
            type="button"
            data-testid="logout-button"
            onClick={() => {
              matchAudio.playUiClick();
              matchClient.disconnect(true);
              setActiveTab('hall');
              logoutTrainer();
            }}
            className="pk-btn pk-btn--stone pk-btn--small"
          >{t('Log Out')}</button>
        </div>
      </div>
      <FanGameNotice />
    </div>
  );
}
