import '@testing-library/jest-dom/vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  OnboardingGuide,
  loadOnboardingProgress,
  saveOnboardingProgress,
} from './OnboardingGuide';
import type { AccountSummary } from '../state/authStore';
import type { DeckResponse } from '../state/collectionApi';

afterEach(() => {
  cleanup();
  window.localStorage.clear();
  vi.restoreAllMocks();
});

const BASE_ACCOUNT: AccountSummary = {
  id: 10,
  public_id: 'guide_test_01',
  nickname: 'NewTrainer',
  starter_class: 'fire',
  gold: 0,
  welcome_packs_remaining: 8,
  pity_counter: 0,
  created_at: 1735200000,
};

const LEGAL_DECK: DeckResponse = {
  id: 99,
  name: 'Fire Starter Deck',
  hero_class: 'fire',
  cards: Array.from({ length: 30 }, () => ({ card_id: 'fire_01', finish: 'normal' as const })),
  created_at: 1735200100,
  updated_at: 1735200100,
};

function mockJson(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

describe('OnboardingGuide', () => {
  it('guides a fresh trainer through Welcome Packs -> 1-click Auto-Build Deck -> 1-click Practice Duel', async () => {
    const onNavigateToShop = vi.fn();
    const onNavigateToDecks = vi.fn();
    const onNavigateToPractice = vi.fn();
    const onDeckCreated = vi.fn();
    const onStartPracticeMatch = vi.fn();
    const onDismiss = vi.fn();

    const fetchMock = vi.fn().mockResolvedValueOnce(mockJson(201, LEGAL_DECK));

    const { rerender } = render(
      <OnboardingGuide
        account={BASE_ACCOUNT}
        sessionToken="pksess_test"
        activeTab="hall"
        legalDecks={[]}
        decksLoaded={true}
        isMatchConnected={true}
        onNavigateToShop={onNavigateToShop}
        onNavigateToDecks={onNavigateToDecks}
        onNavigateToPractice={onNavigateToPractice}
        onDeckCreated={onDeckCreated}
        onStartPracticeMatch={onStartPracticeMatch}
        onDismiss={onDismiss}
        fetchImpl={fetchMock as unknown as typeof fetch}
      />,
    );

    // Step 1: Open Welcome Packs (0/8)
    const guide = screen.getByTestId('in-game-onboarding-guide');
    expect(guide).toHaveAttribute('data-step', 'packs');
    expect(screen.getByTestId('guide-step-packs')).toHaveAttribute('data-state', 'active');
    fireEvent.click(screen.getByTestId('guide-action-shop'));
    expect(onNavigateToShop).toHaveBeenCalledTimes(1);

    // On Shop tab with packs left -> shows remaining count hint instead of redundant Shop button
    rerender(
      <OnboardingGuide
        account={{ ...BASE_ACCOUNT, welcome_packs_remaining: 3 }}
        sessionToken="pksess_test"
        activeTab="shop"
        legalDecks={[]}
        decksLoaded={true}
        isMatchConnected={true}
        onNavigateToShop={onNavigateToShop}
        onNavigateToDecks={onNavigateToDecks}
        onNavigateToPractice={onNavigateToPractice}
        onDeckCreated={onDeckCreated}
        onStartPracticeMatch={onStartPracticeMatch}
        onDismiss={onDismiss}
        fetchImpl={fetchMock as unknown as typeof fetch}
      />,
    );
    expect(screen.getByTestId('guide-shop-hint')).toHaveTextContent('3');

    // Step 2: All 8 packs opened -> 1-click Auto-Build Starter Deck
    rerender(
      <OnboardingGuide
        account={{ ...BASE_ACCOUNT, welcome_packs_remaining: 0 }}
        sessionToken="pksess_test"
        activeTab="shop"
        legalDecks={[]}
        decksLoaded={true}
        isMatchConnected={true}
        onNavigateToShop={onNavigateToShop}
        onNavigateToDecks={onNavigateToDecks}
        onNavigateToPractice={onNavigateToPractice}
        onDeckCreated={onDeckCreated}
        onStartPracticeMatch={onStartPracticeMatch}
        onDismiss={onDismiss}
        fetchImpl={fetchMock as unknown as typeof fetch}
      />,
    );
    expect(screen.getByTestId('in-game-onboarding-guide')).toHaveAttribute('data-step', 'deck');
    expect(screen.getByTestId('guide-step-packs')).toHaveAttribute('data-state', 'done');
    expect(screen.getByTestId('guide-step-deck')).toHaveAttribute('data-state', 'active');

    fireEvent.click(screen.getByTestId('guide-action-autobuild'));
    await waitFor(() => {
      expect(onDeckCreated).toHaveBeenCalledWith(LEGAL_DECK);
    });

    // Step 3: Legal deck exists -> 1-click Practice AI match
    rerender(
      <OnboardingGuide
        account={{ ...BASE_ACCOUNT, welcome_packs_remaining: 0 }}
        sessionToken="pksess_test"
        activeTab="shop"
        legalDecks={[LEGAL_DECK]}
        decksLoaded={true}
        isMatchConnected={true}
        onNavigateToShop={onNavigateToShop}
        onNavigateToDecks={onNavigateToDecks}
        onNavigateToPractice={onNavigateToPractice}
        onDeckCreated={onDeckCreated}
        onStartPracticeMatch={onStartPracticeMatch}
        onDismiss={onDismiss}
        fetchImpl={fetchMock as unknown as typeof fetch}
      />,
    );
    expect(screen.getByTestId('in-game-onboarding-guide')).toHaveAttribute('data-step', 'practice');
    expect(screen.getByTestId('guide-step-deck')).toHaveAttribute('data-state', 'done');
    expect(screen.getByTestId('guide-step-practice')).toHaveAttribute('data-state', 'active');

    fireEvent.click(screen.getByTestId('guide-action-practice'));
    expect(onStartPracticeMatch).toHaveBeenCalledWith(99);

    // Dismiss button triggers callback cleanly
    fireEvent.click(screen.getByTestId('guide-dismiss-btn'));
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });

  it('persists per-account onboarding progress in localStorage', () => {
    expect(loadOnboardingProgress('abc')).toEqual({
      started: false,
      dismissed: false,
      playedMatch: false,
    });
    saveOnboardingProgress('abc', { started: true, dismissed: false, playedMatch: true });
    expect(loadOnboardingProgress('abc')).toEqual({
      started: true,
      dismissed: false,
      playedMatch: true,
    });
  });
});
