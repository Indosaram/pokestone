import { useEffect, useRef, useState, type FormEvent } from 'react';
import { matchAudio } from '../audio/matchAudio';
import { AudioControl } from '../components/AudioControl';
import { FanGameNotice } from '../components/FanGameNotice';
import { GameIcon } from '../components/GameIcon';
import { HeroPortrait, HeroPowerPreview, classTone } from '../components/HeroPortrait';
import { LanguageSwitch } from '../components/LanguageSwitch';
import { hallAmbience } from '../fx/effects';
import { FxSurface } from '../fx/FxSurface';
import { t } from '../i18n';
import {
  STARTER_CLASS_OPTIONS,
  acknowledgeSecretKey,
  clearAuthError,
  getApiBase,
  getStarterClassOption,
  hasKnownTrainer,
  loginWithSecretKey,
  quickStartTrainer,
  registerTrainer,
  useAuthStore,
  warmUpServer,
  type StarterClassSlug,
} from '../state/authStore';

export type AuthTab = 'register' | 'login';
export type OnboardingStep = 'welcome' | 'starter' | 'nickname' | 'key';

export interface AuthPageProps {
  initialTab?: AuthTab;
  pendingRoomCode?: string | null;
  onEnterGame?: () => void;
}

const STEP_ORDER: readonly OnboardingStep[] = ['welcome', 'starter', 'nickname', 'key'];

function EyeIcon({ open }: { open: boolean }) {
  if (open) {
    return (
      <svg viewBox="0 0 24 24" className="h-6 w-6" aria-hidden="true" focusable="false">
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
    <svg viewBox="0 0 24 24" className="h-6 w-6" aria-hidden="true" focusable="false">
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

export function AuthPage({ initialTab, pendingRoomCode, onEnterGame }: AuthPageProps) {
  const auth = useAuthStore();
  const [activeTab, setActiveTab] = useState<AuthTab>(
    () => initialTab ?? (auth.sessionExpired || hasKnownTrainer() ? 'login' : 'register'),
  );
  const [step, setStep] = useState<'welcome' | 'starter' | 'nickname'>('welcome');
  const [stepDir, setStepDir] = useState<'forward' | 'back'>('forward');
  const [nickname, setNickname] = useState('');
  const [selectedClass, setSelectedClass] = useState<StarterClassSlug>('esper');
  const [secretKeyInput, setSecretKeyInput] = useState('');
  const [showSecretKey, setShowSecretKey] = useState(false);
  const [copiedKey, setCopiedKey] = useState(false);
  const [hasSavedKey, setHasSavedKey] = useState(false);
  const [serverWaking, setServerWaking] = useState(false);
  const nicknameInputRef = useRef<HTMLInputElement | null>(null);

  const selectedOption =
    getStarterClassOption(selectedClass) ?? STARTER_CLASS_OPTIONS[0];
  const issuedOption = auth.account
    ? getStarterClassOption(auth.account.starter_class) ?? selectedOption
    : selectedOption;

  const isIssuingKey = Boolean(auth.pendingSecretKey && auth.account);
  const currentStep: OnboardingStep = isIssuingKey ? 'key' : step;
  const currentStepIndex = STEP_ORDER.indexOf(currentStep);

  function goToStep(next: 'welcome' | 'starter' | 'nickname') {
    const nextIdx = STEP_ORDER.indexOf(next);
    const prevIdx = STEP_ORDER.indexOf(step);
    setStepDir(nextIdx >= prevIdx ? 'forward' : 'back');
    if (nextIdx >= prevIdx) {
      matchAudio.playUiSelect();
    } else {
      matchAudio.playUiClick();
    }
    setStep(next);
    clearAuthError();
  }

  function handleTabChange(nextTab: AuthTab) {
    matchAudio.playUiSelect();
    setActiveTab(nextTab);
    clearAuthError();
  }

  useEffect(() => {
    if (!getApiBase()) return;
    let active = true;
    const slowTimer = window.setTimeout(() => {
      if (active) setServerWaking(true);
    }, 2500);
    void warmUpServer().finally(() => {
      window.clearTimeout(slowTimer);
      if (active) setServerWaking(false);
    });
    return () => {
      active = false;
      window.clearTimeout(slowTimer);
    };
  }, []);

  useEffect(() => {
    if (!initialTab && auth.sessionExpired) {
      setActiveTab('login');
    }
  }, [initialTab, auth.sessionExpired]);

  useEffect(() => {
    if (!isIssuingKey || typeof window === 'undefined') return;
    const handleBeforeUnload = (event: BeforeUnloadEvent) => {
      event.preventDefault();
      event.returnValue = '';
    };
    window.addEventListener('beforeunload', handleBeforeUnload);
    return () => window.removeEventListener('beforeunload', handleBeforeUnload);
  }, [isIssuingKey]);

  useEffect(() => {
    if (auth.error) matchAudio.playUiError();
  }, [auth.error]);

  useEffect(() => {
    if (isIssuingKey) {
      matchAudio.playChoiceOpen();
    }
  }, [isIssuingKey]);

  useEffect(() => {
    if (!isIssuingKey && activeTab === 'register' && step === 'nickname') {
      nicknameInputRef.current?.focus();
    }
  }, [isIssuingKey, activeTab, step]);

  async function handleRegisterSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (auth.isSubmitting) return;
    matchAudio.playUiClick();
    setCopiedKey(false);
    setHasSavedKey(false);
    await registerTrainer(nickname, selectedClass);
  }

  async function handleLoginSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (auth.isSubmitting) return;
    matchAudio.playUiClick();
    const result = await loginWithSecretKey(secretKeyInput);
    if (result) {
      matchAudio.playDeckSave();
      setSecretKeyInput('');
      onEnterGame?.();
    }
  }

  async function handleCopyIssuedKey() {
    if (!auth.pendingSecretKey) return;
    matchAudio.playUiClick();
    const ok = await copyTextToClipboard(auth.pendingSecretKey);
    setCopiedKey(ok);
  }

  async function handleQuickStart() {
    if (auth.isSubmitting) return;
    matchAudio.playUiSelect();
    const result = await quickStartTrainer('fire');
    if (result) {
      matchAudio.playDeckSave();
      onEnterGame?.();
    }
  }

  function handleContinueAfterKey() {
    if (!hasSavedKey) return;
    matchAudio.playDeckSave();
    acknowledgeSecretKey();
    onEnterGame?.();
  }

  const errorBanner = auth.error && (
    <div role="alert" data-testid="auth-error" className="pk-message pk-message--error w-full">
      {auth.error}
    </div>
  );

  const stepItems: Array<{ id: OnboardingStep; label: string }> = [
    { id: 'welcome', label: t('Welcome') },
    { id: 'starter', label: t('Trainer') },
    { id: 'nickname', label: t('Nickname') },
    { id: 'key', label: t('Secret Key') },
  ];

  const showStepper = isIssuingKey || (activeTab === 'register' && step !== 'welcome');

  return (
    <div className="pk-hall" data-testid="auth-page">
      <FxSurface onReady={hallAmbience} />
      <header className="flex flex-wrap items-center justify-center gap-x-10 gap-y-2 px-5 pt-4 md:justify-between">
        <h1>
          <span className="sr-only">{t('Pokestone')}</span>
          <img src="/ui/logo.webp" alt="" className="pk-logo" />
        </h1>
        {!isIssuingKey && (
          <div className="flex items-center justify-center gap-3 max-sm:gap-1.5">
            <div
              className="pk-socket inline-flex shrink-0 p-1"
              role="tablist"
              aria-label={t('Trainer authentication mode')}
            >
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === 'register'}
                data-testid="tab-new-trainer"
                onClick={() => handleTabChange('register')}
                className="pk-tab"
              >
                {t('New Trainer')}
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === 'login'}
                data-testid="tab-existing-trainer"
                onClick={() => handleTabChange('login')}
                className="pk-tab"
              >
                {t('Existing Trainer')}
              </button>
            </div>
            <LanguageSwitch />
            <AudioControl variant="bar" popoverDirection="down" />
          </div>
        )}
      </header>

      <main className="pk-stage flex flex-col items-center px-4 py-3">
        {showStepper && (
          <nav
            aria-label={t('Onboarding steps')}
            data-testid="onboarding-stepper"
            data-step={currentStep}
            className="pk-socket pk-stepper mb-3 shrink-0"
          >
            {stepItems.map((item, idx) => {
              const isDone = idx < currentStepIndex;
              const isActive = idx === currentStepIndex;
              const canJumpBack = !isIssuingKey && isDone && item.id !== 'key';

              if (canJumpBack) {
                return (
                  <button
                    key={item.id}
                    type="button"
                    data-testid={`onboarding-step-${item.id}`}
                    onClick={() => goToStep(item.id as 'welcome' | 'starter' | 'nickname')}
                    className="pk-step pk-step--done"
                  >
                    <span className="pk-step__num" aria-hidden="true">
                      <GameIcon name="check" className="h-3.5 w-3.5" />
                    </span>
                    <span>{item.label}</span>
                  </button>
                );
              }

              return (
                <span
                  key={item.id}
                  data-testid={`onboarding-step-${item.id}`}
                  aria-current={isActive ? 'step' : undefined}
                  className={`pk-step ${
                    isActive
                      ? 'pk-step--active'
                      : isDone
                        ? 'pk-step--done'
                        : 'pk-step--upcoming'
                  }`}
                >
                  <span className="pk-step__num" aria-hidden="true">
                    {isDone ? <GameIcon name="check" className="h-3.5 w-3.5" /> : idx + 1}
                  </span>
                  <span>{item.label}</span>
                </span>
              );
            })}
          </nav>
        )}

        {isIssuingKey && auth.account && auth.pendingSecretKey ? (
          <section
            key="step-key"
            data-dir="forward"
            className="pk-step-panel m-auto flex w-full max-w-[940px] flex-col items-center gap-3 md:flex-row md:gap-7"
            data-testid="one-time-key-panel"
            aria-labelledby="issued-key-heading"
          >
            <div className="flex shrink-0 flex-col items-center">
              <HeroPortrait option={issuedOption} className="mt-4 h-[104px] w-[104px] !border-[5px] md:mt-0 md:h-[230px] md:w-[230px] md:!border-[9px]" />
              <span className="pk-heading mt-6 sm:mt-10">{auth.account.nickname}</span>
              <span className="mt-1 text-[15px] font-semibold md:mt-4 md:text-[17px]">
                {t('ID: {0}', auth.account.public_id)}
              </span>
            </div>

            <div className="pk-panel flex w-full flex-col gap-3 px-5 py-4 md:gap-4 md:px-7 md:py-6">
              <h2
                id="issued-key-heading"
                className="font-[family-name:var(--pk-display)] text-[24px] leading-tight md:text-[28px]"
              >
                {t('Save Your One-Time Secret Key')}
              </h2>
              <p className="text-[16px] font-semibold leading-snug md:text-[18px]">
                {t('This key is your only way back in. It is shown once, and a lost key cannot be reset.')}
              </p>
              <code
                data-testid="issued-secret-key"
                className="block break-all rounded-lg bg-[#2a170a] px-4 py-3 font-mono text-[15px] leading-relaxed text-[#ffe2a0] select-all"
              >
                {auth.pendingSecretKey}
              </code>
              <button
                type="button"
                data-testid="copy-secret-key"
                onClick={handleCopyIssuedKey}
                className="pk-btn pk-btn--stone self-start"
              >
                {copiedKey ? t('Copied!') : t('Copy Key')}
              </button>
              <label className="flex min-h-11 cursor-pointer items-center gap-3 text-[16px] font-bold md:text-[18px]">
                <input
                  type="checkbox"
                  data-testid="ack-saved-key-checkbox"
                  checked={hasSavedKey}
                  onChange={(e) => {
                    matchAudio.playUiClick();
                    setHasSavedKey(e.target.checked);
                  }}
                  className="h-6 w-6 shrink-0 cursor-pointer accent-[#2478d0]"
                />
                <span>{t('I saved my key — lost keys cannot be recovered')}</span>
              </label>
              <button
                type="button"
                data-testid="continue-after-key"
                disabled={!hasSavedKey}
                onClick={handleContinueAfterKey}
                className="pk-btn mt-1 text-[20px] max-sm:text-[16px]"
              >
                {t('Continue to Welcome Packs ({0} Free Packs)', auth.account.welcome_packs_remaining)}
              </button>
            </div>
          </section>
        ) : activeTab === 'register' && step === 'welcome' ? (
          <section
            key="step-welcome"
            data-dir={stepDir}
            data-testid="onboarding-welcome"
            className="pk-step-panel pk-panel m-auto flex w-full max-w-[660px] flex-col items-center gap-5 px-5 pb-6 sm:px-8 sm:pb-8"
          >
            <h2 className="pk-heading">{t('Welcome to Pokestone')}</h2>

            {pendingRoomCode && (
              <div
                data-testid="onboarding-room-invite-banner"
                className="pk-note w-full px-4 py-2 text-center text-[15px] font-bold text-[#ffe6a6]"
              >
                {t('Invited to Friend Room {0} — start to join!', pendingRoomCode)}
              </div>
            )}

            {serverWaking && (
              <div
                data-testid="server-waking-notice"
                className="pk-note w-full px-4 py-2 text-center text-[14px] font-semibold text-[#dcc299]"
              >
                {t('Waking up the free game server (first visit can take ~30–50s)…')}
              </div>
            )}

            {errorBanner}

            <div className="flex -space-x-4 pt-1" aria-hidden="true">
              {STARTER_CLASS_OPTIONS.slice(0, 5).map((option) => (
                <HeroPortrait
                  key={option.slug}
                  option={option}
                  className="h-[72px] w-[72px] sm:h-[88px] sm:w-[88px]"
                />
              ))}
            </div>

            <ol className="pk-socket flex w-full flex-col gap-2.5 px-5 py-4 text-[17px] font-semibold text-[#dcc299]">
              <li className="flex items-center gap-3">
                <span className="pk-step__num shrink-0" aria-hidden="true">1</span>
                <span>{t('Open 8 free Welcome Packs to collect cards.')}</span>
              </li>
              <li className="flex items-center gap-3">
                <span className="pk-step__num shrink-0" aria-hidden="true">2</span>
                <span>{t('Build a 30-card deck, or Auto-Build one.')}</span>
              </li>
              <li className="flex items-center gap-3">
                <span className="pk-step__num shrink-0" aria-hidden="true">3</span>
                <span>{t('Drop the rival trainer from 30 Health to 0.')}</span>
              </li>
            </ol>

            <div className="flex w-full flex-col items-center gap-2.5">
              <button
                type="button"
                data-testid="onboarding-quick-start-btn"
                disabled={auth.isSubmitting}
                onClick={handleQuickStart}
                className="pk-btn w-full text-[21px]"
              >
                {auth.isSubmitting ? t('Preparing Starter Deck…') : t('Play Instantly')}
              </button>
              <div className="flex w-full flex-col items-center gap-2.5 sm:flex-row">
                <button
                  type="button"
                  data-testid="onboarding-start-btn"
                  disabled={auth.isSubmitting}
                  onClick={() => goToStep('starter')}
                  className="pk-btn pk-btn--stone w-full flex-1 text-[17px]"
                >
                  {t('Start as New Trainer')}
                </button>
                <button
                  type="button"
                  data-testid="onboarding-existing-btn"
                  disabled={auth.isSubmitting}
                  onClick={() => handleTabChange('login')}
                  className="pk-btn pk-btn--stone w-full sm:w-auto text-[17px]"
                >
                  {t('Existing Trainer')}
                </button>
              </div>
              <p className="text-center text-[13px] font-semibold text-[#bba481]">
                {t('No install · No email · Play Instantly builds a ready 30-card deck automatically.')}
              </p>
            </div>
          </section>
        ) : activeTab === 'register' && step === 'starter' ? (
          <section
            key="step-starter"
            data-dir={stepDir}
            data-testid="onboarding-starter"
            className="pk-step-panel m-auto flex w-full max-w-[1060px] flex-col items-center gap-3 lg:flex-row lg:gap-8 lg:items-stretch"
          >
            <div className="pk-panel flex w-full flex-col items-center px-5 pb-5 lg:w-[560px]">
              <h2 className="pk-heading">{t('Choose Your Trainer')}</h2>
              <p className="mt-1.5 text-center text-[14px] font-semibold leading-snug sm:text-[15px] text-[#dcc299]">
                {t('Your trainer is your class: it sets your 8 free Welcome Packs’ starting cards and your 2-Mana Hero Power. You can build decks for other trainers later.')}
              </p>
              <div
                className="mt-3 grid w-full flex-1 grid-cols-3 gap-3"
                role="group"
                aria-label={t('Starter Pokémon classes')}
              >
                {STARTER_CLASS_OPTIONS.map((option) => (
                  <button
                    key={option.slug}
                    type="button"
                    aria-pressed={option.slug === selectedClass}
                    data-testid={`starter-class-${option.slug}`}
                    onClick={() => {
                      matchAudio.playUiSelect();
                      setSelectedClass(option.slug);
                      clearAuthError();
                    }}
                    className="pk-tile h-[84px] sm:h-[112px] lg:h-auto lg:min-h-[116px]"
                    style={classTone(option)}
                  >
                    <img
                      src={option.hero.trainerPortrait}
                      alt={option.hero.trainerName}
                      className="absolute inset-0 h-full w-full object-cover object-[50%_15%]"
                    />
                    <span className="pk-tile__name">{option.hero.trainerName}</span>
                  </button>
                ))}
              </div>
            </div>

            <div className="flex w-full flex-1 flex-col items-center justify-center gap-2 sm:gap-5">
              <div className="flex flex-col items-center">
                <div className="relative flex items-center justify-center gap-4">
                  <div className="flex flex-col items-center">
                    <HeroPortrait
                      option={selectedOption}
                      className="h-[196px] w-[196px] !border-[9px] max-sm:hidden"
                    />
                    <h3
                      className="pk-heading mt-3 sm:mt-10"
                      data-testid="selected-starter-title"
                    >
                      {t('{0} & {1}', selectedOption.hero.trainerName, selectedOption.hero.pokemonName)}
                    </h3>
                  </div>

                  <HeroPowerPreview
                    heroClass={selectedOption.heroClass}
                    size="md"
                    tipPlacement="above"
                    className="sm:absolute sm:left-[calc(50%+96px)] sm:top-[84px]"
                    testId="selected-starter-hero-power-coin"
                  />
                </div>
                <p
                  className="mt-2.5 max-w-[360px] text-center text-[17px] max-sm:hidden font-semibold text-[#dcc299] [text-shadow:0_2px_3px_#000]"
                  data-testid="selected-starter-power"
                >
                  {selectedOption.displayLabel} · {t('Hero Power: {0}', selectedOption.hero.heroPowerName)}
                </p>
              </div>

              <div className="flex w-full max-w-[360px] items-center gap-3">
                <button
                  type="button"
                  data-testid="onboarding-back-btn"
                  onClick={() => goToStep('welcome')}
                  className="pk-btn pk-btn--stone text-[18px]"
                >
                  {t('Back')}
                </button>
                <button
                  type="button"
                  data-testid="onboarding-next-btn"
                  onClick={() => goToStep('nickname')}
                  className="pk-btn flex-1 text-[21px]"
                >
                  {t('Next')}
                </button>
              </div>
            </div>
          </section>
        ) : activeTab === 'register' ? (
          <form
            key="step-nickname"
            data-dir={stepDir}
            onSubmit={handleRegisterSubmit}
            className="pk-step-panel pk-panel m-auto flex w-full max-w-[560px] flex-col items-center gap-5 px-5 pb-6 sm:px-8 sm:pb-8"
            data-testid="register-form"
            noValidate
          >
            <h2 className="pk-heading">{t('Name Your Trainer')}</h2>

            <div className="flex flex-col items-center gap-1">
              <HeroPortrait
                option={selectedOption}
                className="h-[124px] w-[124px] !border-[6px]"
              />
              <span
                data-testid="selected-starter-summary"
                className="pk-title mt-7 text-[20px]"
              >
                {t('{0} & {1}', selectedOption.hero.trainerName, selectedOption.hero.pokemonName)}
              </span>
              <span className="text-[16px] font-semibold text-[#dcc299]">
                {selectedOption.displayLabel} · {selectedOption.hero.heroPowerName}
              </span>
            </div>

            <div className="flex w-full flex-col gap-1.5">
              <label htmlFor="trainer-nickname" className="pk-title text-[18px]">
                {t('Trainer Nickname')}
              </label>
              <input
                ref={nicknameInputRef}
                id="trainer-nickname"
                data-testid="nickname-input"
                type="text"
                value={nickname}
                onChange={(e) => {
                  setNickname(e.target.value);
                  clearAuthError();
                }}
                placeholder={t('2–24 characters')}
                maxLength={24}
                autoComplete="nickname"
                required
                className="pk-input"
              />
            </div>

            {errorBanner}

            <div className="flex w-full items-center gap-3">
              <button
                type="button"
                data-testid="onboarding-back-btn"
                onClick={() => goToStep('starter')}
                className="pk-btn pk-btn--stone text-[18px]"
              >
                {t('Back')}
              </button>
              <button
                type="submit"
                data-testid="register-submit"
                disabled={auth.isSubmitting}
                className="pk-btn min-w-0 flex-1 text-[16px] max-sm:!px-3 sm:text-[20px]"
              >
                {auth.isSubmitting ? t('Joining…') : t('Start and get 8 free packs')}
              </button>
            </div>
          </form>
        ) : (
          <form
            key="tab-login"
            onSubmit={handleLoginSubmit}
            className="pk-panel m-auto flex w-full max-w-[600px] flex-col items-center gap-5 px-5 pb-6 sm:px-8 sm:pb-8"
            data-testid="login-form"
            noValidate
          >
            <h2 className="pk-heading">{t('Welcome Back')}</h2>
            <div className="flex -space-x-5 pt-1" aria-hidden="true">
              {STARTER_CLASS_OPTIONS.slice(0, 5).map((option) => (
                <HeroPortrait
                  key={option.slug}
                  option={option}
                  className="h-[72px] w-[72px] sm:h-[92px] sm:w-[92px]"
                />
              ))}
            </div>
            <div className="flex w-full flex-col gap-1.5">
              <label htmlFor="existing-secret-key" className="pk-title text-[18px]">
                {t('Trainer Secret Key')}
              </label>
              <div className="flex items-center gap-3">
                <input
                  id="existing-secret-key"
                  data-testid="login-secret-key-input"
                  type={showSecretKey ? 'text' : 'password'}
                  value={secretKeyInput}
                  onChange={(e) => {
                    setSecretKeyInput(e.target.value);
                    clearAuthError();
                  }}
                  placeholder={t('pkst_...')}
                  autoComplete="current-password"
                  spellCheck={false}
                  required
                  className="pk-input"
                />
                <button
                  type="button"
                  onClick={() => {
                    matchAudio.playUiClick();
                    setShowSecretKey((prev) => !prev);
                  }}
                  aria-label={showSecretKey ? t('Hide secret key') : t('Show secret key')}
                  className="pk-btn pk-btn--stone !px-3"
                >
                  <EyeIcon open={showSecretKey} />
                </button>
              </div>
            </div>
            {errorBanner}
            <button
              type="submit"
              data-testid="login-submit"
              disabled={auth.isSubmitting}
              className="pk-btn w-full text-[22px]"
            >
              {auth.isSubmitting ? t('Checking Key…') : t('Enter the Center')}
            </button>
            <p className="text-center text-[17px] font-semibold text-[#ecd2a0]">
              {t('Lost keys cannot be recovered. You can start over as a')}{' '}
              <button
                type="button"
                onClick={() => handleTabChange('register')}
                className="pk-link"
              >
                {t('New Trainer')}
              </button>
              .
            </p>
          </form>
        )}
      </main>

      <FanGameNotice />
    </div>
  );
}

export default AuthPage;
