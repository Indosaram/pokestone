import { useState, type FormEvent } from 'react';
import { assetManifest } from '../assets/manifest';
import {
  STARTER_CLASS_OPTIONS,
  acknowledgeSecretKey,
  clearAuthError,
  getStarterClassOption,
  loginWithSecretKey,
  registerTrainer,
  useAuthStore,
  type StarterClassSlug,
} from '../state/authStore';

export type AuthTab = 'register' | 'login';

export interface AuthPageProps {
  initialTab?: AuthTab;
  onEnterGame?: () => void;
}

function LeagueCrestSvg() {
  return (
    <svg
      viewBox="0 0 44 44"
      className="h-9 w-9 shrink-0"
      aria-hidden="true"
      focusable="false"
    >
      <defs>
        <linearGradient id="pkst-crest-gold" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stopColor="#fae08c" />
          <stop offset="50%" stopColor="#d1962b" />
          <stop offset="100%" stopColor="#7c4f12" />
        </linearGradient>
        <linearGradient id="pkst-crest-crimson" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="#c4442a" />
          <stop offset="100%" stopColor="#7d1f12" />
        </linearGradient>
      </defs>
      <circle cx="22" cy="22" r="20" fill="url(#pkst-crest-gold)" stroke="#3e230a" strokeWidth="2" />
      <path d="M5.5 22 A16.5 16.5 0 0 1 38.5 22 Z" fill="url(#pkst-crest-crimson)" />
      <path d="M5.5 22 A16.5 16.5 0 0 0 38.5 22 Z" fill="#f6ebd2" />
      <rect x="5" y="19.5" width="34" height="5" fill="#3a210c" />
      <circle cx="22" cy="22" r="6.2" fill="url(#pkst-crest-gold)" stroke="#3a210c" strokeWidth="2.2" />
      <circle cx="22" cy="22" r="2.7" fill="#fdf6e3" />
    </svg>
  );
}

function CheckSealIcon() {
  return (
    <svg viewBox="0 0 20 20" className="h-3.5 w-3.5" aria-hidden="true" focusable="false">
      <path
        d="M5 10.5l3.2 3.2L15 6.8"
        fill="none"
        stroke="currentColor"
        strokeWidth="2.4"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function KeyIcon() {
  return (
    <svg viewBox="0 0 24 24" className="h-5 w-5 shrink-0" aria-hidden="true" focusable="false">
      <circle cx="8.5" cy="12" r="4.5" fill="none" stroke="currentColor" strokeWidth="2" />
      <path
        d="M13 12h8m-3 0v3m3-3v2.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function CopyIcon() {
  return (
    <svg viewBox="0 0 20 20" className="h-4 w-4 shrink-0" aria-hidden="true" focusable="false">
      <rect x="7" y="7" width="9" height="10" rx="1.8" fill="none" stroke="currentColor" strokeWidth="1.8" />
      <path
        d="M5 13H4.5A1.5 1.5 0 0 1 3 11.5v-7A1.5 1.5 0 0 1 4.5 3h7A1.5 1.5 0 0 1 13 4.5V5"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
      />
    </svg>
  );
}

function ShieldWarningIcon() {
  return (
    <svg viewBox="0 0 24 24" className="h-5 w-5 shrink-0" aria-hidden="true" focusable="false">
      <path
        d="M12 3l8 3.2v5.4c0 4.6-3.1 8.4-8 9.9-4.9-1.5-8-5.3-8-9.9V6.2L12 3z"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinejoin="round"
      />
      <path d="M12 8.5v4.5m0 3.2h.01" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" />
    </svg>
  );
}

function EyeIcon({ open }: { open: boolean }) {
  if (open) {
    return (
      <svg viewBox="0 0 24 24" className="h-4 w-4" aria-hidden="true" focusable="false">
        <path
          d="M2.5 12s3.5-6.5 9.5-6.5S21.5 12 21.5 12s-3.5 6.5-9.5 6.5S2.5 12 2.5 12z"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.9"
        />
        <circle cx="12" cy="12" r="2.8" fill="none" stroke="currentColor" strokeWidth="1.9" />
      </svg>
    );
  }
  return (
    <svg viewBox="0 0 24 24" className="h-4 w-4" aria-hidden="true" focusable="false">
      <path
        d="M3 3l18 18M10.6 10.6a2.5 2.5 0 0 0 3.4 3.4M6.4 6.7C4.2 8.2 2.8 10.5 2.5 12c.8 2 4 6.5 9.5 6.5 1.8 0 3.5-.5 4.9-1.3M9.8 5.7c.7-.1 1.4-.2 2.2-.2 5.5 0 8.7 4.5 9.5 6.5-.4 1-1.3 2.5-2.7 3.8"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.9"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

async function copyTextToClipboard(text: string): Promise<boolean> {
  if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      // Fall through to legacy textarea copy fallback.
    }
  }
  if (typeof document !== 'undefined') {
    const textarea = document.createElement('textarea');
    textarea.value = text;
    textarea.setAttribute('readonly', 'true');
    textarea.style.position = 'fixed';
    textarea.style.opacity = '0';
    document.body.appendChild(textarea);
    textarea.select();
    try {
      return document.execCommand('copy');
    } catch {
      return false;
    } finally {
      document.body.removeChild(textarea);
    }
  }
  return false;
}

export function AuthPage({ initialTab = 'register', onEnterGame }: AuthPageProps) {
  const auth = useAuthStore();
  const [activeTab, setActiveTab] = useState<AuthTab>(initialTab);
  const [nickname, setNickname] = useState('');
  const [selectedClass, setSelectedClass] = useState<StarterClassSlug>('esper');
  const [secretKeyInput, setSecretKeyInput] = useState('');
  const [showSecretKey, setShowSecretKey] = useState(false);
  const [copiedKey, setCopiedKey] = useState(false);
  const [hasSavedKey, setHasSavedKey] = useState(false);

  const selectedOption =
    getStarterClassOption(selectedClass) ?? STARTER_CLASS_OPTIONS[0];
  const issuedOption = auth.account
    ? getStarterClassOption(auth.account.starter_class) ?? selectedOption
    : selectedOption;

  function handleTabChange(nextTab: AuthTab) {
    setActiveTab(nextTab);
    clearAuthError();
  }

  async function handleRegisterSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setCopiedKey(false);
    setHasSavedKey(false);
    await registerTrainer(nickname, selectedClass);
  }

  async function handleLoginSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const result = await loginWithSecretKey(secretKeyInput);
    if (result) {
      setSecretKeyInput('');
      onEnterGame?.();
    }
  }

  async function handleCopyIssuedKey() {
    if (!auth.pendingSecretKey) return;
    const ok = await copyTextToClipboard(auth.pendingSecretKey);
    setCopiedKey(ok);
  }

  function handleContinueAfterKey() {
    if (!hasSavedKey) return;
    acknowledgeSecretKey();
    onEnterGame?.();
  }

  const isIssuingKey = Boolean(auth.pendingSecretKey && auth.account);

  return (
    <div className="pkst-tavern-backdrop min-h-screen w-full flex items-center justify-center p-2.5 sm:p-4">
      <div
        className="pkst-codex-frame w-full max-w-[1220px] rounded-2xl p-[5px]"
        data-testid="auth-page"
      >
        <div className="pkst-codex-inner flex min-h-[650px] lg:aspect-[16/9] lg:min-h-0 flex-col overflow-hidden rounded-[12px]">
          {/* Tavern Wood Header */}
          <header className="pkst-wood-header flex flex-wrap items-center justify-between gap-3 px-5 py-2.5 text-[#f8e7c2]">
            <div className="flex items-center gap-3">
              <LeagueCrestSvg />
              <div>
                <div className="flex items-center gap-2.5">
                  <h1 className="text-xl font-bold tracking-wide text-[#fae8bc]">
                    Pokestone
                  </h1>
                  <span className="rounded-full border border-[#c99538]/70 bg-[#2d180a]/75 px-2.5 py-0.5 text-[10px] font-semibold uppercase tracking-widest text-[#f1cb73]">
                    Non-Commercial Fan-Game
                  </span>
                </div>
                <p className="text-xs text-[#dcc090]">
                  Pokémon League Tavern · Secret-Key Registry
                </p>
              </div>
            </div>

            {!isIssuingKey && (
              <div
                className="pkst-tab-rail inline-flex rounded-xl p-1"
                role="tablist"
                aria-label="Trainer authentication mode"
              >
                <button
                  type="button"
                  role="tab"
                  aria-selected={activeTab === 'register'}
                  data-testid="tab-new-trainer"
                  onClick={() => handleTabChange('register')}
                  className={`cursor-pointer rounded-lg px-4 py-1.5 text-xs font-bold tracking-wide transition ${
                    activeTab === 'register' ? 'pkst-tab-active' : 'pkst-tab-inactive'
                  }`}
                >
                  New Trainer
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={activeTab === 'login'}
                  data-testid="tab-existing-trainer"
                  onClick={() => handleTabChange('login')}
                  className={`cursor-pointer rounded-lg px-4 py-1.5 text-xs font-bold tracking-wide transition ${
                    activeTab === 'login' ? 'pkst-tab-active' : 'pkst-tab-inactive'
                  }`}
                >
                  Existing Trainer
                </button>
              </div>
            )}
          </header>

          {/* Main 16:9 Spread */}
          <main className="flex-1 overflow-y-auto px-5 py-3.5">
            {isIssuingKey && auth.account && auth.pendingSecretKey ? (
              <section
                className="grid h-full grid-cols-1 items-center gap-5 lg:grid-cols-12"
                data-testid="one-time-key-panel"
                aria-labelledby="issued-key-heading"
              >
                {/* Left: Newly Registered Trainer Medallion */}
                <div className="pkst-parchment-well flex flex-col items-center justify-center rounded-xl p-5 text-center lg:col-span-5">
                  <span className="rounded-full border border-[#8e6426] bg-[#ebd29d] px-3 py-0.5 text-[11px] font-bold uppercase tracking-wider text-[#4d2f0e]">
                    Trainer Seal Forged
                  </span>
                  <div className="pkst-spotlight-pedestal mt-3 flex h-44 w-44 items-center justify-center rounded-full p-3">
                    <img
                      src={issuedOption.hero.assets.officialArtworkRegular}
                      alt={`${issuedOption.hero.pokemonName} official artwork`}
                      className="h-36 w-36 object-contain drop-shadow-[0_6px_8px_rgba(38,20,6,0.35)]"
                    />
                  </div>
                  <h2 className="mt-3 text-xl font-bold text-[#2b1a0e]">
                    {auth.account.nickname}
                  </h2>
                  <p className="mt-0.5 text-sm font-semibold text-[#5b3b1e]">
                    {issuedOption.hero.trainerName} &amp; {issuedOption.hero.pokemonName} ·{' '}
                    {issuedOption.displayLabel}
                  </p>
                  <div className="mt-3 flex flex-wrap justify-center gap-2 text-xs">
                    <span className="rounded-md border border-[#a98144] bg-[#f8efd9] px-2.5 py-1 font-semibold text-[#472c12]">
                      {auth.account.welcome_packs_remaining} Free Welcome Packs Ready
                    </span>
                    <span className="rounded-md border border-[#a98144] bg-[#f8efd9] px-2.5 py-1 font-mono text-[11px] text-[#5e4123]">
                      ID: {auth.account.public_id}
                    </span>
                  </div>
                </div>

                {/* Right: One-Time Secret Key Vault */}
                <div className="pkst-parchment-well flex flex-col justify-between rounded-xl p-5 lg:col-span-7">
                  <div>
                    <div className="flex items-center gap-2 text-[#6b390c]">
                      <KeyIcon />
                      <h2 id="issued-key-heading" className="text-lg font-bold text-[#2b1a0e]">
                        Save Your One-Time Secret Key
                      </h2>
                    </div>
                    <p className="mt-1.5 text-sm leading-relaxed text-[#4b3119]">
                      This unique League key is shown <strong>exactly once</strong>. Your browser
                      stores only a temporary session token — never this raw key.
                    </p>

                    <div className="pkst-key-vault mt-3.5 rounded-xl p-3.5">
                      <div className="flex items-center justify-between gap-2 text-[11px] uppercase tracking-wider text-[#d9b36c]">
                        <span>Secret Trainer Key (Unrecoverable)</span>
                        <span>Shown Once Only</span>
                      </div>
                      <div className="mt-2 flex flex-col gap-2.5 sm:flex-row sm:items-center">
                        <code
                          data-testid="issued-secret-key"
                          className="block flex-1 break-all rounded-lg bg-[#180d06] px-3 py-2 font-mono text-xs leading-relaxed text-[#fce4a6] select-all"
                        >
                          {auth.pendingSecretKey}
                        </code>
                        <button
                          type="button"
                          data-testid="copy-secret-key"
                          onClick={handleCopyIssuedKey}
                          className="pkst-bronze-button inline-flex shrink-0 cursor-pointer items-center justify-center gap-1.5 rounded-lg px-3.5 py-2 text-xs font-bold"
                        >
                          {copiedKey ? <CheckSealIcon /> : <CopyIcon />}
                          {copiedKey ? 'Copied!' : 'Copy Key'}
                        </button>
                      </div>
                    </div>

                    <div className="pkst-wax-warning mt-3.5 flex items-start gap-2.5 rounded-xl px-3.5 py-2.5 text-xs leading-relaxed">
                      <ShieldWarningIcon />
                      <p>
                        <strong>No recovery exists:</strong> Pokestone does not collect emails or
                        passwords and cannot reset or regenerate a lost secret key.
                      </p>
                    </div>
                  </div>

                  <div className="mt-4 border-t border-[#bfa06d] pt-3.5">
                    <label className="flex cursor-pointer items-start gap-2.5 text-sm font-semibold text-[#2d1b0e]">
                      <input
                        type="checkbox"
                        data-testid="ack-saved-key-checkbox"
                        checked={hasSavedKey}
                        onChange={(e) => setHasSavedKey(e.target.checked)}
                        className="mt-0.5 h-4 w-4 shrink-0 cursor-pointer accent-[#9d6316]"
                      />
                      <span>I saved my key — lost keys cannot be recovered</span>
                    </label>

                    <button
                      type="button"
                      data-testid="continue-after-key"
                      disabled={!hasSavedKey}
                      onClick={handleContinueAfterKey}
                      className="pkst-bronze-button mt-3.5 w-full cursor-pointer rounded-xl px-5 py-2.5 text-sm font-bold tracking-wide"
                    >
                      Continue to Welcome Packs ({auth.account.welcome_packs_remaining} Free Packs)
                    </button>
                  </div>
                </div>
              </section>
            ) : activeTab === 'register' ? (
              <form
                onSubmit={handleRegisterSubmit}
                className="grid h-full grid-cols-1 gap-4 lg:grid-cols-12"
                data-testid="register-form"
                noValidate
              >
                {/* Left Column: Selected Starter Hero Medallion */}
                <section className="pkst-parchment-well flex flex-col items-center justify-between rounded-xl p-4 text-center lg:col-span-5">
                  <div className="w-full">
                    <div className="flex items-center justify-between text-[11px] font-bold uppercase tracking-wider text-[#6e4b24]">
                      <span>Starter Emblem</span>
                      <span
                        className="rounded-full px-2.5 py-0.5 text-[10px] font-bold text-[#fdf6e6]"
                        style={{ backgroundColor: selectedOption.emblemTone.sealBg }}
                      >
                        {selectedOption.displayLabel}
                      </span>
                    </div>

                    <div className="mt-3 flex justify-center">
                      <div className="pkst-spotlight-pedestal relative flex h-44 w-44 items-center justify-center rounded-full p-3">
                        <img
                          src={selectedOption.hero.assets.officialArtworkRegular}
                          alt={`${selectedOption.hero.pokemonName} official artwork`}
                          className="h-36 w-36 object-contain drop-shadow-[0_8px_10px_rgba(38,20,6,0.36)] transition-transform duration-200"
                        />
                      </div>
                    </div>

                    <h2
                      className="mt-3 text-xl font-bold text-[#2a180c]"
                      data-testid="selected-starter-title"
                    >
                      {selectedOption.hero.trainerName} &amp; {selectedOption.hero.pokemonName}
                    </h2>
                    <p className="mt-0.5 text-xs font-semibold text-[#664523]">
                      {selectedOption.displayLabel} Class · {selectedOption.hero.hsArchetype}{' '}
                      Archetype
                    </p>
                  </div>

                  <div className="mt-3 grid w-full grid-cols-2 gap-2 text-left text-xs">
                    <div className="rounded-lg border border-[#bda06e] bg-[#fbf4e2] px-3 py-2">
                      <span className="block text-[10px] font-bold uppercase tracking-wider text-[#78572d]">
                        Hero Power
                      </span>
                      <span className="mt-0.5 block font-bold text-[#2f1c0e]">
                        {selectedOption.hero.heroPowerName}
                      </span>
                    </div>
                    <div className="rounded-lg border border-[#bda06e] bg-[#fbf4e2] px-3 py-2">
                      <span className="block text-[10px] font-bold uppercase tracking-wider text-[#78572d]">
                        Primary Type
                      </span>
                      <span className="mt-0.5 block font-bold text-[#2f1c0e]">
                        {selectedOption.hero.primaryType}
                      </span>
                    </div>
                  </div>

                  <p className="mt-3 w-full rounded-lg border border-[#c39c58] bg-[#f4e2b8] px-3 py-1.5 text-xs font-semibold text-[#51310d]">
                    New trainers start with 8 free Welcome Packs &amp; a unique unrecoverable{' '}
                    <code className="font-mono text-[11px]">pkst_</code> key.
                  </p>
                </section>

                {/* Right Column: Nickname + 9 Starter Classes Grid */}
                <section className="pkst-parchment-well flex flex-col justify-between rounded-xl p-4 lg:col-span-7">
                  <div>
                    <div className="flex flex-col gap-1.5 sm:flex-row sm:items-end sm:gap-3">
                      <div className="flex-1">
                        <label
                          htmlFor="trainer-nickname"
                          className="block text-xs font-bold uppercase tracking-wider text-[#5b3b1b]"
                        >
                          Trainer Nickname
                        </label>
                        <input
                          id="trainer-nickname"
                          data-testid="nickname-input"
                          type="text"
                          value={nickname}
                          onChange={(e) => {
                            setNickname(e.target.value);
                            clearAuthError();
                          }}
                          placeholder="e.g. RedKanto, Cynthia..."
                          maxLength={24}
                          autoComplete="nickname"
                          required
                          className="pkst-input mt-1 w-full rounded-lg px-3 py-2 text-sm font-semibold"
                        />
                      </div>
                      <span className="pb-1 text-[11px] text-[#6d4e2a]">
                        2–24 characters
                      </span>
                    </div>

                    <div className="mt-3">
                      <div className="flex items-center justify-between">
                        <span className="text-xs font-bold uppercase tracking-wider text-[#5b3b1b]">
                          Choose Your Starter Pokémon Class (9)
                        </span>
                        <span className="text-[11px] font-semibold text-[#75532a]">
                          {selectedOption.displayLabel} Selected
                        </span>
                      </div>

                      <div
                        className="mt-2 grid grid-cols-3 gap-2"
                        role="group"
                        aria-label="Starter Pokémon classes"
                      >
                        {STARTER_CLASS_OPTIONS.map((option) => {
                          const isSelected = option.slug === selectedClass;
                          return (
                            <button
                              key={option.slug}
                              type="button"
                              aria-pressed={isSelected}
                              data-testid={`starter-class-${option.slug}`}
                              onClick={() => {
                                setSelectedClass(option.slug);
                                clearAuthError();
                              }}
                              className="pkst-class-tile relative flex cursor-pointer items-center gap-2 rounded-xl px-2 py-1.5 text-left"
                            >
                              <div
                                className="flex h-11 w-11 shrink-0 items-center justify-center rounded-full border"
                                style={{
                                  borderColor: option.emblemTone.sealRing,
                                  backgroundColor: `${option.emblemTone.sealBg}1e`,
                                }}
                              >
                                <img
                                  src={option.hero.assets.officialArtworkRegular}
                                  alt={option.hero.pokemonName}
                                  className="h-9 w-9 object-contain"
                                />
                              </div>
                              <div className="min-w-0 flex-1">
                                <span className="block truncate text-xs font-bold text-[#2b1a0e]">
                                  {option.displayLabel}
                                </span>
                                <span className="block truncate text-[11px] text-[#5c3e20]">
                                  {option.hero.trainerName} · {option.hero.pokemonName}
                                </span>
                              </div>
                              {isSelected && (
                                <span
                                  className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-[#8f5b14] text-[#fdf4db]"
                                  aria-hidden="true"
                                >
                                  <CheckSealIcon />
                                </span>
                              )}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  </div>

                  <div className="mt-3">
                    {auth.error && (
                      <div
                        role="alert"
                        data-testid="auth-error"
                        className="pkst-wax-error mb-2.5 rounded-lg px-3 py-2 text-xs font-semibold"
                      >
                        {auth.error}
                      </div>
                    )}

                    <button
                      type="submit"
                      data-testid="register-submit"
                      disabled={auth.isSubmitting}
                      className="pkst-bronze-button w-full cursor-pointer rounded-xl px-5 py-2.5 text-sm font-bold tracking-wide"
                    >
                      {auth.isSubmitting
                        ? 'Forging Trainer Key…'
                        : `Forge Secret Key as ${selectedOption.hero.trainerName} (${selectedOption.displayLabel})`}
                    </button>
                  </div>
                </section>
              </form>
            ) : (
              /* Existing Trainer Login Flow */
              <form
                onSubmit={handleLoginSubmit}
                className="grid h-full grid-cols-1 items-center gap-5 lg:grid-cols-12"
                data-testid="login-form"
                noValidate
              >
                {/* Left Column: League Gatehouse Ledger */}
                <section className="pkst-parchment-well flex h-full flex-col justify-between rounded-xl p-5 lg:col-span-5">
                  <div>
                    <span className="inline-flex items-center gap-1.5 rounded-full border border-[#8e6426] bg-[#ebd29d] px-3 py-0.5 text-[11px] font-bold uppercase tracking-wider text-[#4d2f0e]">
                      <KeyIcon />
                      Secret-Key Gatehouse
                    </span>
                    <h2 className="mt-3 text-xl font-bold text-[#2b1a0e]">
                      Return to the League Hall
                    </h2>
                    <p className="mt-2 text-sm leading-relaxed text-[#4f341b]">
                      Pokestone uses cryptographic secret keys instead of emails or passwords.
                      Paste the exact <code className="font-mono text-xs">pkst_</code> key issued
                      when you created your account.
                    </p>
                  </div>

                  <ul className="mt-4 space-y-2 text-xs text-[#4b3119]">
                    <li className="rounded-lg border border-[#c0a16e] bg-[#fbf4e3] px-3 py-2">
                      <strong>Session-only browser storage:</strong> Only your temporary session
                      token is stored locally — never your raw secret key.
                    </li>
                    <li className="rounded-lg border border-[#c0a16e] bg-[#fbf4e3] px-3 py-2">
                      <strong>Zero URL leakage:</strong> Keys are transmitted exclusively in the
                      POST request body and never placed in URL parameters.
                    </li>
                  </ul>
                </section>

                {/* Right Column: Secret Key Paste Form */}
                <section className="pkst-parchment-well flex h-full flex-col justify-center rounded-xl p-6 lg:col-span-7">
                  <div className="mx-auto w-full max-w-lg">
                    <label
                      htmlFor="existing-secret-key"
                      className="block text-xs font-bold uppercase tracking-wider text-[#5b3b1b]"
                    >
                      Trainer Secret Key
                    </label>
                    <p className="mt-1 text-xs text-[#694a27]">
                      Format: <code className="font-mono">pkst_&lt;12-char-id&gt;_&lt;64-hex-secret&gt;</code>
                    </p>

                    <div className="mt-2.5 flex items-center gap-2">
                      <input
                        id="existing-secret-key"
                        data-testid="login-secret-key-input"
                        type={showSecretKey ? 'text' : 'password'}
                        value={secretKeyInput}
                        onChange={(e) => {
                          setSecretKeyInput(e.target.value);
                          clearAuthError();
                        }}
                        placeholder="pkst_..."
                        autoComplete="off"
                        spellCheck={false}
                        required
                        className="pkst-input w-full rounded-lg px-3.5 py-2.5 font-mono text-sm"
                      />
                      <button
                        type="button"
                        onClick={() => setShowSecretKey((prev) => !prev)}
                        aria-label={showSecretKey ? 'Hide secret key' : 'Show secret key'}
                        className="pkst-secondary-button inline-flex h-[42px] w-[42px] shrink-0 cursor-pointer items-center justify-center rounded-lg"
                      >
                        <EyeIcon open={showSecretKey} />
                      </button>
                    </div>

                    {auth.error && (
                      <div
                        role="alert"
                        data-testid="auth-error"
                        className="pkst-wax-error mt-3 rounded-lg px-3.5 py-2.5 text-xs font-semibold"
                      >
                        {auth.error}
                      </div>
                    )}

                    <button
                      type="submit"
                      data-testid="login-submit"
                      disabled={auth.isSubmitting}
                      className="pkst-bronze-button mt-4 w-full cursor-pointer rounded-xl px-5 py-2.5 text-sm font-bold tracking-wide"
                    >
                      {auth.isSubmitting ? 'Verifying Key…' : 'Unlock Trainer Hall'}
                    </button>

                    <p className="mt-4 text-xs leading-relaxed text-[#674826]">
                      Lost keys cannot be recovered. To begin anew, switch to{' '}
                      <button
                        type="button"
                        onClick={() => handleTabChange('register')}
                        className="cursor-pointer font-bold text-[#7a3f0c] underline underline-offset-2 hover:text-[#4e2605]"
                      >
                        New Trainer
                      </button>{' '}
                      to forge a fresh Trainer Seal.
                    </p>
                  </div>
                </section>
              </form>
            )}
          </main>

          {/* Non-Commercial Disclaimer & Open Asset Attribution Footer */}
          <footer
            className="flex flex-wrap items-center justify-between gap-2 border-t border-[#b89458] bg-[#e3c998]/85 px-5 py-2 text-[11px] text-[#4b3119]"
            data-testid="auth-disclaimer-footer"
          >
            <p>
              <strong>Non-Commercial Fan-Game:</strong> Pokémon and all related names are trademarks
              of Nintendo, Creatures Inc., and GAME FREAK Inc. No commercial use or affiliation.
            </p>
            <p className="flex flex-wrap items-center gap-2 font-semibold">
              <span>Open Assets:</span>
              <a
                href={assetManifest.attribution.models3d}
                target="_blank"
                rel="noreferrer"
                className="text-[#6e3a0c] underline underline-offset-2 hover:text-[#3e1e04]"
              >
                Pokemon-3D-api/assets
              </a>
              <span aria-hidden="true">·</span>
              <a
                href={assetManifest.attribution.sprites2d}
                target="_blank"
                rel="noreferrer"
                className="text-[#6e3a0c] underline underline-offset-2 hover:text-[#3e1e04]"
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

export default AuthPage;
