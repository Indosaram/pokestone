import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import App from '../App';
import {
  KNOWN_TRAINER_STORAGE_KEY,
  SESSION_TOKEN_STORAGE_KEY,
  STARTER_CLASS_OPTIONS,
  UNACKED_KEY_ACCOUNT_STORAGE_KEY,
  dismissUnackedKeyWarning,
  getAuthState,
  hydrateSession,
  logoutTrainer,
  dismissQuickStartSecretKey,
  registerTrainer,
  resetAuthStore,
} from '../state/authStore';
import { leadingZeroBits, sha256Bytes, solvePowChallenge } from '../state/powSolver';
import { fetchDecks } from '../state/collectionApi';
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
    expect(footer.textContent).toContain('Unofficial Fan-Made Game · Non-Commercial');
    expect(footer.textContent).toContain(
      'Not affiliated with Nintendo, Game Freak, or The Pokémon Company',
    );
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
    expect(getAuthState().sessionExpired).toBe(true);
    expect(window.localStorage.getItem(SESSION_TOKEN_STORAGE_KEY)).toBeNull();
  });

  it('preserves session_token on transient 5xx/network errors and allows retry recovery', async () => {
    window.localStorage.setItem(SESSION_TOKEN_STORAGE_KEY, MOCK_SESSION_TOKEN);

    const outageFetch = vi
      .fn()
      .mockResolvedValueOnce(
        mockJsonResponse(503, { error: 'unavailable', message: 'Cold start' }),
      );
    const outageResult = await hydrateSession(outageFetch as unknown as typeof fetch);
    expect(outageResult).toBeNull();
    expect(getAuthState().status).toBe('error');
    // Crucial: token must NOT be deleted on 5xx
    expect(window.localStorage.getItem(SESSION_TOKEN_STORAGE_KEY)).toBe(MOCK_SESSION_TOKEN);

    const recoveryFetch = vi.fn().mockResolvedValueOnce(mockJsonResponse(200, MOCK_ACCOUNT));
    const recovered = await hydrateSession(recoveryFetch as unknown as typeof fetch);
    expect(recovered?.nickname).toBe('RedKanto');
    expect(getAuthState().status).toBe('authenticated');
  });

  it('refreshes an already-authenticated session in the background without flipping to hydrating', async () => {
    window.localStorage.setItem(SESSION_TOKEN_STORAGE_KEY, MOCK_SESSION_TOKEN);
    const initialFetch = vi.fn().mockResolvedValueOnce(mockJsonResponse(200, MOCK_ACCOUNT));
    await hydrateSession(initialFetch as unknown as typeof fetch);
    expect(getAuthState().status).toBe('authenticated');

    const observedStatuses: string[] = [];
    const slowRefreshFetch = vi.fn().mockImplementation(async () => {
      observedStatuses.push(getAuthState().status);
      return mockJsonResponse(200, { ...MOCK_ACCOUNT, gold: 250 });
    });

    const refreshed = await hydrateSession(slowRefreshFetch as unknown as typeof fetch);
    expect(observedStatuses).toEqual(['authenticated']);
    expect(refreshed?.gold).toBe(250);
    expect(getAuthState().account?.gold).toBe(250);

    // Transient 502 during background refresh must keep the trainer signed in
    const blipFetch = vi
      .fn()
      .mockResolvedValueOnce(mockJsonResponse(502, { error: 'bad_gateway' }));
    await hydrateSession(blipFetch as unknown as typeof fetch);
    expect(getAuthState().status).toBe('authenticated');
    expect(window.localStorage.getItem(SESSION_TOKEN_STORAGE_KEY)).toBe(MOCK_SESSION_TOKEN);
  });

  it('calls POST /api/auth/logout with Bearer token on logoutTrainer and syncs logout across tabs', async () => {
    window.localStorage.setItem(SESSION_TOKEN_STORAGE_KEY, MOCK_SESSION_TOKEN);
    const authFetch = vi.fn().mockResolvedValueOnce(mockJsonResponse(200, MOCK_ACCOUNT));
    await hydrateSession(authFetch as unknown as typeof fetch);

    const logoutFetch = vi.fn().mockResolvedValueOnce(new Response(null, { status: 204 }));
    logoutTrainer(logoutFetch as unknown as typeof fetch);

    expect(window.localStorage.getItem(SESSION_TOKEN_STORAGE_KEY)).toBeNull();
    expect(getAuthState().status).toBe('unauthenticated');
    expect(logoutFetch).toHaveBeenCalledWith(
      '/api/auth/logout',
      expect.objectContaining({
        method: 'POST',
        headers: expect.objectContaining({
          Authorization: `Bearer ${MOCK_SESSION_TOKEN}`,
        }),
      }),
    );

    // Multi-tab storage sync: another tab clearing the token signs out this tab immediately
    window.localStorage.setItem(SESSION_TOKEN_STORAGE_KEY, MOCK_SESSION_TOKEN);
    await hydrateSession(
      vi.fn().mockResolvedValueOnce(mockJsonResponse(200, MOCK_ACCOUNT)) as unknown as typeof fetch,
    );
    expect(getAuthState().status).toBe('authenticated');

    window.localStorage.removeItem(SESSION_TOKEN_STORAGE_KEY);
    window.dispatchEvent(
      new StorageEvent('storage', {
        key: SESSION_TOKEN_STORAGE_KEY,
        oldValue: MOCK_SESSION_TOKEN,
        newValue: null,
      }),
    );
    expect(getAuthState().status).toBe('unauthenticated');
  });

  it('triggers session expiry on mid-session 401 API responses and defaults returning trainers to Existing Trainer tab with password manager autocomplete', async () => {
    window.localStorage.setItem(SESSION_TOKEN_STORAGE_KEY, MOCK_SESSION_TOKEN);
    await hydrateSession(
      vi.fn().mockResolvedValueOnce(mockJsonResponse(200, MOCK_ACCOUNT)) as unknown as typeof fetch,
    );
    expect(window.localStorage.getItem(KNOWN_TRAINER_STORAGE_KEY)).toBe('1');

    const unauthorizedFetch = vi
      .fn()
      .mockResolvedValueOnce(
        mockJsonResponse(401, {
          error: 'unauthorized',
          message: 'Invalid or expired session token.',
        }),
      );

    await expect(
      fetchDecks(MOCK_SESSION_TOKEN, unauthorizedFetch as unknown as typeof fetch),
    ).rejects.toThrow();
    expect(getAuthState().status).toBe('unauthenticated');
    expect(getAuthState().sessionExpired).toBe(true);
    expect(window.localStorage.getItem(SESSION_TOKEN_STORAGE_KEY)).toBeNull();

    render(<AuthPage />);
    expect(screen.getByTestId('login-form')).toBeTruthy();
    const keyInput = screen.getByTestId('login-secret-key-input') as HTMLInputElement;
    expect(keyInput.getAttribute('autocomplete')).toBe('current-password');
  });

  it('warns if the page reloads before acknowledging a one-time secret key and prevents accidental beforeunload', async () => {
    const fetchMock = vi.fn().mockResolvedValueOnce(
      mockJsonResponse(201, {
        secret_key: MOCK_SECRET_KEY,
        session_token: MOCK_SESSION_TOKEN,
        expires_at: 1735286400,
        account: MOCK_ACCOUNT,
      }),
    );
    vi.stubGlobal('fetch', fetchMock);

    render(<AuthPage />);
    fireEvent.click(screen.getByTestId('onboarding-start-btn'));
    fireEvent.click(screen.getByTestId('onboarding-next-btn'));
    fireEvent.change(screen.getByTestId('nickname-input'), { target: { value: 'RedKanto' } });
    fireEvent.click(screen.getByTestId('register-submit'));

    await screen.findByTestId('issued-secret-key');
    expect(window.localStorage.getItem(UNACKED_KEY_ACCOUNT_STORAGE_KEY)).toBe(
      MOCK_ACCOUNT.public_id,
    );

    // beforeunload must call preventDefault while the one-time key is unacknowledged
    const unloadEvent = new Event('beforeunload', { cancelable: true });
    window.dispatchEvent(unloadEvent);
    expect(unloadEvent.defaultPrevented).toBe(true);

    // Simulate reload before acknowledging -> hydrateSession surfaces unackedKeyWarning
    const hydrated = await hydrateSession(
      vi.fn().mockResolvedValueOnce(mockJsonResponse(200, MOCK_ACCOUNT)) as unknown as typeof fetch,
    );
    expect(hydrated?.public_id).toBe(MOCK_ACCOUNT.public_id);
    expect(getAuthState().unackedKeyWarning).toBe(true);

    dismissUnackedKeyWarning();
    expect(getAuthState().unackedKeyWarning).toBe(false);
    expect(window.localStorage.getItem(UNACKED_KEY_ACCOUNT_STORAGE_KEY)).toBeNull();
  });

  it('shows a session-checking screen while hydrating and a retry screen on 503 instead of flashing AuthPage', async () => {
    window.localStorage.setItem(SESSION_TOKEN_STORAGE_KEY, MOCK_SESSION_TOKEN);

    let resolveMe!: (resp: Response) => void;
    const pendingMe = new Promise<Response>((resolve) => {
      resolveMe = resolve;
    });
    const fetchMock = vi.fn().mockReturnValueOnce(pendingMe);
    vi.stubGlobal('fetch', fetchMock);

    render(<App />);
    expect(screen.getByTestId('auth-hydrating')).toBeTruthy();
    expect(screen.queryByTestId('auth-page')).toBeNull();

    resolveMe(mockJsonResponse(503, { error: 'unavailable', message: 'Starting up' }));
    await screen.findByTestId('auth-hydration-error');
    expect(window.localStorage.getItem(SESSION_TOKEN_STORAGE_KEY)).toBe(MOCK_SESSION_TOKEN);
    expect(screen.getByTestId('auth-retry-btn')).toBeTruthy();
  });

  it('automatically fetches and solves SHA-256 PoW challenge on register and clears suspended sessions on 403', async () => {
    // Verify FIPS 180-4 SHA-256 test vector ("abc") bit-for-bit
    const abcHex = Array.from(sha256Bytes('abc'))
      .map((b) => b.toString(16).padStart(2, '0'))
      .join('');
    expect(abcHex).toBe('ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad');

    const directNonce = await solvePowChallenge('test-challenge', 8);
    expect(leadingZeroBits(sha256Bytes(`test-challenge:${directNonce}`))).toBeGreaterThanOrEqual(8);

    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        mockJsonResponse(400, {
          error: 'invalid_pow_challenge',
          message: 'Valid registration Proof-of-Work challenge solution is required.',
        }),
      )
      .mockResolvedValueOnce(
        mockJsonResponse(200, {
          challenge: '1900000000.8.deadbeef.sig',
          difficulty_bits: 8,
          expires_at: 1900000000,
        }),
      )
      .mockResolvedValueOnce(
        mockJsonResponse(201, {
          secret_key: MOCK_SECRET_KEY,
          session_token: MOCK_SESSION_TOKEN,
          expires_at: 1735286400,
          account: MOCK_ACCOUNT,
        }),
      );

    const result = await registerTrainer('RedKanto', 'fire', fetchMock as unknown as typeof fetch);
    expect(result?.account.nickname).toBe('RedKanto');
    expect(fetchMock).toHaveBeenCalledTimes(3);
    const retryBody = JSON.parse(String(fetchMock.mock.calls[2][1]?.body ?? '{}'));
    expect(retryBody.pow_challenge).toBe('1900000000.8.deadbeef.sig');
    expect(typeof retryBody.pow_nonce).toBe('string');
    expect(
      leadingZeroBits(sha256Bytes(`${retryBody.pow_challenge}:${retryBody.pow_nonce}`)),
    ).toBeGreaterThanOrEqual(8);

    // Suspended account (403 account_suspended) clears local session token cleanly
    window.localStorage.setItem(SESSION_TOKEN_STORAGE_KEY, MOCK_SESSION_TOKEN);
    const suspendedFetch = vi.fn().mockResolvedValueOnce(
      mockJsonResponse(403, {
        error: 'account_suspended',
        message: 'This trainer account has been suspended for fair-play violations.',
      }),
    );
    const hydrated = await hydrateSession(suspendedFetch as unknown as typeof fetch);
    expect(hydrated).toBeNull();
    expect(getAuthState().status).toBe('unauthenticated');
    expect(window.localStorage.getItem(SESSION_TOKEN_STORAGE_KEY)).toBeNull();

    // Suspended account (403 account_suspended) from authenticated API calls signs out cleanly too
    window.localStorage.setItem(SESSION_TOKEN_STORAGE_KEY, MOCK_SESSION_TOKEN);
    const hydratedOkFetch = vi.fn().mockResolvedValueOnce(
      mockJsonResponse(200, { account: MOCK_ACCOUNT }),
    );
    await hydrateSession(hydratedOkFetch as unknown as typeof fetch);
    expect(getAuthState().status).toBe('authenticated');

    const apiSuspendedFetch = vi.fn().mockResolvedValueOnce(
      mockJsonResponse(403, {
        error: 'account_suspended',
        message: 'This trainer account has been suspended for fair-play violations.',
      }),
    );
    await expect(
      fetchDecks(MOCK_SESSION_TOKEN, apiSuspendedFetch as unknown as typeof fetch),
    ).rejects.toThrow(/suspended/i);
    expect(getAuthState().status).toBe('unauthenticated');
    expect(window.localStorage.getItem(SESSION_TOKEN_STORAGE_KEY)).toBeNull();
  });

  it('supports 1-click Play Instantly quickStartTrainer without persisting secret_key in localStorage', async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        mockJsonResponse(201, {
          secret_key: MOCK_SECRET_KEY,
          session_token: MOCK_SESSION_TOKEN,
          expires_at: 1735286400,
          account: MOCK_ACCOUNT,
        }),
      )
      .mockResolvedValueOnce(mockJsonResponse(200, { opened: 8 }))
      .mockResolvedValueOnce(mockJsonResponse(201, { id: 101 }));
    vi.stubGlobal('fetch', fetchMock);

    const onEnterGame = vi.fn();
    render(<AuthPage pendingRoomCode="K7M4P2" onEnterGame={onEnterGame} />);

    expect(screen.getByTestId('onboarding-room-invite-banner').textContent).toContain('K7M4P2');
    fireEvent.click(screen.getByTestId('onboarding-quick-start-btn'));

    await waitFor(() => {
      expect(onEnterGame).toHaveBeenCalledTimes(1);
    });
    expect(getAuthState().status).toBe('authenticated');
    expect(getAuthState().pendingSecretKey).toBeNull();
    expect(getAuthState().quickStartSecretKey).toBe(MOCK_SECRET_KEY);
    expect(getAuthState().account?.welcome_packs_remaining).toBe(0);
    expect(window.localStorage.getItem(SESSION_TOKEN_STORAGE_KEY)).toBe(MOCK_SESSION_TOKEN);
    const allStorageValues = Object.keys(window.localStorage).map((k) =>
      window.localStorage.getItem(k),
    );
    expect(allStorageValues.join(' ')).not.toContain('pkst_');

    dismissQuickStartSecretKey();
    expect(getAuthState().quickStartSecretKey).toBeNull();
    expect(window.localStorage.getItem(UNACKED_KEY_ACCOUNT_STORAGE_KEY)).toBeNull();
  });
});
