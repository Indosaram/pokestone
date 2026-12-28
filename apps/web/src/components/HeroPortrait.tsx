import type { CSSProperties } from 'react';
import type { StarterClassOption } from '../state/authStore';

export interface HeroPortraitProps {
  option: StarterClassOption;
  className?: string;
}

/** Round gold-rimmed hero portrait, lit in the hero's class color. */
export function HeroPortrait({ option, className = '' }: HeroPortraitProps) {
  return (
    <span
      className={`pk-medallion flex shrink-0 items-center justify-center ${className}`}
      style={classTone(option)}
    >
      <img
        src={option.hero.trainerPortrait}
        alt=""
        draggable={false}
        className="h-full w-full rounded-full object-cover object-[50%_15%]"
      />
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
