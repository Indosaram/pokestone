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
      ? '#ff6b6b'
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
      title={`${minion.name} · ${minion.attack}/${minion.health} (${minion.pokemonType})`}
      className={[
        'relative flex h-[138px] w-[112px] select-none flex-col items-center justify-center transition-transform duration-150 focus:outline-none',
        minion.canAttack ? 'hs-minion-ready cursor-grab active:cursor-grabbing' : 'cursor-pointer',
        targeted ? 'scale-108 z-30' : 'hover:scale-106 hover:z-30',
        className,
      ]
        .filter(Boolean)
        .join(' ')}
      onPointerDown={(e) => onPointerDown?.(minion, e)}
      onMouseEnter={() => onMouseEnter?.(minion)}
      onMouseLeave={() => onMouseLeave?.(minion)}
      onClick={() => onClick?.(minion)}
    >
      {/* Grounded elliptical battlefield cast shadow on sandstone floor */}
      <div
        className="pointer-events-none absolute -bottom-1 left-1/2 h-[22px] w-[88px] -translate-x-1/2 rounded-[50%] bg-[#1a0d04]/60 blur-[5px]"
        aria-hidden="true"
      />

      {/* Live Type Effectiveness Damage Preview Badge (only shown on targeting hover) */}
      {damagePreview && (
        <div
          data-testid="damage-preview-badge"
          data-effectiveness={damagePreview.effectiveness}
          data-multiplier={damagePreview.multiplierLabel}
          className="pointer-events-none absolute -top-10 left-1/2 z-40 flex -translate-x-1/2 flex-col items-center whitespace-nowrap rounded-lg border-2 px-2.5 py-1 shadow-[0_6px_14px_rgba(16,8,2,0.85)]"
          style={{
            background: previewBadgePalette.bg,
            borderColor: previewBadgePalette.border,
            color: previewBadgePalette.text,
          }}
        >
          <div className="flex items-center gap-1.5 text-[11px] font-extrabold tracking-wide">
            <span className="rounded bg-black/35 px-1 py-[0.5px] font-mono text-[11px]">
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

      {/* Sculpted Blizzard Hearthstone Oval Minion Token SVG Frame */}
      <svg
        viewBox="0 0 112 138"
        className="pointer-events-none absolute inset-0 h-full w-full overflow-visible drop-shadow-[0_6px_8px_rgba(16,8,2,0.68)]"
        aria-hidden="true"
      >
        <defs>
          <linearGradient id={`bronze-rim-${minion.entityId}`} x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stopColor={isGolden ? '#fff6ba' : '#f0d8a0'} />
            <stop offset="38%" stopColor={isGolden ? '#e0a526' : '#a8834b'} />
            <stop offset="72%" stopColor={isGolden ? '#9c630c' : '#634824'} />
            <stop offset="100%" stopColor={isGolden ? '#4d2c04' : '#30200d'} />
          </linearGradient>
          <linearGradient id={`taunt-stone-${minion.entityId}`} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="#bdb6aa" />
            <stop offset="48%" stopColor="#756e64" />
            <stop offset="100%" stopColor="#38322c" />
          </linearGradient>
          <radialGradient id={`divine-dome-${minion.entityId}`} cx="38%" cy="26%" r="72%">
            <stop offset="0%" stopColor="rgba(255, 250, 214, 0.78)" />
            <stop offset="52%" stopColor="rgba(247, 204, 86, 0.34)" />
            <stop offset="100%" stopColor="rgba(214, 146, 24, 0.65)" />
          </radialGradient>
          <radialGradient id={`portrait-bg-${minion.entityId}`} cx="50%" cy="38%" r="68%">
            <stop offset="0%" stopColor={isGolden ? '#fff5c8' : typeMeta.border} stopOpacity="0.92" />
            <stop offset="58%" stopColor={isGolden ? '#c78b24' : typeMeta.bg} stopOpacity="0.96" />
            <stop offset="100%" stopColor="#1b1108" />
          </radialGradient>
        </defs>

        {/* Ready-to-attack emerald aura or red target lock ring */}
        {(minion.canAttack || highlighted || targeted) && (
          <ellipse
            cx="56"
            cy="68"
            rx="47"
            ry="59"
            fill="none"
            stroke={targeted ? '#f04a26' : '#7ae054'}
            strokeWidth={targeted ? '5' : '4.5'}
            opacity="0.96"
          />
        )}

        {/* Heavy Stone Hearthstone Taunt Heater Shield */}
        {hasTaunt && (
          <g data-testid="taunt-shield">
            <path
              d="M56 3 L103 20 L100 84 C98 109, 76 127, 56 136 C36 127, 14 109, 12 84 L9 20 Z"
              fill={`url(#taunt-stone-${minion.entityId})`}
              stroke={isGolden ? '#fae187' : '#d6b676'}
              strokeWidth="3.2"
            />
            <path
              d="M56 9 L96 24 L93 82 C91 103, 72 119, 56 127 C40 119, 21 103, 19 82 L16 24 Z"
              fill="none"
              stroke="rgba(255,246,220,0.45)"
              strokeWidth="1.4"
            />
          </g>
        )}

        {/* Outer dark bevel + Thick Sculpted Oval Frame */}
        <ellipse
          cx="56"
          cy="68"
          rx="43.5"
          ry="55.5"
          fill="#241508"
        />
        <ellipse
          cx="56"
          cy="68"
          rx="42"
          ry="54"
          fill={`url(#portrait-bg-${minion.entityId})`}
          stroke={`url(#bronze-rim-${minion.entityId})`}
          strokeWidth="6.5"
        />
        <ellipse
          cx="56"
          cy="68"
          rx="38.2"
          ry="50.2"
          fill="none"
          stroke={isGolden ? 'rgba(255,250,214,0.85)' : 'rgba(28,15,5,0.68)'}
          strokeWidth="1.8"
        />

        {/* Frozen Frost Rim */}
        {hasFrozen && (
          <ellipse
            data-testid="frozen-overlay"
            cx="56"
            cy="68"
            rx="43"
            ry="55"
            fill="rgba(165, 216, 255, 0.28)"
            stroke="#74c0fc"
            strokeWidth="3.8"
          />
        )}
      </svg>

      {/* Oval Clipped Zoomed Artwork */}
      <div
        className={[
          'relative z-[2] -mt-0.5 flex h-[98px] w-[76px] items-center justify-center overflow-hidden rounded-[50%] shadow-[inset_0_5px_12px_rgba(0,0,0,0.65)]',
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
          className="h-[104%] w-[104%] scale-110 object-contain drop-shadow-[0_4px_6px_rgba(12,6,2,0.75)]"
        />
        {isGolden && <div className="hs-golden-sheen" />}
      </div>

      {/* Golden Divine Shield Dome */}
      {hasDivineShield && (
        <svg
          data-testid="divine-shield-dome"
          viewBox="0 0 112 138"
          className="pointer-events-none absolute inset-0 z-10 h-full w-full overflow-visible"
          aria-hidden="true"
        >
          <ellipse
            cx="56"
            cy="68"
            rx="45"
            ry="57"
            fill={`url(#divine-dome-${minion.entityId})`}
            stroke="#ffe066"
            strokeWidth="3"
          />
          <path
            d="M30 34 C40 20, 64 16, 80 30"
            fill="none"
            stroke="rgba(255,252,230,0.88)"
            strokeWidth="3.6"
            strokeLinecap="round"
          />
        </svg>
      )}

      {/* Subtle Jewel Type Pip inset cleanly at top bezel (no bulky floating pill!) */}
      <span
        data-testid={`minion-type-${minion.pokemonType}`}
        title={typeMeta.label}
        className="pointer-events-none absolute top-[5px] z-20 flex h-[17px] w-[17px] items-center justify-center rounded-full border-[1.5px] text-[9px] shadow-[0_2px_4px_rgba(0,0,0,0.85)]"
        style={{
          backgroundColor: typeMeta.bg,
          borderColor: typeMeta.border,
          color: typeMeta.text,
        }}
      >
        <span aria-hidden="true">{typeMeta.crest}</span>
      </span>

      {/* Summoning Sickness Zzz indicator (friendly minion that cannot attack yet) */}
      {!minion.isEnemy && !minion.canAttack && !hasFrozen && (
        <span
          className="hs-minion-zzz pointer-events-none absolute right-2 top-3 z-25 text-[11px]"
          aria-hidden="true"
        >
          zZ
        </span>
      )}

      {/* Bottom Keyword Emblem Icons (Deathrattle, Poisonous, Lifesteal, Windfury) */}
      {(hasDeathrattle || hasPoisonous || hasLifesteal || hasWindfury) && (
        <div className="pointer-events-none absolute bottom-[6px] left-1/2 z-20 flex -translate-x-1/2 items-center gap-0.5 rounded-full border border-[#d6b26a] bg-[#211307]/95 px-1.5 py-[1px] text-[9px] shadow">
          {hasDeathrattle && <span title="Deathrattle">💀</span>}
          {hasPoisonous && <span title="Poisonous">🧪</span>}
          {hasLifesteal && <span title="Lifesteal">💗</span>}
          {hasWindfury && <span title="Windfury">🌪</span>}
        </div>
      )}

      {/* Oversized Hearthstone Gold Attack Badge (Bottom-Left) */}
      <div
        data-testid="minion-attack-badge"
        className="pointer-events-none absolute bottom-0.5 left-0.5 z-25 flex h-[36px] w-[36px] items-center justify-center"
      >
        <svg viewBox="0 0 40 40" className="absolute inset-0 h-full w-full drop-shadow-[0_3px_4px_rgba(0,0,0,0.88)]" aria-hidden="true">
          <defs>
            <radialGradient id={`atk-orb-${minion.entityId}`} cx="35%" cy="30%" r="68%">
              <stop offset="0%" stopColor="#fff3a8" />
              <stop offset="52%" stopColor="#e8a422" />
              <stop offset="100%" stopColor="#7d4306" />
            </radialGradient>
          </defs>
          <circle
            cx="20"
            cy="20"
            r="16.5"
            fill={`url(#atk-orb-${minion.entityId})`}
            stroke="#361c04"
            strokeWidth="2.8"
          />
          <circle
            cx="20"
            cy="20"
            r="13.5"
            fill="none"
            stroke="rgba(255,248,204,0.65)"
            strokeWidth="1.2"
          />
        </svg>
        <span
          className="hs-stat-text relative z-10 text-[20px] leading-none"
          style={{ color: atkColor }}
        >
          {minion.attack}
        </span>
      </div>

      {/* Oversized Hearthstone Crimson Blood-Drop Health Badge (Bottom-Right) */}
      <div
        data-testid="minion-health-badge"
        className="pointer-events-none absolute bottom-0.5 right-0.5 z-25 flex h-[40px] w-[36px] items-center justify-center"
      >
        <svg viewBox="0 0 38 44" className="absolute inset-0 h-full w-full drop-shadow-[0_3px_4px_rgba(0,0,0,0.88)]" aria-hidden="true">
          <defs>
            <radialGradient id={`hp-drop-${minion.entityId}`} cx="36%" cy="32%" r="68%">
              <stop offset="0%" stopColor="#ff7875" />
              <stop offset="48%" stopColor="#cf201a" />
              <stop offset="100%" stopColor="#5e0705" />
            </radialGradient>
          </defs>
          <path
            d="M19 2 C26 13, 35 20, 35 28 C35 36.5, 28 42, 19 42 C10 42, 3 36.5, 3 28 C3 20, 12 13, 19 2 Z"
            fill={`url(#hp-drop-${minion.entityId})`}
            stroke="#360906"
            strokeWidth="2.8"
          />
          <path
            d="M12 24 C12 20, 15 16, 17 12"
            fill="none"
            stroke="rgba(255,230,230,0.55)"
            strokeWidth="2"
            strokeLinecap="round"
          />
        </svg>
        <span
          className="hs-stat-text relative z-10 mt-2 text-[20px] leading-none"
          style={{ color: hpColor }}
        >
          {minion.health}
        </span>
      </div>
    </div>
  );
};
