import { useSyncExternalStore } from 'react';
import { assetManifest, type HeroClass, type HeroManifestEntry } from '../assets/manifest';
import { serverText, t } from '../i18n';
import { solvePowChallenge } from './powSolver';

export type StarterClassSlug =
  | 'esper'
  | 'steel_rock'
  | 'fire'
  | 'electric'
  | 'fairy'
  | 'dark_poison'
  | 'water'
  | 'ghost'
  | 'grass';

export interface StarterClassOption {
  slug: StarterClassSlug;
  heroClass: HeroClass;
  displayLabel: string;
  hero: HeroManifestEntry;
  emblemTone: {
    sealBg: string;
    sealRing: string;
    badgeText: string;
  };
}

export interface AccountSummary {
  id: number;
  public_id: string;
  nickname: string;
  starter_class: StarterClassSlug;
  gold: number;
  dust?: number;
  welcome_packs_remaining: number;
  pity_counter: number;
  ranked_rp?: number;
  ranked_wins?: number;
  ranked_losses?: number;
  equipped_title?: string;
  equipped_card_back?: string;
  equipped_partner_dex_id?: number;
  equipped_partner_shiny?: boolean;
  claimable_quests_count?: number;
  created_at: number;
}

export interface RegisterResponse {
  secret_key: string;
  session_token: string;
  expires_at: number;
  account: AccountSummary;
}

export interface LoginResponse {
  session_token: string;
  expires_at: number;
  account: AccountSummary;
}

interface ApiErrorBody {
  error?: string;
  message?: string;
}

export type AuthStatus = 'idle' | 'hydrating' | 'authenticated' | 'unauthenticated' | 'error';

export interface AuthState {
  status: AuthStatus;
  sessionToken: string | null;
  expiresAt: number | null;
  account: AccountSummary | null;
  /**
   * Held strictly in-memory right after registration and wiped permanently
   * once the trainer acknowledges saving it (or logs out). Never persisted.
   */
  pendingSecretKey: string | null;
  /**
   * Held strictly in-memory right after 1-click Quick Start so the player can
   * enter the Hall immediately and optionally copy their one-time key from a
   * non-blocking banner. Never persisted.
   */
  quickStartSecretKey: string | null;
  /**
   * True when a newly registered trainer refreshed/closed the tab before
   * acknowledging their one-time secret key. Never contains the secret key.
   */
  unackedKeyWarning: boolean;
  /**
   * True when an active or stored session was rejected by the server (401 / WS invalid_session).
   */
  sessionExpired: boolean;
  isSubmitting: boolean;
  error: string | null;
}

export const SESSION_TOKEN_STORAGE_KEY = 'pokestone.session_token';
export const KNOWN_TRAINER_STORAGE_KEY = 'pokestone.has_trainer';
export const UNACKED_KEY_ACCOUNT_STORAGE_KEY = 'pokestone.unacked_key_account';

const HERO_CLASS_META: Record<
  HeroClass,
  { slug: StarterClassSlug; displayLabel: string; emblemTone: StarterClassOption['emblemTone'] }
> = {
  Esper: {
    slug: 'esper',
    displayLabel: t('Esper'),
    emblemTone: { sealBg: '#6c3f7a', sealRing: '#c49bd3', badgeText: '#4a2356' },
  },
  SteelRock: {
    slug: 'steel_rock',
    displayLabel: t('Steel-Rock'),
    emblemTone: { sealBg: '#5c6670', sealRing: '#b8c3cd', badgeText: '#38414a' },
  },
  Fire: {
    slug: 'fire',
    displayLabel: t('Fire'),
    emblemTone: { sealBg: '#a63a1e', sealRing: '#e59a62', badgeText: '#7a2510' },
  },
  Electric: {
    slug: 'electric',
    displayLabel: t('Electric'),
    emblemTone: { sealBg: '#b58416', sealRing: '#edd277', badgeText: '#6e4e08' },
  },
  Fairy: {
    slug: 'fairy',
    displayLabel: t('Fairy'),
    emblemTone: { sealBg: '#a8557c', sealRing: '#e3b0c9', badgeText: '#753152' },
  },
  DarkPoison: {
    slug: 'dark_poison',
    displayLabel: t('Dark-Poison'),
    emblemTone: { sealBg: '#463759', sealRing: '#a292b8', badgeText: '#2f233e' },
  },
  Water: {
    slug: 'water',
    displayLabel: t('Water'),
    emblemTone: { sealBg: '#285f8c', sealRing: '#89bce0', badgeText: '#1a4263' },
  },
  Ghost: {
    slug: 'ghost',
    displayLabel: t('Ghost'),
    emblemTone: { sealBg: '#4d3a72', sealRing: '#ad9ad1', badgeText: '#332450' },
  },
  Grass: {
    slug: 'grass',
    displayLabel: t('Grass'),
    emblemTone: { sealBg: '#346e3b', sealRing: '#92c997', badgeText: '#204d26' },
  },
};

export const STARTER_CLASS_OPTIONS: StarterClassOption[] = assetManifest.heroes.map((hero) => {
  const meta = HERO_CLASS_META[hero.heroClass];
  return {
    slug: meta.slug,
    heroClass: hero.heroClass,
    displayLabel: meta.displayLabel,
    hero,
    emblemTone: meta.emblemTone,
  };
});

export function getStarterClassOption(slug: string): StarterClassOption | undefined {
  return STARTER_CLASS_OPTIONS.find((opt) => opt.slug === slug);
}

export function getApiBase(): string {
  const configured =
    typeof import.meta !== 'undefined' && import.meta.env?.VITE_API_BASE
      ? String(import.meta.env.VITE_API_BASE).trim()
      : '';
  return configured.replace(/\/+$/, '');
}

function buildApiUrl(path: string): string {
  const base = getApiBase();
  return base ? `${base}${path}` : path;
}

/**
 * Lightweight background wake-up ping for split static-host + sleeping-backend
 * deployments (e.g., Cloudflare Pages + Render Free). Resolves `true` once healthy.
 */
export async function warmUpServer(fetchImpl: typeof fetch = fetch): Promise<boolean> {
  const base = getApiBase();
  if (!base) return true;
  try {
    const res = await fetchImpl(`${base}/health`, {
      method: 'GET',
      headers: { Accept: 'application/json' },
    });
    return res.ok;
  } catch {
    return false;
  }
}

function readStoredSessionToken(): string | null {
  try {
    if (typeof window === 'undefined' || !window.localStorage) return null;
    const token = window.localStorage.getItem(SESSION_TOKEN_STORAGE_KEY);
    return token && token.trim().length > 0 ? token.trim() : null;
  } catch {
    return null;
  }
}

export function hasStoredSessionToken(): boolean {
  return readStoredSessionToken() !== null;
}

function writeStoredSessionToken(token: string | null): void {
  try {
    if (typeof window === 'undefined' || !window.localStorage) return;
    if (token) {
      window.localStorage.setItem(SESSION_TOKEN_STORAGE_KEY, token);
    } else {
      window.localStorage.removeItem(SESSION_TOKEN_STORAGE_KEY);
    }
  } catch {
    // Ignore storage failures in restricted browser environments.
  }
}

export function hasKnownTrainer(): boolean {
  try {
    if (typeof window === 'undefined' || !window.localStorage) return false;
    return window.localStorage.getItem(KNOWN_TRAINER_STORAGE_KEY) === '1';
  } catch {
    return false;
  }
}

function markKnownTrainer(): void {
  try {
    if (typeof window === 'undefined' || !window.localStorage) return;
    window.localStorage.setItem(KNOWN_TRAINER_STORAGE_KEY, '1');
  } catch {
    // Ignore storage failures in restricted browser environments.
  }
}

function readUnackedKeyAccount(): string | null {
  try {
    if (typeof window === 'undefined' || !window.localStorage) return null;
    const publicId = window.localStorage.getItem(UNACKED_KEY_ACCOUNT_STORAGE_KEY);
    return publicId && publicId.trim().length > 0 ? publicId.trim() : null;
  } catch {
    return null;
  }
}

function writeUnackedKeyAccount(publicId: string | null): void {
  try {
    if (typeof window === 'undefined' || !window.localStorage) return;
    if (publicId) {
      window.localStorage.setItem(UNACKED_KEY_ACCOUNT_STORAGE_KEY, publicId);
    } else {
      window.localStorage.removeItem(UNACKED_KEY_ACCOUNT_STORAGE_KEY);
    }
  } catch {
    // Ignore storage failures in restricted browser environments.
  }
}

async function parseErrorMessage(response: Response, fallback: string): Promise<string> {
  try {
    const body = (await response.json()) as ApiErrorBody;
    if (body && typeof body.message === 'string' && body.message.trim().length > 0) {
      return serverText(body.message.trim());
    }
  } catch {
    // Fall through to status-based fallback message.
  }
  if (response.status === 401) {
    return t('Invalid secret key. Double-check the exact pkst_ key issued at registration.');
  }
  if (response.status === 429) {
    return t('Too many authentication attempts. Please wait a moment and try again.');
  }
  return fallback;
}

function createInitialState(): AuthState {
  return {
    status: 'idle',
    sessionToken: null,
    expiresAt: null,
    account: null,
    pendingSecretKey: null,
    quickStartSecretKey: null,
    unackedKeyWarning: false,
    sessionExpired: false,
    isSubmitting: false,
    error: null,
  };
}

let state: AuthState = createInitialState();
const listeners = new Set<() => void>();

function emit(): void {
  for (const listener of listeners) {
    listener();
  }
}

function setState(patch: Partial<AuthState>): void {
  state = { ...state, ...patch };
  emit();
}

export function getAuthState(): AuthState {
  return state;
}

export function subscribeAuthStore(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function clearAuthError(): void {
  if (state.error !== null) {
    setState({ error: null });
  }
}

export function handleSessionExpired(reason?: string): void {
  writeStoredSessionToken(null);
  writeUnackedKeyAccount(null);
  markKnownTrainer();
  setState({
    status: 'unauthenticated',
    sessionToken: null,
    expiresAt: null,
    account: null,
    pendingSecretKey: null,
    quickStartSecretKey: null,
    unackedKeyWarning: false,
    sessionExpired: true,
    isSubmitting: false,
    error:
      reason ??
      t('Your session has expired. Please sign in again with your secret key.'),
  });
}

export async function hydrateSession(fetchImpl: typeof fetch = fetch): Promise<AccountSummary | null> {
  const token = readStoredSessionToken();
  if (!token) {
    setState({
      status: 'unauthenticated',
      sessionToken: null,
      expiresAt: null,
      account: null,
      pendingSecretKey: null,
      unackedKeyWarning: false,
    });
    return null;
  }

  const isBackgroundRefresh =
    state.status === 'authenticated' &&
    state.account !== null &&
    state.sessionToken === token &&
    !state.pendingSecretKey;

  if (!isBackgroundRefresh) {
    setState({ status: 'hydrating', sessionToken: token, error: null });
  }

  try {
    const response = await fetchImpl(buildApiUrl('/api/auth/me'), {
      method: 'GET',
      headers: {
        Authorization: `Bearer ${token}`,
        Accept: 'application/json',
      },
    });

    if (response.status === 401) {
      const message = await parseErrorMessage(
        response,
        t('Your session has expired. Please sign in again with your secret key.'),
      );
      handleSessionExpired(message);
      return null;
    }

    let parsed403Body: ApiErrorBody | null = null;
    if (response.status === 403) {
      try {
        parsed403Body = (await response.json()) as ApiErrorBody;
      } catch {
        parsed403Body = null;
      }
      if (parsed403Body?.error === 'account_suspended') {
        const message =
          typeof parsed403Body.message === 'string' && parsed403Body.message.trim().length > 0
            ? serverText(parsed403Body.message.trim())
            : serverText('This trainer account has been suspended for fair-play violations.');
        handleAccountSuspended(message);
        return null;
      }
    }

    if (!response.ok) {
      // Transient server error (5xx / 429): NEVER delete the stored session token.
      if (isBackgroundRefresh) {
        return null;
      }
      const fallback = t('Unable to reach the Pokestone League server. Please try again.');
      const message =
        response.status === 403
          ? typeof parsed403Body?.message === 'string' && parsed403Body.message.trim().length > 0
            ? serverText(parsed403Body.message.trim())
            : fallback
          : await parseErrorMessage(response, fallback);
      setState({
        status: 'error',
        sessionToken: token,
        expiresAt: null,
        account: null,
        pendingSecretKey: null,
        unackedKeyWarning: false,
        error: message,
      });
      return null;
    }

    const account = (await response.json()) as AccountSummary;
    markKnownTrainer();
    const unackedPublicId = readUnackedKeyAccount();
    const unackedKeyWarning =
      unackedPublicId !== null && unackedPublicId === account.public_id;
    setState({
      status: 'authenticated',
      sessionToken: token,
      account,
      pendingSecretKey: null,
      unackedKeyWarning,
      sessionExpired: false,
      error: null,
    });
    return account;
  } catch {
    // Transient network error: preserve the stored session token so retry works.
    if (isBackgroundRefresh) {
      return null;
    }
    setState({
      status: 'error',
      sessionToken: token,
      expiresAt: null,
      account: null,
      pendingSecretKey: null,
      unackedKeyWarning: false,
      error: t('Unable to reach the Pokestone League server. Please try again.'),
    });
    return null;
  }
}

export function handleAccountSuspended(message?: string): void {
  writeStoredSessionToken(null);
  writeUnackedKeyAccount(null);
  setState({
    status: 'unauthenticated',
    sessionToken: null,
    expiresAt: null,
    account: null,
    pendingSecretKey: null,
    quickStartSecretKey: null,
    unackedKeyWarning: false,
    sessionExpired: false,
    isSubmitting: false,
    error:
      message && message.trim().length > 0
        ? message
        : serverText('This trainer account has been suspended for fair-play violations.'),
  });
}

function generateQuickStartNickname(): string {
  const num = Math.floor(1000 + Math.random() * 9000);
  return `Trainer${num}`;
}

/**
 * 1-click zero-friction onboarding: registers a trainer with a generated nickname,
 * opens all 8 free Welcome Packs, builds a legal 30-card starter deck, and enters the Hall
 * immediately while keeping the one-time secret key strictly in-memory for optional saving.
 */
export async function quickStartTrainer(
  starterClass: StarterClassSlug = 'fire',
  fetchImpl: typeof fetch = fetch,
): Promise<RegisterResponse | null> {
  if (state.isSubmitting) {
    return null;
  }
  const nickname = generateQuickStartNickname();
  setState({ isSubmitting: true, error: null });

  try {
    let response = await fetchImpl(buildApiUrl('/api/auth/register'), {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        Accept: 'application/json',
      },
      body: JSON.stringify({
        nickname,
        starter_class: starterClass,
      }),
    });

    if (!response.ok) {
      let errBody: ApiErrorBody | null = null;
      try {
        errBody = (await response.json()) as ApiErrorBody;
      } catch {
        errBody = null;
      }

      if (response.status === 400 && errBody?.error === 'invalid_pow_challenge') {
        const chResp = await fetchImpl(buildApiUrl('/api/auth/challenge'), {
          method: 'GET',
          headers: { Accept: 'application/json' },
        });
        if (!chResp.ok) {
          const chMsg = await parseErrorMessage(
            chResp,
            t('Could not obtain registration security challenge. Please try again.'),
          );
          setState({ isSubmitting: false, error: chMsg });
          return null;
        }
        const chData = (await chResp.json()) as {
          challenge?: string;
          difficulty_bits?: number;
        };
        if (typeof chData.challenge === 'string' && typeof chData.difficulty_bits === 'number') {
          let powNonce: string;
          try {
            powNonce = await solvePowChallenge(chData.challenge, chData.difficulty_bits);
          } catch (powErr) {
            setState({
              isSubmitting: false,
              error:
                powErr instanceof Error
                  ? powErr.message
                  : t('Could not complete registration verification. Please try again.'),
            });
            return null;
          }
          response = await fetchImpl(buildApiUrl('/api/auth/register'), {
            method: 'POST',
            headers: {
              'Content-Type': 'application/json',
              Accept: 'application/json',
            },
            body: JSON.stringify({
              nickname,
              starter_class: starterClass,
              pow_challenge: chData.challenge,
              pow_nonce: powNonce,
            }),
          });
        }
      }

      if (!response.ok) {
        const message = await parseErrorMessage(
          response,
          t('Could not create trainer account. Please check your details and try again.'),
        );
        setState({ isSubmitting: false, error: message });
        return null;
      }
    }

    const data = (await response.json()) as RegisterResponse;
    // Security invariant: persist ONLY session_token, NEVER the raw secret_key.
    writeStoredSessionToken(data.session_token);
    writeUnackedKeyAccount(data.account.public_id);
    markKnownTrainer();

    let updatedAccount = data.account;
    try {
      const bulkRes = await fetchImpl(buildApiUrl('/api/gacha/open-bulk'), {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
          Accept: 'application/json',
          Authorization: `Bearer ${data.session_token}`,
        },
        body: JSON.stringify({
          pack_type: 'welcome',
          count: Math.max(1, data.account.welcome_packs_remaining || 8),
          idempotency_key: `qs-welcome-${data.account.public_id}`,
        }),
      });
      if (bulkRes.ok) {
        updatedAccount = { ...updatedAccount, welcome_packs_remaining: 0 };
        await fetchImpl(buildApiUrl('/api/decks/auto-starter'), {
          method: 'POST',
          headers: {
            'Content-Type': 'application/json',
            Accept: 'application/json',
            Authorization: `Bearer ${data.session_token}`,
          },
          body: JSON.stringify({ hero_class: starterClass }),
        });
      }
    } catch {
      // Best-effort auto-prep; player can still open packs & build deck manually in Hall.
    }

    setState({
      status: 'authenticated',
      sessionToken: data.session_token,
      expiresAt: data.expires_at,
      account: updatedAccount,
      pendingSecretKey: null,
      quickStartSecretKey: data.secret_key,
      unackedKeyWarning: false,
      sessionExpired: false,
      isSubmitting: false,
      error: null,
    });
    return { ...data, account: updatedAccount };
  } catch {
    setState({
      isSubmitting: false,
      error: t('Could not reach the Pokestone League server. Please check your connection.'),
    });
    return null;
  }
}

export function dismissQuickStartSecretKey(): void {
  writeUnackedKeyAccount(null);
  if (state.quickStartSecretKey !== null || state.unackedKeyWarning) {
    setState({ quickStartSecretKey: null, unackedKeyWarning: false });
  }
}

export async function registerTrainer(
  nickname: string,
  starterClass: StarterClassSlug,
  fetchImpl: typeof fetch = fetch,
): Promise<RegisterResponse | null> {
  if (state.isSubmitting) {
    return null;
  }
  const trimmedNickname = nickname.trim();
  if (trimmedNickname.length < 2 || trimmedNickname.length > 24) {
    setState({
      error: t('Trainer nickname must be between 2 and 24 characters.'),
    });
    return null;
  }

  setState({ isSubmitting: true, error: null });

  try {
    let response = await fetchImpl(buildApiUrl('/api/auth/register'), {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        Accept: 'application/json',
      },
      body: JSON.stringify({
        nickname: trimmedNickname,
        starter_class: starterClass,
      }),
    });

    if (!response.ok) {
      let errBody: ApiErrorBody | null = null;
      try {
        errBody = (await response.json()) as ApiErrorBody;
      } catch {
        errBody = null;
      }

      if (response.status === 400 && errBody?.error === 'invalid_pow_challenge') {
        const chResp = await fetchImpl(buildApiUrl('/api/auth/challenge'), {
          method: 'GET',
          headers: { Accept: 'application/json' },
        });
        if (!chResp.ok) {
          const chMsg = await parseErrorMessage(
            chResp,
            t('Could not obtain registration security challenge. Please try again.'),
          );
          setState({ isSubmitting: false, error: chMsg });
          return null;
        }
        const chData = (await chResp.json()) as {
          challenge?: string;
          difficulty_bits?: number;
        };
        if (typeof chData.challenge === 'string' && typeof chData.difficulty_bits === 'number') {
          let powNonce: string;
          try {
            powNonce = await solvePowChallenge(chData.challenge, chData.difficulty_bits);
          } catch (powErr) {
            setState({
              isSubmitting: false,
              error:
                powErr instanceof Error
                  ? powErr.message
                  : t('Could not complete registration verification. Please try again.'),
            });
            return null;
          }
          response = await fetchImpl(buildApiUrl('/api/auth/register'), {
            method: 'POST',
            headers: {
              'Content-Type': 'application/json',
              Accept: 'application/json',
            },
            body: JSON.stringify({
              nickname: trimmedNickname,
              starter_class: starterClass,
              pow_challenge: chData.challenge,
              pow_nonce: powNonce,
            }),
          });
          if (!response.ok) {
            const retryMsg = await parseErrorMessage(
              response,
              t('Could not create trainer account. Please check your details and try again.'),
            );
            setState({ isSubmitting: false, error: retryMsg });
            return null;
          }
        }
      }

      if (!response.ok) {
        const message =
          errBody && typeof errBody.message === 'string' && errBody.message.trim().length > 0
            ? serverText(errBody.message.trim())
            : response.status === 429
              ? t('Too many authentication attempts. Please wait a moment and try again.')
              : t('Could not create trainer account. Please check your details and try again.');
        setState({ isSubmitting: false, error: message });
        return null;
      }
    }

    const data = (await response.json()) as RegisterResponse;
    // Security invariant: persist ONLY session_token, NEVER the raw secret_key.
    writeStoredSessionToken(data.session_token);
    writeUnackedKeyAccount(data.account.public_id);
    markKnownTrainer();
    setState({
      status: 'authenticated',
      sessionToken: data.session_token,
      expiresAt: data.expires_at,
      account: data.account,
      pendingSecretKey: data.secret_key,
      quickStartSecretKey: null,
      unackedKeyWarning: false,
      sessionExpired: false,
      isSubmitting: false,
      error: null,
    });
    return data;
  } catch {
    setState({
      isSubmitting: false,
      error: t('Could not reach the Pokestone League server. Please check your connection.'),
    });
    return null;
  }
}

export async function loginWithSecretKey(
  rawSecretKey: string,
  fetchImpl: typeof fetch = fetch,
): Promise<LoginResponse | null> {
  if (state.isSubmitting) {
    return null;
  }
  const secretKey = rawSecretKey.trim();
  if (!secretKey) {
    setState({
      error: t('Paste your pkst_ secret key to unlock your Trainer Hall.'),
    });
    return null;
  }

  setState({ isSubmitting: true, error: null });

  try {
    const response = await fetchImpl(buildApiUrl('/api/auth/login'), {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        Accept: 'application/json',
      },
      body: JSON.stringify({
        secret_key: secretKey,
      }),
    });

    if (!response.ok) {
      const message = await parseErrorMessage(
        response,
        t('Invalid secret key. Please verify your pkst_ key and try again.'),
      );
      setState({ isSubmitting: false, error: message });
      return null;
    }

    const data = (await response.json()) as LoginResponse;
    // Security invariant: persist ONLY session_token, NEVER the raw secret_key.
    writeStoredSessionToken(data.session_token);
    writeUnackedKeyAccount(null);
    markKnownTrainer();
    setState({
      status: 'authenticated',
      sessionToken: data.session_token,
      expiresAt: data.expires_at,
      account: data.account,
      pendingSecretKey: null,
      quickStartSecretKey: null,
      unackedKeyWarning: false,
      sessionExpired: false,
      isSubmitting: false,
      error: null,
    });
    return data;
  } catch {
    setState({
      isSubmitting: false,
      error: t('Could not reach the Pokestone League server. Please check your connection.'),
    });
    return null;
  }
}

export function acknowledgeSecretKey(): void {
  writeUnackedKeyAccount(null);
  if (state.pendingSecretKey !== null || state.unackedKeyWarning) {
    setState({ pendingSecretKey: null, unackedKeyWarning: false });
  }
}

export function dismissUnackedKeyWarning(): void {
  writeUnackedKeyAccount(null);
  if (state.unackedKeyWarning) {
    setState({ unackedKeyWarning: false });
  }
}

export function resolveAccountPartner(
  account: AccountSummary | null | undefined,
): { dexId: number; shiny: boolean } {
  if (!account) {
    return { dexId: 25, shiny: false };
  }
  const stored = account.equipped_partner_dex_id;
  if (typeof stored === 'number' && stored > 0) {
    return { dexId: stored, shiny: Boolean(account.equipped_partner_shiny) };
  }
  const starter = getStarterClassOption(account.starter_class);
  return {
    dexId: starter?.hero.dexId ?? 25,
    shiny: Boolean(account.equipped_partner_shiny),
  };
}

export function syncAccountEconomy(
  patch: Partial<
    Pick<
      AccountSummary,
      | 'gold'
      | 'dust'
      | 'welcome_packs_remaining'
      | 'pity_counter'
      | 'ranked_rp'
      | 'ranked_wins'
      | 'ranked_losses'
      | 'equipped_title'
      | 'equipped_card_back'
      | 'equipped_partner_dex_id'
      | 'equipped_partner_shiny'
      | 'claimable_quests_count'
    >
  >,
): void {
  if (!state.account) return;
  setState({
    account: {
      ...state.account,
      ...patch,
    },
  });
}

export function logoutTrainer(fetchImpl?: typeof fetch): void {
  const tokenToRevoke = state.sessionToken ?? readStoredSessionToken();
  writeStoredSessionToken(null);
  writeUnackedKeyAccount(null);
  setState({
    status: 'unauthenticated',
    sessionToken: null,
    expiresAt: null,
    account: null,
    pendingSecretKey: null,
    quickStartSecretKey: null,
    unackedKeyWarning: false,
    sessionExpired: false,
    isSubmitting: false,
    error: null,
  });

  const resolvedFetch = fetchImpl ?? (typeof fetch === 'function' ? fetch : null);
  if (tokenToRevoke && resolvedFetch) {
    void Promise.resolve(
      resolvedFetch(buildApiUrl('/api/auth/logout'), {
        method: 'POST',
        headers: {
          Authorization: `Bearer ${tokenToRevoke}`,
        },
        keepalive: true,
      }),
    ).catch(() => {
      // Best-effort server revocation; local session is already cleared.
    });
  }
}

export function resetAuthStore(): void {
  writeStoredSessionToken(null);
  writeUnackedKeyAccount(null);
  state = createInitialState();
  emit();
}

// Synchronize logout and account switches across open browser tabs.
if (typeof window !== 'undefined' && typeof window.addEventListener === 'function') {
  window.addEventListener('storage', (event: StorageEvent) => {
    if (event.key !== null && event.key !== SESSION_TOKEN_STORAGE_KEY) return;
    const nextToken = readStoredSessionToken();
    if (!nextToken) {
      writeUnackedKeyAccount(null);
      setState({
        status: 'unauthenticated',
        sessionToken: null,
        expiresAt: null,
        account: null,
        pendingSecretKey: null,
        quickStartSecretKey: null,
        unackedKeyWarning: false,
        sessionExpired: false,
        isSubmitting: false,
        error: null,
      });
    } else if (nextToken !== state.sessionToken) {
      void hydrateSession();
    }
  });
}

export function useAuthStore(): AuthState {
  return useSyncExternalStore(subscribeAuthStore, getAuthState, getAuthState);
}
