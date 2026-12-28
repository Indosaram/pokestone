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
  locked?: boolean;
  damagePreview?: TypeDamagePreview | null;
  active?: boolean;
}

export const TargetingArrow: React.FC<TargetingArrowProps> = ({
  origin,
  target,
  mode = 'attack',
  typeBurstActive = false,
  locked = false,
  damagePreview = null,
  active = true,
}) => {
  if (!active) {
    return null;
  }

  const dx = target.x - origin.x;
  const dy = target.y - origin.y;
  const distance = Math.hypot(dx, dy);
  const showShaft = distance >= 14;

  // Parabolic arc control point lifting upward for classic Hearthstone targeting feel
  const midX = (origin.x + target.x) / 2;
  const lift = Math.min(130, Math.max(36, distance * 0.24));
  const controlY = Math.min(origin.y, target.y) - lift;

  // Tangent angle at t = 1 for quadratic Bezier: derivative is 2 * (P2 - P1)
  const angleRad = Math.atan2(target.y - controlY, target.x - midX);
  const angleDeg = (angleRad * 180) / Math.PI;
  const ux = Math.cos(angleRad);
  const uy = Math.sin(angleRad);

  const shaftEndX = target.x - ux * 20;
  const shaftEndY = target.y - uy * 20;
  const pathD = `M ${origin.x} ${origin.y} Q ${midX} ${controlY} ${shaftEndX} ${shaftEndY}`;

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

  const reticleOuterR = locked ? 24 : 20;
  const reticleInnerR = locked ? 10 : 8;
  const tickInner = locked ? 13 : 11;
  const tickOuter = locked ? 31 : 26;

  return (
    <div
      data-testid="targeting-arrow-overlay"
      data-mode={mode}
      data-type-burst={typeBurstActive ? 'true' : 'false'}
      data-locked={locked ? 'true' : 'false'}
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

        {showShaft && (
          <>
            <path d={pathD} fill="none" stroke="#240c04" strokeWidth="30" strokeDasharray="17 9" className="hs-arrow-shaft" opacity="0.7" />
            <path d={pathD} fill="none" stroke="url(#hs-arrow-shaft-grad)" strokeWidth="23" strokeDasharray="17 9" className="hs-arrow-shaft" filter="url(#hs-arrow-shadow)" />
            <path d={pathD} fill="none" stroke={secondaryStroke} strokeWidth="6" strokeDasharray="17 9" className="hs-arrow-shaft" opacity="0.85" />

            <g transform={`translate(${target.x - ux * 10}, ${target.y - uy * 10}) rotate(${angleDeg})`} filter="url(#hs-arrow-shadow)">
              <path d="M10 0 L-32 -30 L-20 0 L-32 30 Z" fill={primaryStroke} stroke="#240c04" strokeWidth="8" strokeLinejoin="round" />
              <path d="M10 0 L-32 -30 L-20 0 L-32 30 Z" fill={primaryStroke} stroke={secondaryStroke} strokeWidth="3" strokeLinejoin="round" />
              <path d="M5 0 L-27 -24 L-17 0 Z" fill={secondaryStroke} opacity="0.45" />
            </g>
          </>
        )}

        {/* Hearthstone Bullseye Crosshair Reticle (always shown immediately on target start) */}
        <g transform={`translate(${target.x}, ${target.y})`} filter="url(#hs-arrow-shadow)">
          <circle r={reticleOuterR} fill="none" stroke="#240c04" strokeWidth="8" opacity="0.8" />
          <circle r={reticleOuterR} fill="none" stroke={primaryStroke} strokeWidth="4.5" />
          <circle r={reticleOuterR} fill="none" stroke={secondaryStroke} strokeWidth="1.75" opacity={locked ? '1' : '0.85'} />
          <circle r={reticleInnerR} fill={locked ? secondaryStroke : 'none'} fillOpacity={locked ? '0.28' : '0'} stroke={secondaryStroke} strokeWidth="2.2" />
          <circle r="3" fill={secondaryStroke} />
          <line x1={0} y1={-tickOuter} x2={0} y2={-tickInner} stroke="#240c04" strokeWidth="6" strokeLinecap="round" />
          <line x1={0} y1={tickInner} x2={0} y2={tickOuter} stroke="#240c04" strokeWidth="6" strokeLinecap="round" />
          <line x1={-tickOuter} y1={0} x2={-tickInner} y2={0} stroke="#240c04" strokeWidth="6" strokeLinecap="round" />
          <line x1={tickInner} y1={0} x2={tickOuter} y2={0} stroke="#240c04" strokeWidth="6" strokeLinecap="round" />
          <line x1={0} y1={-tickOuter} x2={0} y2={-tickInner} stroke={secondaryStroke} strokeWidth="2.8" strokeLinecap="round" />
          <line x1={0} y1={tickInner} x2={0} y2={tickOuter} stroke={secondaryStroke} strokeWidth="2.8" strokeLinecap="round" />
          <line x1={-tickOuter} y1={0} x2={-tickInner} y2={0} stroke={secondaryStroke} strokeWidth="2.8" strokeLinecap="round" />
          <line x1={tickInner} y1={0} x2={tickOuter} y2={0} stroke={secondaryStroke} strokeWidth="2.8" strokeLinecap="round" />
        </g>
      </svg>

      {/* Optional Floating Damage Preview Tag beside Reticle */}
      {damagePreview && (
        <div
          data-testid="targeting-arrow-preview"
          className="absolute rounded-md border-2 border-[#f2c864] bg-[#361c0c]/95 px-2.5 py-1 text-xs font-bold text-[#fff6dc] shadow-lg"
          style={{
            left: target.x + 34,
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
