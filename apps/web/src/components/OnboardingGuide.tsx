import React, { useState } from 'react';
import { matchAudio } from '../audio/matchAudio';
import { GameIcon } from './GameIcon';
import { t } from '../i18n';
import { STARTER_CLASS_OPTIONS, type AccountSummary } from '../state/authStore';
import {
  CollectionApiError,
  DECK_SIZE,
  autoBuildStarterDeck,
  type DeckResponse,
} from '../state/collectionApi';

export const WELCOME_PACK_TOTAL = 8;

export interface OnboardingProgressRecord {
  started: boolean;
  dismissed: boolean;
  playedMatch: boolean;
}

const DEFAULT_PROGRESS: OnboardingProgressRecord = {
  started: false,
  dismissed: false,
  playedMatch: false,
};

export function onboardingStorageKey(publicId: string): string {
  return `pokestone.onboarding.${publicId}`;
}

export function loadOnboardingProgress(publicId: string): OnboardingProgressRecord {
  if (typeof window === 'undefined') return DEFAULT_PROGRESS;
  try {
    const raw = window.localStorage.getItem(onboardingStorageKey(publicId));
    if (!raw) return DEFAULT_PROGRESS;
    const parsed = JSON.parse(raw) as Partial<OnboardingProgressRecord>;
    return {
      started: Boolean(parsed.started),
      dismissed: Boolean(parsed.dismissed),
      playedMatch: Boolean(parsed.playedMatch),
    };
  } catch {
    return DEFAULT_PROGRESS;
  }
}

export function saveOnboardingProgress(
  publicId: string,
  next: OnboardingProgressRecord,
): void {
  if (typeof window === 'undefined') return;
  try {
    window.localStorage.setItem(onboardingStorageKey(publicId), JSON.stringify(next));
  } catch {
    // Ignore storage quota / private-mode restrictions.
  }
}

export type InGameGuideStep = 'packs' | 'deck' | 'practice';

export interface OnboardingGuideProps {
  account: AccountSummary;
  sessionToken: string | null;
  activeTab: 'hall' | 'quests' | 'shop' | 'decks' | 'ranks';
  legalDecks: readonly DeckResponse[];
  decksLoaded: boolean;
  isMatchConnected: boolean;
  onNavigateToShop: () => void;
  onNavigateToDecks: () => void;
  onNavigateToPractice: () => void;
  onDeckCreated: (deck: DeckResponse) => void;
  onStartPracticeMatch: (deckId: number) => void;
  onDismiss: () => void;
  fetchImpl?: typeof fetch;
}

export const OnboardingGuide: React.FC<OnboardingGuideProps> = ({
  account,
  sessionToken,
  activeTab,
  legalDecks,
  decksLoaded,
  isMatchConnected,
  onNavigateToShop,
  onNavigateToDecks,
  onNavigateToPractice,
  onDeckCreated,
  onStartPracticeMatch,
  onDismiss,
  fetchImpl = fetch,
}) => {
  const [isAutoBuilding, setIsAutoBuilding] = useState(false);
  const [inlineError, setInlineError] = useState<string | null>(null);

  const packsOpened = Math.max(
    0,
    Math.min(WELCOME_PACK_TOTAL, WELCOME_PACK_TOTAL - account.welcome_packs_remaining),
  );
  const hasLegalDeck = legalDecks.some((d) => d.cards.length === DECK_SIZE);
  const packsDone = account.welcome_packs_remaining <= 0 || hasLegalDeck;
  const deckDone = hasLegalDeck;

  const activeStep: InGameGuideStep = !packsDone
    ? 'packs'
    : !deckDone
      ? 'deck'
      : 'practice';

  const firstDeck = legalDecks.find((d) => d.cards.length === DECK_SIZE) ?? null;

  const handleQuickAutoBuild = async () => {
    if (!sessionToken || isAutoBuilding) return;
    setIsAutoBuilding(true);
    setInlineError(null);
    try {
      const starterOption = STARTER_CLASS_OPTIONS.find(
        (opt) => opt.slug === account.starter_class,
      );
      const created = await autoBuildStarterDeck(
        sessionToken,
        {
          hero_class: account.starter_class,
          name: t('{0} Starter Deck', starterOption?.displayLabel ?? account.starter_class),
        },
        fetchImpl,
      );
      matchAudio.playDeckSave();
      onDeckCreated(created);
    } catch (err) {
      matchAudio.playUiError();
      setInlineError(
        err instanceof CollectionApiError
          ? err.message
          : t('Could not auto-build a 30-card starter deck yet. Open more Welcome Packs first.'),
      );
    } finally {
      setIsAutoBuilding(false);
    }
  };

  const steps: Array<{
    id: InGameGuideStep;
    label: string;
    done: boolean;
    active: boolean;
  }> = [
    {
      id: 'packs',
      label: packsDone
        ? t('Welcome Packs')
        : t('Welcome Packs ({0}/{1})', packsOpened, WELCOME_PACK_TOTAL),
      done: packsDone,
      active: activeStep === 'packs',
    },
    {
      id: 'deck',
      label: t('First 30-Card Deck'),
      done: deckDone,
      active: activeStep === 'deck',
    },
    {
      id: 'practice',
      label: t('First Practice Duel'),
      done: false,
      active: activeStep === 'practice',
    },
  ];

  return (
    <section
      aria-label={t('Starter Guide')}
      data-testid="in-game-onboarding-guide"
      data-step={activeStep}
      className="pk-socket pk-guide"
    >
      <div className="flex flex-wrap items-center gap-1.5">
        <span className="pk-title mr-1 text-[16px]">{t('Starter Guide')}</span>
        {steps.map((s, idx) => (
          <span
            key={s.id}
            data-testid={`guide-step-${s.id}`}
            data-state={s.done ? 'done' : s.active ? 'active' : 'upcoming'}
            className={`pk-step ${
              s.done ? 'pk-step--done !cursor-default' : s.active ? 'pk-step--active' : 'pk-step--upcoming'
            }`}
          >
            <span className="pk-step__num" aria-hidden="true">
              {s.done ? <GameIcon name="check" className="h-3 w-3" /> : idx + 1}
            </span>
            <span className={s.active ? '' : 'max-sm:sr-only'}>{s.label}</span>
          </span>
        ))}
      </div>

      <div className="flex flex-wrap items-center gap-2.5 max-sm:w-full max-sm:justify-between">
        {inlineError && (
          <span role="alert" data-testid="guide-error" className="text-[14px] font-semibold text-[#ffb3a4]">
            {inlineError}
          </span>
        )}

        {activeStep === 'packs' &&
          (activeTab !== 'shop' ? (
            <button
              type="button"
              data-testid="guide-action-shop"
              onClick={() => {
                matchAudio.playUiSelect();
                onNavigateToShop();
              }}
              className="pk-btn pk-btn--stone pk-btn--small"
            >
              {t('Open Welcome Packs ({0})', account.welcome_packs_remaining)}
            </button>
          ) : (
            <span
              data-testid="guide-shop-hint"
              className="text-[15px] font-semibold text-[#ffe6b4]"
            >
              {t('Open {0} more free packs below to unlock your starter deck.', account.welcome_packs_remaining)}
            </span>
          ))}

        {activeStep === 'deck' && (
          <>
            <button
              type="button"
              data-testid="guide-action-autobuild"
              disabled={isAutoBuilding || !decksLoaded}
              onClick={() => void handleQuickAutoBuild()}
              className="pk-btn pk-btn--stone pk-btn--small"
            >
              {isAutoBuilding ? t('Building...') : t('Auto-Build First Deck')}
            </button>
            {activeTab !== 'decks' && (
              <button
                type="button"
                data-testid="guide-action-decks"
                onClick={() => {
                  matchAudio.playUiClick();
                  onNavigateToDecks();
                }}
                className="pk-link text-[15px] font-semibold"
              >
                {t('Build Manually')}
              </button>
            )}
          </>
        )}

        {activeStep === 'practice' && firstDeck && (
          <button
            type="button"
            data-testid="guide-action-practice"
            onClick={() => {
              matchAudio.playUiSelect();
              if (isMatchConnected) {
                onStartPracticeMatch(firstDeck.id);
              } else {
                onNavigateToPractice();
              }
            }}
            className="pk-btn pk-btn--stone pk-btn--small"
          >
            {t('Start Practice Match')}
          </button>
        )}

        <button
          type="button"
          data-testid="guide-dismiss-btn"
          onClick={() => {
            matchAudio.playUiClick();
            onDismiss();
          }}
          className="pk-link text-[14px]"
        >
          {t('Skip')}
        </button>
      </div>
    </section>
  );
};

export default OnboardingGuide;
