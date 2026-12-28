import { useCallback, useEffect, useState } from 'react';
import { hallAmbience } from './fx/effects';
import { FxSurface } from './fx/FxSurface';
import { FanGameNotice } from './components/FanGameNotice';
import { HeroPortrait } from './components/HeroPortrait';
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
  getStarterClassOption,
  hydrateSession,
  logoutTrainer,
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
            matchClient.startAiMatch(deckId, 'random', null);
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

      {activeTab === 'ranks' && <LeaderboardPage />}

      <div className="pk-bar">
        <div className="flex items-center gap-2.5" data-testid="hall-trainer-badge">
          {starterOption && <HeroPortrait option={starterOption} className="h-12 w-12 !border-[3px]" />}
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
