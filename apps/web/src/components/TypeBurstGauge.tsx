import React from 'react';
import './cards.css';

export interface TypeBurstGaugeProps {
  charges: number;
  maxCharges?: number;
  active: boolean;
  disabled?: boolean;
  onToggle: () => void;
  className?: string;
}

/**
 * Tactile 2-charge Type Effectiveness toggle medallion.
 * Strictly enforces disabled state when `charges <= 0`.
 */
export const TypeBurstGauge: React.FC<TypeBurstGaugeProps> = ({
  charges,
  maxCharges = 2,
  active,
  disabled = false,
  onToggle,
  className = '',
}) => {
  const clampedCharges = Math.max(0, Math.min(maxCharges, Math.trunc(charges)));
  const isDepleted = clampedCharges <= 0;
  const isDisabled = disabled || isDepleted;
  const isEngaged = active && !isDepleted;

  const handleClick = () => {
    if (isDisabled) {
      return;
    }
    onToggle();
  };

  return (
    <button
      type="button"
      data-testid="type-burst-toggle"
      data-charges={clampedCharges}
      data-active={isEngaged ? 'true' : 'false'}
      disabled={isDisabled}
      aria-disabled={isDisabled}
      aria-pressed={isEngaged}
      onClick={handleClick}
      className={[
        'group relative inline-flex items-center gap-3 rounded-xl border-2 px-4 py-2.5 text-left transition-all duration-150 focus:outline-none',
        isDisabled
          ? 'cursor-not-allowed border-[#695c4e] bg-gradient-to-b from-[#453d35] to-[#2b2520] text-[#a39686] opacity-75 shadow-inner'
          : isEngaged
            ? 'hs-type-burst-active cursor-pointer border-[#fae082] bg-gradient-to-b from-[#b83f18] via-[#8c270f] to-[#591608] text-[#fff8e6]'
            : 'cursor-pointer border-[#c9a155] bg-gradient-to-b from-[#6e4923] via-[#523417] to-[#36200d] text-[#f7e7c6] shadow-[0_6px_14px_rgba(18,9,3,0.58)] hover:border-[#f0cf75] hover:brightness-110',
        className,
      ]
        .filter(Boolean)
        .join(' ')}
    >
      {/* Forged Brass Poké-Crest Medallion */}
      <svg
        viewBox="0 0 40 40"
        className="h-9 w-9 shrink-0 drop-shadow-[0_2px_3px_rgba(16,8,2,0.75)]"
        aria-hidden="true"
      >
        <defs>
          <radialGradient id="burst-medallion-bg" cx="38%" cy="32%" r="70%">
            <stop offset="0%" stopColor={isDisabled ? '#756b61' : isEngaged ? '#ffe082' : '#e6bd6c'} />
            <stop offset="65%" stopColor={isDisabled ? '#474039' : isEngaged ? '#d9480f' : '#9c6a24'} />
            <stop offset="100%" stopColor={isDisabled ? '#29241f' : '#4a2508'} />
          </radialGradient>
        </defs>
        <circle
          cx="20"
          cy="20"
          r="17.5"
          fill="url(#burst-medallion-bg)"
          stroke={isDisabled ? '#7a6f63' : '#f5d782'}
          strokeWidth="2.4"
        />
        <line
          x1="4"
          y1="20"
          x2="36"
          y2="20"
          stroke={isDisabled ? '#332d27' : '#361a06'}
          strokeWidth="2.6"
        />
        <circle
          cx="20"
          cy="20"
          r="5.5"
          fill={isDisabled ? '#544b42' : isEngaged ? '#fff3bf' : '#f5e4bd'}
          stroke="#361a06"
          strokeWidth="2"
        />
      </svg>

      {/* Text & 2-Charge Jewel Orbs */}
      <div className="flex flex-col">
        <div className="flex items-center gap-2">
          <span className="font-serif text-xs font-extrabold uppercase tracking-wider">
            {isDepleted
              ? 'Type Burst Depleted'
              : isEngaged
                ? 'Type Burst: ON'
                : 'Type Burst'}
          </span>
          <span
            data-testid="type-burst-charge-count"
            className={[
              'rounded px-1.5 py-[1px] font-mono text-[11px] font-bold',
              isDisabled
                ? 'bg-black/30 text-[#9c8f7f]'
                : isEngaged
                  ? 'bg-amber-300/25 text-[#ffe899]'
                  : 'bg-black/35 text-[#f2cf78]',
            ].join(' ')}
          >
            {clampedCharges} / {maxCharges}
          </span>
        </div>

        {/* 2 Inlaid Charge Jewels */}
        <div className="mt-1 flex items-center gap-1.5">
          {Array.from({ length: maxCharges }).map((_, index) => {
            const filled = index < clampedCharges;
            return (
              <span
                key={index}
                data-testid={`type-burst-orb-${index}`}
                data-filled={filled ? 'true' : 'false'}
                className={[
                  'inline-block h-3 w-3 rounded-full border transition-all duration-150',
                  filled
                    ? isEngaged
                      ? 'border-[#fff3bf] bg-gradient-to-br from-[#fff0a6] via-[#f08c00] to-[#c92a2a] shadow-[0_0_8px_rgba(255,212,59,0.85)]'
                      : 'border-[#f5d782] bg-gradient-to-br from-[#ffe082] via-[#d97706] to-[#9a3412] shadow-sm'
                    : 'border-[#5c5044] bg-[#211c17] shadow-inner',
                ].join(' ')}
              />
            );
          })}
          <span className="ml-1 font-serif text-[10px] opacity-85">
            {isDepleted
              ? 'No charges remaining'
              : isEngaged
                ? 'Next strike applies x2 / x0.5 / x0'
                : '2×/match · Click to arm'}
          </span>
        </div>
      </div>
    </button>
  );
};
