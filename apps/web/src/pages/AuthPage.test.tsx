import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  SESSION_TOKEN_STORAGE_KEY,
  STARTER_CLASS_OPTIONS,
  getAuthState,
  hydrateSession,
  resetAuthStore,
} from '../state/authStore';
import { AuthPage } from './AuthPage';

const MOCK_SECRET_KEY =
  'pkst_a1b2c3d4e5f6_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef';
const MOCK_SESSION_TOKEN =
  'pksess_fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210';

const MOCK_ACCOUNT = {
  id: 7,
  public_id: 'a1b2c3d4e5f6',
  nickname: 'RedKanto',
  starter_class: 'fire' as const,
  gold: 0,
  welcome_packs_remaining: 8,
  pity_counter: 0,
  created_at: 1735200000,
};

function mockJsonResponse(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

describe('AuthPage & authStore', () => {
  beforeEach(() => {
    resetAuthStore();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('walks through Welcome and Trainer selection steps with all 9 starter Pokemon classes, attribution footer, and zero Forgot Key UI', () => {
    render(<AuthPage />);

    // Step 1: Welcome
    expect(screen.getByTestId('onboarding-welcome')).toBeTruthy();
    fireEvent.click(screen.getByTestId('onboarding-start-btn'));

    // Step 2: Trainer select
    expect(screen.getByTestId('onboarding-stepper').getAttribute('data-step')).toBe('starter');
    expect(STARTER_CLASS_OPTIONS).toHaveLength(9);
    for (const option of STARTER_CLASS_OPTIONS) {
      const tile = screen.getByTestId(`starter-class-${option.slug}`);
      expect(tile).toBeTruthy();
      const img = tile.querySelector('img');
      expect(img?.getAttribute('src')).toBe(option.hero.trainerPortrait);
    }

    // Selecting Fire updates the starter spotlight to Red & Charizard and updates the Hero Power preview tooltip
    fireEvent.click(screen.getByTestId('starter-class-fire'));
    expect(screen.getByTestId('selected-starter-title').textContent).toContain('Red & Charizard');
    expect(screen.getByTestId('selected-starter-hero-power-coin')).toBeTruthy();
    const powerTooltip = screen.getByTestId('selected-starter-hero-power-coin-tooltip');
    expect(powerTooltip.textContent).toContain('Ember Shot');
    expect(powerTooltip.textContent).toContain('Deal 2 Fire damage to the enemy hero.');

    // Step 3: Next -> Nickname preserves starter selection, Back returns cleanly
    fireEvent.click(screen.getByTestId('onboarding-next-btn'));
    expect(screen.getByTestId('onboarding-stepper').getAttribute('data-step')).toBe('nickname');
    expect(screen.getByTestId('selected-starter-summary').textContent).toContain('Red & Charizard');
    fireEvent.change(screen.getByTestId('nickname-input'), { target: { value: 'RedKanto' } });

    fireEvent.click(screen.getByTestId('onboarding-back-btn'));
    expect(screen.getByTestId('onboarding-stepper').getAttribute('data-step')).toBe('starter');
    expect(screen.getByTestId('starter-class-fire').getAttribute('aria-pressed')).toBe('true');

    fireEvent.click(screen.getByTestId('onboarding-next-btn'));
    expect((screen.getByTestId('nickname-input') as HTMLInputElement).value).toBe('RedKanto');

    // Non-commercial disclaimer & open asset attribution footer
    const footer = screen.getByTestId('auth-disclaimer-footer');
    expect(footer.textContent).toContain('Non-Commercial Fan-Game');
    expect(footer.textContent).toContain('Pokemon-3D-api/assets');
    expect(footer.textContent).toContain('PokeAPI/sprites');

    // Strict ban: zero Forgot Key / recovery links on both tabs
    expect(screen.queryByText(/forgot key/i)).toBeNull();
    fireEvent.click(screen.getByTestId('tab-existing-trainer'));
    expect(screen.queryByText(/forgot key/i)).toBeNull();
  });

  it('registers a new trainer, displays secret key once with mandatory acknowledgment, and stores only session_token', async () => {
    const fetchMock = vi.fn().mockResolvedValueOnce(
      mockJsonResponse(201, {
        secret_key: MOCK_SECRET_KEY,
        session_token: MOCK_SESSION_TOKEN,
        expires_at: 1735286400,
        account: MOCK_ACCOUNT,
      }),
    );
    vi.stubGlobal('fetch', fetchMock);

    const writeTextMock = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', {
      value: { writeText: writeTextMock },
      configurable: true,
    });

    const onEnterGame = vi.fn();
    render(<AuthPage onEnterGame={onEnterGame} />);

    fireEvent.click(screen.getByTestId('onboarding-start-btn'));
    fireEvent.click(screen.getByTestId('starter-class-fire'));
    fireEvent.click(screen.getByTestId('onboarding-next-btn'));
    fireEvent.change(screen.getByTestId('nickname-input'), {
      target: { value: 'RedKanto' },
    });
    fireEvent.click(screen.getByTestId('register-submit'));

    // One-time secret key panel appears
    const issuedKeyEl = await screen.findByTestId('issued-secret-key');
    expect(issuedKeyEl.textContent).toBe(MOCK_SECRET_KEY);

    // Verify POST /api/auth/register request payload
    expect(fetchMock).toHaveBeenCalledWith(
      '/api/auth/register',
      expect.objectContaining({
        method: 'POST',
        body: JSON.stringify({ nickname: 'RedKanto', starter_class: 'fire' }),
      }),
    );

    // Security invariant: ONLY session_token stored in localStorage, NEVER secret key
    expect(window.localStorage.getItem(SESSION_TOKEN_STORAGE_KEY)).toBe(MOCK_SESSION_TOKEN);
    const allStorageValues = Object.keys(window.localStorage).map((k) =>
      window.localStorage.getItem(k),
    );
    expect(allStorageValues.join(' ')).not.toContain('pkst_');
    expect(window.location.search).not.toContain('pkst_');

    // Copy button copies exact key
    fireEvent.click(screen.getByTestId('copy-secret-key'));
    await waitFor(() => {
      expect(writeTextMock).toHaveBeenCalledWith(MOCK_SECRET_KEY);
    });
    expect(screen.getByTestId('copy-secret-key').textContent).toContain('Copied!');

    // Continue button is strictly disabled until checkbox is ticked
    const continueBtn = screen.getByTestId('continue-after-key') as HTMLButtonElement;
    expect(continueBtn.disabled).toBe(true);

    const checkbox = screen.getByLabelText(
      'I saved my key — lost keys cannot be recovered',
    ) as HTMLInputElement;
    fireEvent.click(checkbox);
    expect(continueBtn.disabled).toBe(false);

    // Continuing wipes raw secret key from memory permanently
    fireEvent.click(continueBtn);
    expect(getAuthState().pendingSecretKey).toBeNull();
    expect(onEnterGame).toHaveBeenCalledTimes(1);
  });

  it('logs in an existing trainer with secret key and shows inline error on 401 invalid key', async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        mockJsonResponse(401, {
          error: 'unauthorized',
          message: 'Invalid secret key.',
        }),
      )
      .mockResolvedValueOnce(
        mockJsonResponse(200, {
          session_token: MOCK_SESSION_TOKEN,
          expires_at: 1735286400,
          account: MOCK_ACCOUNT,
        }),
      );
    vi.stubGlobal('fetch', fetchMock);

    const onEnterGame = vi.fn();
    render(<AuthPage initialTab="login" onEnterGame={onEnterGame} />);

    // Invalid key attempt -> 401 inline feedback, no crash
    fireEvent.change(screen.getByTestId('login-secret-key-input'), {
      target: { value: 'pkst_invalid_key' },
    });
    fireEvent.click(screen.getByTestId('login-submit'));

    const errorBanner = await screen.findByTestId('auth-error');
    expect(errorBanner.textContent).toContain('Invalid secret key.');
    expect(window.localStorage.getItem(SESSION_TOKEN_STORAGE_KEY)).toBeNull();
    expect(onEnterGame).not.toHaveBeenCalled();

    // Valid key attempt -> 200 success, stores only session_token
    fireEvent.change(screen.getByTestId('login-secret-key-input'), {
      target: { value: MOCK_SECRET_KEY },
    });
    fireEvent.click(screen.getByTestId('login-submit'));

    await waitFor(() => {
      expect(onEnterGame).toHaveBeenCalledTimes(1);
    });
    expect(window.localStorage.getItem(SESSION_TOKEN_STORAGE_KEY)).toBe(MOCK_SESSION_TOKEN);
    expect(getAuthState().account?.nickname).toBe('RedKanto');
    expect(getAuthState().pendingSecretKey).toBeNull();
    expect(window.location.search).not.toContain('pkst_');
  });

  it('hydrates valid session via /api/auth/me and clears expired/invalid session tokens', async () => {
    window.localStorage.setItem(SESSION_TOKEN_STORAGE_KEY, MOCK_SESSION_TOKEN);
    const validFetch = vi.fn().mockResolvedValueOnce(mockJsonResponse(200, MOCK_ACCOUNT));

    const hydrated = await hydrateSession(validFetch as unknown as typeof fetch);
    expect(hydrated?.nickname).toBe('RedKanto');
    expect(getAuthState().status).toBe('authenticated');
    expect(validFetch).toHaveBeenCalledWith(
      '/api/auth/me',
      expect.objectContaining({
        headers: expect.objectContaining({
          Authorization: `Bearer ${MOCK_SESSION_TOKEN}`,
        }),
      }),
    );

    const expiredFetch = vi
      .fn()
      .mockResolvedValueOnce(
        mockJsonResponse(401, { error: 'unauthorized', message: 'Expired' }),
      );
    const expiredResult = await hydrateSession(expiredFetch as unknown as typeof fetch);
    expect(expiredResult).toBeNull();
    expect(getAuthState().status).toBe('unauthenticated');
    expect(window.localStorage.getItem(SESSION_TOKEN_STORAGE_KEY)).toBeNull();
  });
});
