import type { CSSProperties } from 'react';
import type { HeroClass } from '../assets/manifest';
import { t } from '../i18n';
import type { StarterClassOption } from '../state/authStore';
import { HERO_POWER_META } from './heroPowers';

export interface HeroPortraitProps {
  option: StarterClassOption;
  portraitSrc?: string;
  className?: string;
}

/** Round gold-rimmed hero portrait, lit in the hero's class color. */
export function HeroPortrait({ option, portraitSrc, className = '' }: HeroPortraitProps) {
  return (
    <span
      className={`pk-medallion flex shrink-0 items-center justify-center ${className}`}
      style={classTone(option)}
    >
      <img
        src={portraitSrc ?? option.hero.trainerPortrait}
        alt=""
        draggable={false}
        className="h-full w-full rounded-full object-cover object-[50%_15%]"
      />
    </span>
  );
}

export interface HeroPowerPreviewProps {
  heroClass: HeroClass;
  size?: 'md' | 'sm';
  tipPlacement?: 'above' | 'below';
  className?: string;
  testId?: string;
}

/** Painted 2-Mana Hero Power coin placed beside a trainer portrait with a hover/focus tooltip. */
export function HeroPowerPreview({
  heroClass,
  size = 'md',
  tipPlacement = 'above',
  className = '',
  testId,
}: HeroPowerPreviewProps) {
  const meta = HERO_POWER_META[heroClass];
  const coinSize = size === 'sm' ? 'h-[66px] w-[66px]' : 'h-[84px] w-[84px]';
  const manaSize =
    size === 'sm'
      ? '-top-2.5 h-[26px] w-[24px] text-[15px]'
      : '-top-3 h-[32px] w-[29px] text-[18px]';

  return (
    <span
      tabIndex={0}
      role="img"
      aria-label={t('{0} ({1} Mana): {2}', meta.name, meta.cost, meta.description)}
      data-testid={testId}
      className={`pk-power-preview group relative inline-block shrink-0 rounded-full ${coinSize} ${className}`}
    >
      <span className="pk-power-preview__coin" aria-hidden="true">
        <img src="/ui/power.webp" alt="" draggable={false} className="pk-power-preview__ring" />
        <img
          src={`/ui/powers/${heroClass}.webp`}
          alt=""
          draggable={false}
          className="pk-power-preview__art"
        />
      </span>
      <span
        className={`pk-mana-hex pointer-events-none absolute left-1/2 -translate-x-1/2 ${manaSize}`}
        aria-hidden="true"
      >
        {meta.cost}
      </span>
      <span
        role="tooltip"
        data-testid={testId ? `${testId}-tooltip` : undefined}
        className={`pk-power-tip pk-paper ${
          tipPlacement === 'below' ? 'pk-power-tip--below' : 'pk-power-tip--above'
        }`}
      >
        <span className="flex items-baseline justify-between gap-2">
          <strong className="font-[family-name:var(--pk-display)] text-[17px] font-normal leading-tight">
            {meta.name}
          </strong>
          <span className="shrink-0 text-[13px] font-bold text-[#1d5fa8]">
            {t('{0} Mana', meta.cost)}
          </span>
        </span>
        <span className="mt-1 block text-[15px] font-semibold leading-snug">
          {meta.description}
        </span>
      </span>
    </span>
  );
}

export function classTone(option: StarterClassOption): CSSProperties {
  return {
    '--tone': option.emblemTone.sealBg,
    '--tone-light': option.emblemTone.sealRing,
    '--scene': `url('/ui/types/${option.hero.primaryType}.webp')`,
  } as CSSProperties;
}
