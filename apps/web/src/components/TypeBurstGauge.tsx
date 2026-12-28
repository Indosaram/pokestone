import React from 'react';
import './cards.css';
import { t } from '../i18n';

export interface TypeBurstGaugeProps {
  charges: number;
  maxCharges?: number;
  active: boolean;
  disabled?: boolean;
  onToggle: (e?: React.MouseEvent<HTMLButtonElement>) => void;
  guardActive?: boolean;
  canGuard?: boolean;
  onToggleGuard?: (e?: React.MouseEvent<HTMLButtonElement>) => void;
  onGuardPointerDown?: (e: React.PointerEvent<HTMLButtonElement>) => void;
  guardButtonRef?: React.Ref<HTMLButtonElement>;
  className?: string;
}

/**
 * Tactile 2-charge Type Energy medallion supporting both offensive Type Burst (x2 on minions)
 * and defensive Type Guard (cancels enemy burst, activates resist/immune on a friendly minion).
 * Strictly enforces disabled state when `charges <= 0`.
 */
export const TypeBurstGauge: React.FC<TypeBurstGaugeProps> = ({
  charges,
  maxCharges = 2,
  active,
  disabled = false,
  onToggle,
  guardActive = false,
  canGuard = false,
  onToggleGuard,
  onGuardPointerDown,
  guardButtonRef,
  className = '',
}) => {
  const clampedCharges = Math.max(0, Math.min(maxCharges, Math.trunc(charges)));
  const isDepleted = clampedCharges <= 0;
  const isDisabled = disabled || isDepleted;
  const isEngaged = active && !isDepleted;
  const isGuardDisabled = disabled || isDepleted || !canGuard;
  const isGuardEngaged = guardActive && !isGuardDisabled;

  const handleClick = (e: React.MouseEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    if (isDisabled) {
      return;
    }
    onToggle(e);
  };

  const handleGuardClick = (e: React.MouseEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    if (isGuardDisabled || !onToggleGuard) {
      return;
    }
    onToggleGuard(e);
  };

  return (
    <div className={['inline-flex items-center gap-1.5', className].filter(Boolean).join(' ')}>
      {onToggleGuard && (
        <button
          ref={guardButtonRef}
          type="button"
          data-testid="type-guard-toggle"
          data-charges={clampedCharges}
          data-active={isGuardEngaged ? 'true' : 'false'}
          disabled={isGuardDisabled}
          aria-disabled={isGuardDisabled}
          aria-pressed={isGuardEngaged}
          title={
            isDepleted
              ? t('Type Burst Depleted (0/2)')
              : isGuardEngaged
                ? t('Type Guard Armed — Click a friendly minion to protect it')
                : t(
                    'Type Guard ({0}/{1}) — Protect a friendly minion until your next turn',
                    clampedCharges,
                    maxCharges,
                  )
          }
          onClick={handleGuardClick}
          onPointerDown={onGuardPointerDown}
          className={[
            'hs-guard-coin relative inline-flex h-[60px] w-[60px] flex-col items-center justify-center rounded-full border-2 font-[family-name:var(--pk-display)] text-[13px] leading-none transition',
            isGuardDisabled
              ? 'cursor-not-allowed border-[#5b5349] bg-[#2a231c]/85 text-[#8c8173]'
              : isGuardEngaged
                ? 'cursor-grab touch-none border-[#9de3ff] bg-gradient-to-b from-[#2b89d8] to-[#134680] text-[#effaff] shadow-[0_0_16px_rgba(86,196,255,0.9)] active:cursor-grabbing'
                : 'cursor-grab touch-none border-[#8ec6e8] bg-gradient-to-b from-[#205b8f] to-[#123354] text-[#dff3ff] hover:brightness-115 active:cursor-grabbing',
          ].join(' ')}
        >
          <span aria-hidden="true" className="text-[19px] leading-none">
            🛡
          </span>
          <span className="mt-0.5 text-[11px]">{t('Guard')}</span>
        </button>
      )}

      <button
        type="button"
        data-testid="type-burst-toggle"
        data-charges={clampedCharges}
        data-active={isEngaged ? 'true' : 'false'}
        disabled={isDisabled}
        aria-disabled={isDisabled}
        aria-pressed={isEngaged}
        title={
          isDepleted
            ? t('Type Burst Depleted (0/2)')
            : isEngaged
              ? t('Type Burst Armed — Next attack applies type multiplier (2× / 0.5× / 0×)')
              : t('Type Burst ({0}/{1}) — Click to arm', clampedCharges, maxCharges)
        }
        onClick={handleClick}
        className={[
          'hs-burst-coin group relative inline-flex h-[86px] w-[86px] items-end justify-center',
          isDisabled ? 'cursor-not-allowed' : 'cursor-pointer',
        ].join(' ')}
      >
        <span className="hs-burst-coin__art" aria-hidden="true" />

        <div className="relative mb-1 flex items-center gap-1 rounded-full bg-[#1c0f06] px-1.5 py-1 shadow-[0_0_0_2px_#b98a3a]">
          {Array.from({ length: maxCharges }).map((_, index) => {
            const filled = index < clampedCharges;
            return (
              <span
                key={index}
                data-testid={`type-burst-orb-${index}`}
                data-filled={filled ? 'true' : 'false'}
                className={[
                  'inline-block h-3 w-3 rounded-full border',
                  filled
                    ? isEngaged
                      ? 'border-[#fff3bf] bg-[#ffe066] shadow-[0_0_6px_rgba(255,224,102,0.9)]'
                      : isGuardEngaged
                        ? 'border-[#b3ecff] bg-[#4fc3f7] shadow-[0_0_6px_rgba(79,195,247,0.9)]'
                        : 'border-[#f5d782] bg-[#f08c00]'
                    : 'border-[#5c5044] bg-[#211c17]',
                ].join(' ')}
              />
            );
          })}
        </div>

        <span
          data-testid="type-burst-charge-count"
          className="absolute -right-2 -top-2 rounded-full border-2 border-[#f0cb72] bg-[#361f0d] px-1.5 py-px font-[family-name:var(--pk-display)] text-[14px] leading-tight text-[#ffe899] shadow"
        >
          {clampedCharges} / {maxCharges}
        </span>
      </button>
    </div>
  );
};
