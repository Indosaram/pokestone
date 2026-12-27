import React from 'react';

export interface HeroPowerIconProps {
  heroClass: string;
  used?: boolean;
  className?: string;
}

/**
 * Hand-crafted Blizzard Hearthstone-style elemental crest icons for Hero Power medallions.
 * Replaces truncated plain text ("Vine Sh...") with bold iconic emblems.
 */
export const HeroPowerIcon: React.FC<HeroPowerIconProps> = ({
  heroClass,
  used = false,
  className = 'h-9 w-9',
}) => {
  if (used) {
    // Closed metallic coin backplate lock emblem when spent
    return (
      <svg viewBox="0 0 48 48" className={className} aria-hidden="true">
        <circle cx="24" cy="24" r="17" fill="none" stroke="#8a7c6b" strokeWidth="2.2" strokeDasharray="4 3" />
        <circle cx="24" cy="24" r="9" fill="#3b342d" stroke="#8a7c6b" strokeWidth="2" />
        <line x1="11" y1="24" x2="37" y2="24" stroke="#241e18" strokeWidth="3.5" />
        <circle cx="24" cy="24" r="3.6" fill="#6b5f52" stroke="#241e18" strokeWidth="1.8" />
      </svg>
    );
  }

  const cls = heroClass.toLowerCase();

  if (cls === 'fire') {
    return (
      <svg viewBox="0 0 48 48" className={className} aria-hidden="true">
        <defs>
          <radialGradient id="hp-fire" cx="50%" cy="62%" r="55%">
            <stop offset="0%" stopColor="#fff8b0" />
            <stop offset="48%" stopColor="#ff922b" />
            <stop offset="100%" stopColor="#c92a2a" />
          </radialGradient>
        </defs>
        <path
          d="M24 6 C29 14, 37 19, 36 30 C35 38, 29 42, 24 42 C18 42, 12 37, 12 29 C12 22, 17 18, 18 13 C20 16, 21 18, 22 18 C21 13, 22 9, 24 6 Z"
          fill="url(#hp-fire)"
          stroke="#4a1504"
          strokeWidth="2.2"
          strokeLinejoin="round"
        />
        <path
          d="M24 22 C27 26, 29 29, 28 34 C27 37, 25 38, 24 38 C21 38, 19 36, 19 32 C19 28, 22 25, 24 22 Z"
          fill="#fff3bf"
        />
      </svg>
    );
  }

  if (cls === 'grass') {
    return (
      <svg viewBox="0 0 48 48" className={className} aria-hidden="true">
        <defs>
          <linearGradient id="hp-grass" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stopColor="#b2f2bb" />
            <stop offset="52%" stopColor="#40c057" />
            <stop offset="100%" stopColor="#1b5e20" />
          </linearGradient>
        </defs>
        <path
          d="M38 10 C22 10, 11 19, 11 35 C27 36, 38 25, 38 10 Z"
          fill="url(#hp-grass)"
          stroke="#143616"
          strokeWidth="2.4"
          strokeLinejoin="round"
        />
        <path d="M12 36 C19 29, 26 22, 35 13" fill="none" stroke="#e6fcf5" strokeWidth="2.4" strokeLinecap="round" />
        <path d="M20 28 L27 28 M24 23 L24 17" fill="none" stroke="#c3fae8" strokeWidth="1.8" strokeLinecap="round" />
      </svg>
    );
  }

  if (cls === 'water') {
    return (
      <svg viewBox="0 0 48 48" className={className} aria-hidden="true">
        <defs>
          <radialGradient id="hp-water" cx="42%" cy="34%" r="62%">
            <stop offset="0%" stopColor="#d0ebff" />
            <stop offset="48%" stopColor="#339af0" />
            <stop offset="100%" stopColor="#1864ab" />
          </radialGradient>
        </defs>
        <path
          d="M24 7 C24 7, 36 21, 36 30 C36 37, 30.6 42, 24 42 C17.4 42, 12 37, 12 30 C12 21, 24 7, 24 7 Z"
          fill="url(#hp-water)"
          stroke="#0b2e59"
          strokeWidth="2.4"
        />
        <path d="M18 30 C18 34, 21 37, 24 37" fill="none" stroke="#e7f5ff" strokeWidth="2.4" strokeLinecap="round" />
      </svg>
    );
  }

  if (cls === 'electric') {
    return (
      <svg viewBox="0 0 48 48" className={className} aria-hidden="true">
        <polygon
          points="27,5 12,26 22,26 19,43 36,21 26,21"
          fill="#ffe066"
          stroke="#5c3804"
          strokeWidth="2.4"
          strokeLinejoin="round"
        />
      </svg>
    );
  }

  if (cls === 'psychic') {
    return (
      <svg viewBox="0 0 48 48" className={className} aria-hidden="true">
        <path
          d="M6 24 C12 13, 36 13, 42 24 C36 35, 12 35, 6 24 Z"
          fill="#da77f2"
          stroke="#3b1254"
          strokeWidth="2.4"
        />
        <circle cx="24" cy="24" r="7.5" fill="#fff0f6" stroke="#4a146b" strokeWidth="2" />
        <circle cx="24" cy="24" r="3.5" fill="#7048e8" />
      </svg>
    );
  }

  if (cls === 'dark') {
    return (
      <svg viewBox="0 0 48 48" className={className} aria-hidden="true">
        <path
          d="M31 9 C20 10, 12 18, 12 28 C12 36, 19 41, 28 40 C22 36, 20 30, 21 23 C22 17, 26 12, 31 9 Z"
          fill="#9775fa"
          stroke="#1f1135"
          strokeWidth="2.4"
          strokeLinejoin="round"
        />
        <circle cx="32" cy="22" r="3" fill="#ffd43b" />
      </svg>
    );
  }

  if (cls === 'fighting') {
    return (
      <svg viewBox="0 0 48 48" className={className} aria-hidden="true">
        <path
          d="M14 26 L14 16 C14 13, 18 13, 18 16 L18 14 C18 11, 23 11, 23 14 L23 13 C23 10, 28 10, 28 13 L28 15 C28 12, 33 13, 33 16 L33 27 C33 34, 29 39, 23 39 C17 39, 14 34, 14 26 Z"
          fill="#ff8787"
          stroke="#4f1212"
          strokeWidth="2.4"
          strokeLinejoin="round"
        />
      </svg>
    );
  }

  if (cls === 'dragon') {
    return (
      <svg viewBox="0 0 48 48" className={className} aria-hidden="true">
        <path
          d="M12 35 C12 20, 22 10, 36 10 C32 16, 33 21, 37 25 C31 27, 29 32, 29 38 C23 36, 17 36, 12 35 Z"
          fill="#748ffc"
          stroke="#18224f"
          strokeWidth="2.4"
          strokeLinejoin="round"
        />
        <circle cx="26" cy="20" r="2.6" fill="#ffe066" />
      </svg>
    );
  }

  // Fairy / default arcane star
  return (
    <svg viewBox="0 0 48 48" className={className} aria-hidden="true">
      <polygon
        points="24,6 29,18 42,19 32,28 35,41 24,34 13,41 16,28 6,19 19,18"
        fill="#fcc2d7"
        stroke="#5e1635"
        strokeWidth="2.2"
        strokeLinejoin="round"
      />
    </svg>
  );
};
