import React, { useMemo, useState } from 'react';
import {
  getAssetsByDexId,
  type CardFinish,
  type PokemonType,
} from '../assets/manifest';
import {
  POKEMON_TYPE_META,
  type CardKeyword,
  type TypeDamagePreview,
} from './typeEffectiveness';
import './cards.css';

export interface MinionTokenData {
  entityId: string;
  cardId: string;
  name: string;
  dexId: number;
  pokemonType: PokemonType;
  finish: CardFinish;
  attack: number;
  baseAttack?: number;
  health: number;
  maxHealth: number;
  keywords?: CardKeyword[];
  taunt?: boolean;
  divineShield?: boolean;
  stealth?: boolean;
  frozen?: boolean;
  windfury?: boolean;
  poisonous?: boolean;
  lifesteal?: boolean;
  deathrattle?: boolean;
  canAttack?: boolean;
  isEnemy?: boolean;
  artworkUrl?: string;
}

export interface MinionTokenProps {
  minion: MinionTokenData;
  damagePreview?: TypeDamagePreview | null;
  highlighted?: boolean;
  targeted?: boolean;
  onPointerDown?: (minion: MinionTokenData, e: React.PointerEvent<HTMLDivElement>) => void;
  onMouseEnter?: (minion: MinionTokenData) => void;
  onMouseLeave?: (minion: MinionTokenData) => void;
  onClick?: (minion: MinionTokenData) => void;
  className?: string;
}

function resolveMinionArtwork(minion: MinionTokenData): string[] {
  if (minion.artworkUrl) {
    return [minion.artworkUrl];
  }
  const assets = getAssetsByDexId(minion.dexId);
  if (minion.finish === 'golden') {
    return [
      assets.showdownGifShiny,
      assets.officialArtworkShiny,
      assets.officialArtworkRegular,
    ];
  }
  return [assets.officialArtworkRegular, assets.showdownGifRegular];
}

export const MinionToken: React.FC<MinionTokenProps> = ({
  minion,
  damagePreview = null,
  highlighted = false,
  targeted = false,
  onPointerDown,
  onMouseEnter,
  onMouseLeave,
  onClick,
  className = '',
}) => {
  const [fallbackIndex, setFallbackIndex] = useState(0);
  const artworkChain = useMemo(() => resolveMinionArtwork(minion), [minion]);
  const artworkSrc =
    artworkChain[Math.min(fallbackIndex, artworkChain.length - 1)] ?? '';

  const kwSet = new Set(minion.keywords ?? []);
  const hasTaunt = Boolean(minion.taunt || kwSet.has('Taunt'));
  const hasDivineShield = Boolean(minion.divineShield || kwSet.has('DivineShield'));
  const hasStealth = Boolean(minion.stealth || kwSet.has('Stealth'));
  const hasFrozen = Boolean(minion.frozen || kwSet.has('Freeze'));
  const hasDeathrattle = Boolean(minion.deathrattle || kwSet.has('Deathrattle'));
  const hasPoisonous = Boolean(minion.poisonous || kwSet.has('Poisonous'));
  const hasLifesteal = Boolean(minion.lifesteal || kwSet.has('Lifesteal'));
  const hasWindfury = Boolean(minion.windfury || kwSet.has('Windfury'));

  const isGolden = minion.finish === 'golden';
  const typeMeta = POKEMON_TYPE_META[minion.pokemonType];

  const atkColor =
    minion.baseAttack !== undefined && minion.attack > minion.baseAttack
      ? '#7ce868'
      : '#ffffff';
  const hpColor =
    minion.health < minion.maxHealth
      ? '#ff8585'
      : minion.health > minion.maxHealth
        ? '#7ce868'
        : '#ffffff';

  const isLethalPreview =
    damagePreview !== null &&
    !hasDivineShield &&
    damagePreview.effectiveness !== 'Immune' &&
    damagePreview.finalDamage >= minion.health;

  const previewBadgePalette =
    damagePreview?.effectiveness === 'SuperEffective'
      ? {
          bg: 'linear-gradient(180deg, #b82918 0%, #7d150b 100%)',
          border: '#f7c85c',
          text: '#fff7e0',
        }
      : damagePreview?.effectiveness === 'NotVeryEffective'
        ? {
            bg: 'linear-gradient(180deg, #5e503f 0%, #3b3024 100%)',
            border: '#c9b186',
            text: '#f5ead6',
          }
        : damagePreview?.effectiveness === 'Immune'
          ? {
              bg: 'linear-gradient(180deg, #4b5259 0%, #2d3238 100%)',
              border: '#adb5bd',
              text: '#e9ecef',
            }
          : {
              bg: 'linear-gradient(180deg, #875a26 0%, #573714 100%)',
              border: '#dfb76c',
              text: '#fff8e6',
            };

  return (
    <div
      data-testid={`minion-token-${minion.entityId}`}
      data-entity-id={minion.entityId}
      data-pokemon-type={minion.pokemonType}
      data-finish={minion.finish}
      data-taunt={hasTaunt ? 'true' : 'false'}
      data-divine-shield={hasDivineShield ? 'true' : 'false'}
      role="button"
      tabIndex={0}
      aria-label={`${minion.name} (${minion.attack}/${minion.health}, ${minion.pokemonType}${hasTaunt ? ', Taunt' : ''}${hasDivineShield ? ', Divine Shield' : ''})`}
      className={[
        'relative flex h-[142px] w-[116px] select-none flex-col items-center justify-center transition-transform duration-150 focus:outline-none',
        minion.canAttack ? 'cursor-grab active:cursor-grabbing' : 'cursor-pointer',
        targeted ? 'scale-105 z-30' : 'hover:scale-105',
        className,
      ]
        .filter(Boolean)
        .join(' ')}
      onPointerDown={(e) => onPointerDown?.(minion, e)}
      onMouseEnter={() => onMouseEnter?.(minion)}
      onMouseLeave={() => onMouseLeave?.(minion)}
      onClick={() => onClick?.(minion)}
    >
      {/* Live Type Effectiveness Damage Preview Badge */}
      {damagePreview && (
        <div
          data-testid="damage-preview-badge"
          data-effectiveness={damagePreview.effectiveness}
          data-multiplier={damagePreview.multiplierLabel}
          className="pointer-events-none absolute -top-9 left-1/2 z-40 flex -translate-x-1/2 flex-col items-center whitespace-nowrap rounded-lg border-2 px-2.5 py-1 shadow-[0_6px_14px_rgba(16,8,2,0.75)]"
          style={{
            background: previewBadgePalette.bg,
            borderColor: previewBadgePalette.border,
            color: previewBadgePalette.text,
          }}
        >
          <div className="flex items-center gap-1.5 text-[11px] font-extrabold tracking-wide">
            <span className="rounded bg-black/30 px-1 py-[0.5px] font-mono text-[11px]">
              {damagePreview.multiplierLabel}
            </span>
            <span>
              {damagePreview.effectiveness === 'Immune'
                ? '0 DMG · IMMUNE'
                : `${damagePreview.finalDamage} DMG`}
            </span>
            {isLethalPreview && (
              <span title="Lethal damage" aria-label="Lethal">
                💀
              </span>
            )}
          </div>
          <span className="text-[9px] font-semibold uppercase tracking-wider opacity-90">
            {hasDivineShield && damagePreview.effectiveness !== 'Immune'
              ? 'Blocked by Divine Shield'
              : damagePreview.label}
          </span>
        </div>
      )}

      {/* Sculpted Hearthstone Oval Token SVG Layer */}
      <svg
        viewBox="0 0 116 142"
        className="pointer-events-none absolute inset-0 h-full w-full overflow-visible"
        aria-hidden="true"
      >
        <defs>
          <linearGradient id={`bronze-rim-${minion.entityId}`} x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stopColor={isGolden ? '#fff3a8' : '#e0c082'} />
            <stop offset="48%" stopColor={isGolden ? '#d99e26' : '#9c7138'} />
            <stop offset="100%" stopColor={isGolden ? '#85530b' : '#4a3114'} />
          </linearGradient>
          <linearGradient id={`taunt-stone-${minion.entityId}`} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="#9c9589" />
            <stop offset="50%" stopColor="#696259" />
            <stop offset="100%" stopColor="#3d3731" />
          </linearGradient>
          <radialGradient id={`divine-dome-${minion.entityId}`} cx="38%" cy="28%" r="72%">
            <stop offset="0%" stopColor="rgba(255, 249, 204, 0.72)" />
            <stop offset="55%" stopColor="rgba(247, 204, 86, 0.36)" />
            <stop offset="100%" stopColor="rgba(214, 146, 24, 0.62)" />
          </radialGradient>
          <radialGradient id={`portrait-bg-${minion.entityId}`} cx="50%" cy="38%" r="65%">
            <stop offset="0%" stopColor={isGolden ? '#fff5c8' : '#f4e6c9'} />
            <stop offset="62%" stopColor={isGolden ? '#dba846' : '#c9aa76'} />
            <stop offset="100%" stopColor={isGolden ? '#7d500d' : '#634624'} />
          </radialGradient>
        </defs>

        {/* Ready-to-attack or Target highlight ring */}
        {(minion.canAttack || highlighted || targeted) && (
          <ellipse
            cx="58"
            cy="72"
            rx="47"
            ry="59"
            fill="none"
            stroke={targeted ? '#e04f26' : '#74cf4e'}
            strokeWidth={targeted ? '4' : '3.5'}
            opacity="0.92"
          />
        )}

        {/* Pointed Hearthstone Taunt Shield */}
        {hasTaunt && (
          <g data-testid="taunt-shield">
            <path
              d="M58 4 L104 20 L102 84 C100 109, 78 128, 58 138 C38 128, 16 109, 14 84 L12 20 Z"
              fill={`url(#taunt-stone-${minion.entityId})`}
              stroke={isGolden ? '#f7dc7e' : '#c7a463'}
              strokeWidth="3"
            />
            <path
              d="M58 10 L97 24 L95 82 C93 103, 74 120, 58 129 C42 120, 23 103, 21 82 L19 24 Z"
              fill="none"
              stroke="rgba(255,244,214,0.4)"
              strokeWidth="1.4"
            />
          </g>
        )}

        {/* Sculpted Hearthstone Oval Portrait Frame */}
        <ellipse
          cx="58"
          cy="72"
          rx="42"
          ry="54"
          fill={`url(#portrait-bg-${minion.entityId})`}
          stroke={`url(#bronze-rim-${minion.entityId})`}
          strokeWidth="6"
        />
        <ellipse
          cx="58"
          cy="72"
          rx="38.5"
          ry="50.5"
          fill="none"
          stroke={isGolden ? 'rgba(255,250,214,0.8)' : 'rgba(66,40,14,0.55)'}
          strokeWidth="1.5"
        />

        {/* Frozen Frost Rim */}
        {hasFrozen && (
          <ellipse
            data-testid="frozen-overlay"
            cx="58"
            cy="72"
            rx="43"
            ry="55"
            fill="rgba(165, 216, 255, 0.25)"
            stroke="#74c0fc"
            strokeWidth="3.5"
          />
        )}
      </svg>

      {/* Oval Clipped Artwork */}
      <div
        className={[
          'relative z-[2] flex h-[96px] w-[74px] items-center justify-center overflow-hidden rounded-[50%]',
          hasStealth ? 'opacity-65 saturate-50' : '',
        ].join(' ')}
      >
        <img
          src={artworkSrc}
          alt={minion.name}
          draggable={false}
          onError={() => {
            if (fallbackIndex < artworkChain.length - 1) {
              setFallbackIndex((prev) => prev + 1);
            }
          }}
          className="max-h-[88%] max-w-[88%] object-contain drop-shadow-[0_4px_5px_rgba(24,12,4,0.45)]"
        />
        {isGolden && <div className="hs-golden-sheen" />}
      </div>

      {/* Golden Divine Shield Dome */}
      {hasDivineShield && (
        <svg
          data-testid="divine-shield-dome"
          viewBox="0 0 116 142"
          className="pointer-events-none absolute inset-0 z-10 h-full w-full overflow-visible"
          aria-hidden="true"
        >
          <ellipse
            cx="58"
            cy="72"
            rx="45"
            ry="57"
            fill={`url(#divine-dome-${minion.entityId})`}
            stroke="#ffe066"
            strokeWidth="2.8"
          />
          <path
            d="M32 36 C42 22, 66 18, 82 32"
            fill="none"
            stroke="rgba(255,252,230,0.85)"
            strokeWidth="3.5"
            strokeLinecap="round"
          />
        </svg>
      )}

      {/* Top Pokemon Type Crest Pill */}
      <span
        data-testid={`minion-type-${minion.pokemonType}`}
        className="absolute top-0.5 z-20 inline-flex items-center gap-0.5 rounded-full border px-2 py-[1px] text-[9px] font-bold uppercase tracking-wider shadow-[0_2px_4px_rgba(0,0,0,0.65)]"
        style={{
          backgroundColor: typeMeta.bg,
          borderColor: typeMeta.border,
          color: typeMeta.text,
        }}
      >
        <span aria-hidden="true">{typeMeta.crest}</span>
        <span>{typeMeta.label}</span>
      </span>

      {/* Nameplate Strip */}
      <div className="pointer-events-none absolute bottom-[18px] z-20 max-w-[94px] truncate rounded border border-[#c9a66b] bg-[#2f1d0f]/90 px-1.5 py-[0.5px] font-serif text-[9px] font-bold text-[#fff7e2] shadow">
        {minion.name}
      </div>

      {/* Keyword Micro-Emblems (Bottom Center) */}
      {(hasDeathrattle || hasPoisonous || hasLifesteal || hasWindfury) && (
        <div className="pointer-events-none absolute -bottom-1 z-20 flex items-center gap-0.5 rounded-full border border-[#c7a463] bg-[#2a1a0d] px-1.5 py-[1px] text-[10px] shadow">
          {hasDeathrattle && <span title="Deathrattle">💀</span>}
          {hasPoisonous && <span title="Poisonous">🧪</span>}
          {hasLifesteal && <span title="Lifesteal">♥</span>}
          {hasWindfury && <span title="Windfury">🌀</span>}
        </div>
      )}

      {/* Amber Attack Medallion Droplet (Bottom-Left) */}
      <div
        data-testid="minion-attack-stat"
        className="pointer-events-none absolute bottom-0 left-0.5 z-20 flex h-9 w-9 items-center justify-center"
      >
        <svg viewBox="0 0 40 40" className="h-full w-full drop-shadow-[0_2px_3px_rgba(14,7,2,0.85)]">
          <circle
            cx="20"
            cy="20"
            r="15"
            fill="#d98316"
            stroke={isGolden ? '#fff0a6' : '#5e3308'}
            strokeWidth="2.4"
          />
          <circle cx="15" cy="14" r="4" fill="#ffe599" opacity="0.45" />
        </svg>
        <span className="hs-stat-text absolute text-[15px] leading-none" style={{ color: atkColor }}>
          {minion.attack}
        </span>
      </div>

      {/* Ruby Health Teardrop Droplet (Bottom-Right) */}
      <div
        data-testid="minion-health-stat"
        className="pointer-events-none absolute bottom-0 right-0.5 z-20 flex h-9 w-9 items-center justify-center"
      >
        <svg viewBox="0 0 40 40" className="h-full w-full drop-shadow-[0_2px_3px_rgba(14,7,2,0.85)]">
          <path
            d="M20 4 C26.5 13, 33.5 19.5, 33.5 26 C33.5 33, 27.5 37.5, 20 37.5 C12.5 37.5, 6.5 33, 6.5 26 C6.5 19.5, 13.5 13, 20 4 Z"
            fill="#c92a2a"
            stroke={isGolden ? '#fff0a6' : '#571210'}
            strokeWidth="2.2"
          />
          <ellipse cx="15" cy="21" rx="2.6" ry="4.4" fill="#ffc9c9" opacity="0.45" />
        </svg>
        <span
          className="hs-stat-text absolute pt-1.5 text-[15px] leading-none"
          style={{ color: hpColor }}
        >
          {minion.health}
        </span>
      </div>
    </div>
  );
};
