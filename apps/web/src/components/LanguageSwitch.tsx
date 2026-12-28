import { language, setLanguage, t } from '../i18n';

/** Shows the other language by its own name, so either reader can find it. */
export function LanguageSwitch() {
  const next = language === 'ko' ? 'en' : 'ko';
  return (
    <button
      type="button"
      data-testid="language-switch"
      lang={next}
      title={t('Switch language')}
      onClick={() => setLanguage(next)}
      className="pk-btn pk-btn--stone pk-btn--small"
    >
      {next === 'ko' ? '한국어' : 'English'}
    </button>
  );
}
