import React from 'react';
import type { ScreenPoint } from './HandArc';
import type { TypeDamagePreview } from './typeEffectiveness';
import './cards.css';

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
          <linearGradient id="hs-arrow-shaft-grad" x1="0%" y1="0%" x2="100%" y2="0%">
            <stop offset="0%" stopColor={primaryStroke} stopOpacity="0.4" />
            <stop offset="55%" stopColor={primaryStroke} stopOpacity="0.95" />
            <stop offset="100%" stopColor={secondaryStroke} stopOpacity="1" />
          </linearGradient>
          <filter id="hs-arrow-shadow" x="-20%" y="-20%" width="140%" height="140%">
            <feDropShadow dx="0" dy="3" stdDeviation="3" floodColor="#1c0d04" floodOpacity="0.65" />
          </filter>
        </defs>

        {/* Origin Bronze Anchor Ring */}
        <circle
          cx={origin.x}
          cy={origin.y}
          r="9"
          fill={primaryStroke}
          stroke={secondaryStroke}
          strokeWidth="2.5"
          opacity="0.88"
        />

        {/* Forged Curved Arrow Outer Silhouette */}
        <path
          d={pathD}
          fill="none"
          stroke="#2b1407"
          strokeWidth="14"
          strokeLinecap="round"
          strokeDasharray="16 10"
          opacity="0.58"
        />

        {/* Forged Curved Arrow Primary Segmented Shaft */}
        <path
          d={pathD}
          fill="none"
          stroke="url(#hs-arrow-shaft-grad)"
          strokeWidth="9"
          strokeLinecap="round"
          strokeDasharray="16 10"
          filter="url(#hs-arrow-shadow)"
        />

        {/* Inner Gold Highlight Thread */}
        <path
          d={pathD}
          fill="none"
          stroke={secondaryStroke}
          strokeWidth="2.5"
          strokeLinecap="round"
          strokeDasharray="12 14"
          opacity="0.85"
        />

        {/* Sculpted Arrowhead */}
        <g transform={`translate(${target.x}, ${target.y}) rotate(${angleDeg})`}>
          <polygon
            points="6,0 -18,-13 -12,0 -18,13"
            fill={primaryStroke}
            stroke={secondaryStroke}
            strokeWidth="2.2"
            strokeLinejoin="round"
            filter="url(#hs-arrow-shadow)"
          />
        </g>

        {/* Sculpted Targeting Reticle at Cursor/Target */}
        <g transform={`translate(${target.x}, ${target.y})`}>
          <circle
            className="hs-reticle-ring"
            cx="0"
            cy="0"
            r="24"
            fill="none"
            stroke={primaryStroke}
            strokeWidth="3.2"
            strokeDasharray="10 6"
          />
          <circle
            cx="0"
            cy="0"
            r="14"
            fill="none"
            stroke={secondaryStroke}
            strokeWidth="2"
            opacity="0.92"
          />
          <line x1="-30" y1="0" x2="-17" y2="0" stroke={secondaryStroke} strokeWidth="2.6" strokeLinecap="round" />
          <line x1="17" y1="0" x2="30" y2="0" stroke={secondaryStroke} strokeWidth="2.6" strokeLinecap="round" />
          <line x1="0" y1="-30" x2="0" y2="-17" stroke={secondaryStroke} strokeWidth="2.6" strokeLinecap="round" />
          <line x1="0" y1="17" x2="0" y2="30" stroke={secondaryStroke} strokeWidth="2.6" strokeLinecap="round" />
          <circle cx="0" cy="0" r="3.5" fill={secondaryStroke} />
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
              ? '0 DMG (Immune)'
              : `${damagePreview.finalDamage} DMG`}
          </span>
        </div>
      )}
    </div>
  );
};
