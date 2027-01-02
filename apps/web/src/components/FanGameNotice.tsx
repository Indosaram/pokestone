import { assetManifest } from '../assets/manifest';
import { t } from '../i18n';

const REPO_URL = 'https://github.com/Indosaram/pokestone';
const DISCORD_URL =
  typeof import.meta !== 'undefined' && import.meta.env?.VITE_DISCORD_INVITE_URL
    ? String(import.meta.env.VITE_DISCORD_INVITE_URL).trim()
    : '';

export function FanGameNotice() {
  return (
    <footer className="pk-notice" data-testid="auth-disclaimer-footer">
      <strong>{t('Unofficial Fan-Made Game · Non-Commercial')}</strong>
      <span>
        {' '}{t('· Not affiliated with Nintendo, Game Freak, or The Pokémon Company · Pokémon is a trademark of Nintendo, Creatures Inc., and GAME FREAK Inc. · Art:')}{' '}
        <a href={assetManifest.attribution.models3d} target="_blank" rel="noreferrer">{t('Pokemon-3D-api/assets')}</a>
        ,{' '}
        <a href={assetManifest.attribution.sprites2d} target="_blank" rel="noreferrer">{t('PokeAPI/sprites')}</a>
        {' · '}
        <a href={`${REPO_URL}/issues`} target="_blank" rel="noreferrer">{t('GitHub / Feedback')}</a>
        {DISCORD_URL && (
          <>
            {' · '}
            <a href={DISCORD_URL} target="_blank" rel="noreferrer">{t('Discord')}</a>
          </>
        )}
      </span>
    </footer>
  );
}
