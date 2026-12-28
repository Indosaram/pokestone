import React from 'react';
import type { ScreenPoint } from './HandArc';
import type { TypeDamagePreview } from './typeEffectiveness';
import './cards.css';
import { t } from '../i18n';

export interface TargetingArrowProps {
  origin: ScreenPoint;
  target: ScreenPoint;
  mode?: 'attack' | 'play';
  typeBurstActive?: boolean;
  damagePreview?: TypeDamagePreview | null;
  active?: boolean;
}

export const TargetingArrow: React.FC<TargetingArrowProps> = ({
  origin,
  target,
  mode = 'attack',
  typeBurstActive = false,
  damagePreview = null,
  active = true,
}) => {
  if (!active) {
    return null;
  }

  const dx = target.x - origin.x;
  const dy = target.y - origin.y;
  const distance = Math.hypot(dx, dy);
  if (distance < 6) {
    return null;
  }

  // Parabolic arc control point lifting upward for classic Hearthstone drag feel
  const midX = (origin.x + target.x) / 2;
  const lift = Math.min(130, Math.max(36, distance * 0.24));
  const controlY = Math.min(origin.y, target.y) - lift;

  const pathD = `M ${origin.x} ${origin.y} Q ${midX} ${controlY} ${target.x} ${target.y}`;

  // Tangent angle at t = 1 for quadratic Bezier: derivative is 2 * (P2 - P1)
  const angleRad = Math.atan2(target.y - controlY, target.x - midX);
  const angleDeg = (angleRad * 180) / Math.PI;

  const isPlayMode = mode === 'play' && !typeBurstActive;
  const primaryStroke = typeBurstActive
    ? '#e67e22'
    : isPlayMode
      ? '#49a842'
      : '#c92a2a';
  const secondaryStroke = typeBurstActive
    ? '#ffe066'
    : isPlayMode
      ? '#b2f2bb'
      : '#f7c85c';

  return (
    <div
      data-testid="targeting-arrow-overlay"
      data-mode={mode}
      data-type-burst={typeBurstActive ? 'true' : 'false'}
      className="pointer-events-none fixed inset-0 z-50 overflow-visible"
      aria-hidden="true"
    >
      <svg className="h-full w-full overflow-visible">
        <defs>
          <linearGradient id="hs-arrow-shaft-grad" gradientUnits="userSpaceOnUse" x1={origin.x} y1={origin.y} x2={target.x} y2={target.y}>
            <stop offset="0%" stopColor={primaryStroke} stopOpacity="0.4" />
            <stop offset="55%" stopColor={primaryStroke} stopOpacity="0.95" />
            <stop offset="100%" stopColor={secondaryStroke} stopOpacity="1" />
          </linearGradient>
          <filter id="hs-arrow-shadow" filterUnits="userSpaceOnUse" x="-100" y="-300" width="5000" height="5000">
            <feDropShadow dx="0" dy="3" stdDeviation="3" floodColor="#1c0d04" floodOpacity="0.65" />
          </filter>
        </defs>

        <path d={pathD} fill="none" stroke="#240c04" strokeWidth="30" strokeDasharray="17 9" className="hs-arrow-shaft" opacity="0.7" />
        <path d={pathD} fill="none" stroke="url(#hs-arrow-shaft-grad)" strokeWidth="23" strokeDasharray="17 9" className="hs-arrow-shaft" filter="url(#hs-arrow-shadow)" />
        <path d={pathD} fill="none" stroke={secondaryStroke} strokeWidth="6" strokeDasharray="17 9" className="hs-arrow-shaft" opacity="0.85" />

        <g transform={`translate(${target.x}, ${target.y}) rotate(${angleDeg})`} filter="url(#hs-arrow-shadow)">
          <path d="M14 0 L-34 -34 L-22 0 L-34 34 Z" fill={primaryStroke} stroke="#240c04" strokeWidth="9" strokeLinejoin="round" />
          <path d="M14 0 L-34 -34 L-22 0 L-34 34 Z" fill={primaryStroke} stroke={secondaryStroke} strokeWidth="3.5" strokeLinejoin="round" />
          <path d="M8 0 L-29 -27 L-19 0 Z" fill={secondaryStroke} opacity="0.45" />
        </g>
      </svg>

      {/* Optional Floating Damage Preview Tag beside Reticle */}
      {damagePreview && (
        <div
          data-testid="targeting-arrow-preview"
          className="absolute rounded-md border-2 border-[#f2c864] bg-[#361c0c]/95 px-2.5 py-1 text-xs font-bold text-[#fff6dc] shadow-lg"
          style={{
            left: target.x + 28,
            top: target.y - 26,
          }}
        >
          <span className="mr-1.5 font-mono text-[#ffd43b]">
            {damagePreview.multiplierLabel}
          </span>
          <span>
            {damagePreview.effectiveness === 'Immune'
              ? t('0 DMG (Immune)')
              : t('{0} DMG', damagePreview.finalDamage)}
          </span>
        </div>
      )}
    </div>
  );
};
