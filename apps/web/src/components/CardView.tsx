import React, { useMemo, useState } from 'react';
import {
  getAssetsByDexId,
  type CardClass,
  type CardFinish,
  type PokemonType,
  type Rarity,
} from '../assets/manifest';
import {
  HERO_CLASS_THEME,
  KEYWORD_META,
  POKEMON_TYPE_META,
  type CardKeyword,
} from './typeEffectiveness';
import './cards.css';

export type CardKind = 'Minion' | 'Spell' | 'Weapon' | 'Secret';

export interface CardViewData {
  cardId: string;
  name: string;
  dexId: number;
  heroClass: CardClass;
  pokemonType: PokemonType;
  kind: CardKind;
  rarity: Rarity;
  finish: CardFinish;
  cost: number;
  baseCost?: number;
  attack?: number;
  health?: number;
  keywords?: CardKeyword[];
  spellDamage?: number;
  text: string;
  artworkUrl?: string;
}

export interface CardViewProps {
  card: CardViewData;
  playable?: boolean;
  comboActive?: boolean;
  selected?: boolean;
  hoverable?: boolean;
  size?: 'sm' | 'md' | 'lg';
  className?: string;
  style?: React.CSSProperties;
  onClick?: (card: CardViewData, e: React.MouseEvent<HTMLDivElement>) => void;
  onPointerDown?: (card: CardViewData, e: React.PointerEvent<HTMLDivElement>) => void;
  onMouseEnter?: (card: CardViewData) => void;
  onMouseLeave?: (card: CardViewData) => void;
}

const SIZE_MAP = {
  sm: { width: 152, height: 222, scaleClass: 'text-[10px]' },
  md: { width: 184, height: 268, scaleClass: 'text-[11px]' },
  lg: { width: 216, height: 314, scaleClass: 'text-[12px]' },
} as const;

const RARITY_STYLES: Record<
  Rarity,
  { core: string; highlight: string; shadow: string; rim: string; label: string }
> = {
  Common: {
    core: '#e9ecef',
    highlight: '#ffffff',
    shadow: '#868e96',
    rim: '#b89b66',
    label: 'Common',
  },
  Rare: {
    core: '#1c7ed6',
    highlight: '#a5d8ff',
    shadow: '#0b3d91',
    rim: '#cfa85c',
    label: 'Rare',
  },
  Epic: {
    core: '#7950f2',
    highlight: '#d0bfff',
    shadow: '#3b1c8c',
    rim: '#d9b15f',
    label: 'Epic',
  },
  Legendary: {
    core: '#f08c00',
    highlight: '#ffec99',
    shadow: '#9c4200',
    rim: '#f5cf6b',
    label: 'Legendary',
  },
};

function resolveArtworkChain(card: CardViewData): string[] {
  if (card.artworkUrl) {
    return [card.artworkUrl];
  }
  const assets = getAssetsByDexId(card.dexId);
  if (card.finish === 'golden') {
    return [
      assets.showdownGifShiny,
      assets.officialArtworkShiny,
      assets.officialArtworkRegular,
    ];
  }
  return [assets.officialArtworkRegular, assets.showdownGifRegular];
}

export const CardView: React.FC<CardViewProps> = ({
  card,
  playable = false,
  comboActive = false,
  selected = false,
  hoverable = true,
  size = 'md',
  className = '',
  style,
  onClick,
  onPointerDown,
  onMouseEnter,
  onMouseLeave,
}) => {
  const [fallbackIndex, setFallbackIndex] = useState(0);
  const [hoveredKeyword, setHoveredKeyword] = useState<CardKeyword | null>(null);

  const artworkChain = useMemo(() => resolveArtworkChain(card), [card]);
  const activeArtworkUrl =
    artworkChain[Math.min(fallbackIndex, artworkChain.length - 1)] ?? '';

  const classTheme = HERO_CLASS_THEME[card.heroClass];
  const typeMeta = POKEMON_TYPE_META[card.pokemonType];
  const rarityStyle = RARITY_STYLES[card.rarity];
  const dims = SIZE_MAP[size];
  const isGolden = card.finish === 'golden';
  const isLegendary = card.rarity === 'Legendary';
  const hasCombatStats = card.kind === 'Minion' || card.kind === 'Weapon';
  const keywords = card.keywords ?? [];

  const costColor =
    card.baseCost !== undefined && card.cost < card.baseCost
      ? '#7ce868'
      : card.baseCost !== undefined && card.cost > card.baseCost
        ? '#ff7875'
        : '#ffffff';

  const frameBackground = isGolden
    ? undefined
    : `linear-gradient(160deg, ${classTheme.frameStart} 0%, ${classTheme.frameMid} 52%, ${classTheme.frameEnd} 100%)`;

  return (
    <div
      data-testid={`card-view-${card.cardId}`}
      data-card-id={card.cardId}
      data-finish={card.finish}
      data-rarity={card.rarity}
      data-hero-class={card.heroClass}
      data-pokemon-type={card.pokemonType}
      data-playable={playable ? 'true' : 'false'}
      data-combo-active={comboActive ? 'true' : 'false'}
      role="button"
      tabIndex={0}
      aria-label={`${card.name} (${isGolden ? 'Golden Shiny' : 'Normal'} ${card.rarity} ${card.pokemonType} ${card.kind}, ${card.cost} Mana)`}
      className={[
        'hs-card-root inline-block select-none focus:outline-none',
        hoverable ? 'hs-card-hoverable cursor-grab active:cursor-grabbing' : '',
        isGolden ? 'hs-card-golden' : 'hs-card-normal',
        playable ? 'hs-card-playable' : '',
        comboActive ? 'hs-card-combo' : '',
        selected ? 'scale-105 -translate-y-2 z-30' : '',
        className,
      ]
        .filter(Boolean)
        .join(' ')}
      style={{
        width: dims.width,
        height: dims.height,
        ...style,
      }}
      onClick={(e) => onClick?.(card, e)}
      onPointerDown={(e) => onPointerDown?.(card, e)}
      onMouseEnter={() => onMouseEnter?.(card)}
      onMouseLeave={() => {
        setHoveredKeyword(null);
        onMouseLeave?.(card);
      }}
    >
      {/* Legendary Dragon Crown Finial */}
      {isLegendary && (
        <svg
          data-testid="legendary-dragon-crown"
          viewBox="0 0 184 44"
          className="pointer-events-none absolute -top-5 left-0 z-20 w-full overflow-visible drop-shadow-[0_3px_4px_rgba(20,10,2,0.75)]"
          aria-hidden="true"
        >
          <defs>
            <linearGradient id={`dragon-gold-${card.cardId}`} x1="0" y1="0" x2="1" y2="1">
              <stop offset="0%" stopColor="#fff2a8" />
              <stop offset="45%" stopColor="#d99f2b" />
              <stop offset="100%" stopColor="#7a4c0b" />
            </linearGradient>
          </defs>
          <path
            d="M28 38 C36 14, 62 4, 92 4 C122 4, 148 14, 156 38 C144 26, 122 18, 92 18 C62 18, 40 26, 28 38 Z"
            fill={`url(#dragon-gold-${card.cardId})`}
            stroke="#4d2e06"
            strokeWidth="1.8"
          />
          <path
            d="M52 24 L64 6 L78 18 L92 1 L106 18 L120 6 L132 24"
            fill="none"
            stroke="#ffe88c"
            strokeWidth="2.2"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          <circle cx="92" cy="11" r="3.5" fill="#f08c00" stroke="#fff3bf" strokeWidth="1.1" />
        </svg>
      )}

      {/* Main Physical Card Shell */}
      <div
        className="hs-card-shell relative flex h-full w-full flex-col overflow-hidden p-[7px]"
        style={{
          background: frameBackground,
          border: `2.5px solid ${isGolden ? '#f7d979' : classTheme.trim}`,
        }}
      >
        {/* Inner Forged Filigree Rim */}
        <div
          className="pointer-events-none absolute inset-[3px] rounded-[11px]"
          style={{
            border: `1px solid ${isGolden ? 'rgba(255,248,204,0.8)' : classTheme.innerBevel}`,
          }}
        />

        {/* Golden (Shiny) Holographic Foil Sweep & Sparkles */}
        {isGolden && (
          <div
            data-testid="golden-holo-layer"
            className="pointer-events-none absolute inset-0 z-10 overflow-hidden rounded-[12px]"
            aria-hidden="true"
          >
            <div className="hs-golden-sheen" />
            <svg
              viewBox="0 0 24 24"
              className="hs-golden-sparkle right-3 top-4 h-4 w-4"
              style={{ animationDelay: '0s' }}
            >
              <path
                d="M12 1 L14.6 9.4 L23 12 L14.6 14.6 L12 23 L9.4 14.6 L1 12 L9.4 9.4 Z"
                fill="#fff9d6"
              />
            </svg>
            <svg
              viewBox="0 0 24 24"
              className="hs-golden-sparkle left-5 top-24 h-3 w-3"
              style={{ animationDelay: '0.9s' }}
            >
              <path
                d="M12 1 L14.6 9.4 L23 12 L14.6 14.6 L12 23 L9.4 14.6 L1 12 L9.4 9.4 Z"
                fill="#ffe57f"
              />
            </svg>
            <svg
              viewBox="0 0 24 24"
              className="hs-golden-sparkle bottom-14 right-4 h-3.5 w-3.5"
              style={{ animationDelay: '1.6s' }}
            >
              <path
                d="M12 1 L14.6 9.4 L23 12 L14.6 14.6 L12 23 L9.4 14.6 L1 12 L9.4 9.4 Z"
                fill="#fff3b0"
              />
            </svg>
          </div>
        )}

        {/* Portrait Frame */}
        <div
          className={[
            'relative mx-auto mt-1 flex w-[90%] items-center justify-center overflow-hidden border-[3px] shadow-[inset_0_4px_10px_rgba(0,0,0,0.65)]',
            card.kind === 'Minion'
              ? 'h-[47%] rounded-[48%_48%_44%_44%/50%_50%_46%_46%]'
              : card.kind === 'Spell'
                ? 'h-[45%] rounded-t-[26px] rounded-b-[10px]'
                : 'h-[45%] rounded-full',
          ].join(' ')}
          style={{
            borderColor: isGolden ? '#f6d56f' : '#c9a35d',
            background: isGolden
              ? 'radial-gradient(circle at 50% 35%, #fff5cc 0%, #e6be63 54%, #7a5210 100%)'
              : `radial-gradient(circle at 50% 38%, ${typeMeta.border}dd 0%, ${typeMeta.bg} 62%, #1a0f08 100%)`,
          }}
        >
          <img
            src={activeArtworkUrl}
            alt={card.name}
            data-testid={`card-artwork-${card.cardId}`}
            data-artwork-finish={card.finish}
            draggable={false}
            onError={() => {
              if (fallbackIndex < artworkChain.length - 1) {
                setFallbackIndex((prev) => prev + 1);
              }
            }}
            className={[
              'relative z-[2] max-h-[96%] max-w-[96%] scale-105 object-contain drop-shadow-[0_5px_6px_rgba(12,6,2,0.72)] transition-transform duration-200',
              isGolden ? 'scale-110' : '',
            ].join(' ')}
          />
          {isGolden && (
            <span
              data-testid="shiny-badge"
              className="absolute right-1.5 top-1.5 z-[3] rounded-full border border-amber-200/90 bg-amber-900/85 px-1.5 py-[1px] text-[8px] font-bold uppercase tracking-wider text-amber-100 shadow"
            >
              ★ Shiny
            </span>
          )}
        </div>

        {/* Classic Hearthstone Scrolled Name Ribbon */}
        <div
          className="relative z-10 -mt-3 mx-auto flex w-[98%] items-center justify-center rounded-md border-[1.5px] px-2 py-0.5 text-center shadow-[0_3px_5px_rgba(12,6,2,0.82)]"
          style={{
            background: isGolden
              ? 'linear-gradient(180deg, #c99224 0%, #8a5c0d 55%, #5e3b05 100%)'
              : `linear-gradient(180deg, ${classTheme.ribbon} 0%, #24170d 100%)`,
            borderColor: isGolden ? '#fae187' : '#d6b26a',
          }}
        >
          <span className="hs-banner-text truncate text-[11px] tracking-wide text-[#fff9e8]">
            {card.name}
          </span>
        </div>

        {/* Sculpted Rarity Gem Centered Below Name Ribbon */}
        <div className="relative z-10 -mt-1.5 flex justify-center">
          <svg
            data-testid="rarity-gem"
            data-rarity={card.rarity}
            viewBox="0 0 28 22"
            className="h-[17px] w-[22px] drop-shadow-[0_1px_2px_rgba(0,0,0,0.75)]"
            aria-label={`${rarityStyle.label} rarity`}
          >
            <polygon
              points="14,1 25,11 14,21 3,11"
              fill={rarityStyle.rim}
              stroke="#3b260c"
              strokeWidth="1.2"
            />
            <polygon
              points="14,3.5 22,11 14,18.5 6,11"
              fill={rarityStyle.core}
            />
            <polygon
              points="14,3.5 22,11 14,10.5"
              fill={rarityStyle.highlight}
              opacity="0.72"
            />
            <polygon
              points="14,18.5 6,11 14,11.5"
              fill={rarityStyle.shadow}
              opacity="0.65"
            />
          </svg>
        </div>

        {/* Warm Tactile Parchment Card Text Box */}
        <div
          className={[
            'hs-parchment-box relative -mt-1 flex flex-1 flex-col items-center justify-between rounded-md px-2 py-1.5 text-center leading-snug',
            dims.scaleClass,
          ].join(' ')}
        >
          {/* Keyword Pill Row with Interactive Tooltips */}
          {keywords.length > 0 && (
            <div className="flex flex-wrap items-center justify-center gap-1">
              {keywords.map((kw) => {
                const meta = KEYWORD_META[kw];
                return (
                  <button
                    key={kw}
                    type="button"
                    data-testid={`keyword-chip-${kw}`}
                    className="inline-flex items-center gap-0.5 rounded border border-amber-900/35 bg-amber-950/10 px-1 py-[0.5px] text-[9px] font-bold text-[#3d2511] transition-colors hover:bg-amber-900/20"
                    onMouseEnter={() => setHoveredKeyword(kw)}
                    onFocus={() => setHoveredKeyword(kw)}
                    onMouseLeave={() => setHoveredKeyword(null)}
                    onBlur={() => setHoveredKeyword(null)}
                    onClick={(e) => e.stopPropagation()}
                  >
                    <span aria-hidden="true">{meta.symbol}</span>
                    <span>{meta.label}</span>
                  </button>
                );
              })}
            </div>
          )}

          {/* Rules Text */}
          <p className="my-auto line-clamp-3 font-serif text-[10px] leading-[1.25] text-[#2b1a0c]">
            {card.text}
          </p>

          {/* Enamel Pokemon Type Badge */}
          <span
            data-testid={`type-badge-${card.pokemonType}`}
            className="mt-0.5 inline-flex items-center gap-1 rounded-full border px-2 py-[1px] text-[9px] font-bold uppercase tracking-wider shadow-sm"
            style={{
              backgroundColor: typeMeta.bg,
              borderColor: typeMeta.border,
              color: typeMeta.text,
            }}
          >
            <span aria-hidden="true">{typeMeta.crest}</span>
            <span>{typeMeta.label}</span>
          </span>
        </div>
      </div>

      {/* Oversized Sapphire Mana Crystal (Top-Left) */}
      <div
        data-testid="mana-crystal"
        className="pointer-events-none absolute -left-3 -top-3 z-20 flex h-11 w-11 items-center justify-center"
      >
        <svg viewBox="0 0 44 44" className="h-full w-full drop-shadow-[0_3px_5px_rgba(10,5,2,0.88)]">
          <defs>
            <linearGradient id={`mana-grad-${card.cardId}`} x1="0" y1="0" x2="0.8" y2="1">
              <stop offset="0%" stopColor="#99d6ff" />
              <stop offset="40%" stopColor="#1e88e5" />
              <stop offset="100%" stopColor="#09327a" />
            </linearGradient>
          </defs>
          <polygon
            points="22,2 38,11 38,33 22,42 6,33 6,11"
            fill={`url(#mana-grad-${card.cardId})`}
            stroke={isGolden ? '#fae187' : '#e0bd72'}
            strokeWidth="2.8"
          />
          <polygon points="22,5 34,12 22,19 10,12" fill="#d0ebff" opacity="0.52" />
        </svg>
        <span
          className="hs-stat-text absolute text-[22px] leading-none"
          style={{ color: costColor }}
        >
          {card.cost}
        </span>
      </div>

      {/* Oversized Amber Attack Medallion (Bottom-Left) */}
      {hasCombatStats && card.attack !== undefined && (
        <div
          data-testid="attack-stat"
          className="pointer-events-none absolute -bottom-2.5 -left-2.5 z-20 flex h-11 w-11 items-center justify-center"
        >
          <svg viewBox="0 0 44 44" className="h-full w-full drop-shadow-[0_3px_5px_rgba(10,5,2,0.88)]">
            <defs>
              <radialGradient id={`atk-grad-${card.cardId}`} cx="35%" cy="30%" r="70%">
                <stop offset="0%" stopColor="#fff099" />
                <stop offset="52%" stopColor="#e89b1c" />
                <stop offset="100%" stopColor="#7a3d05" />
              </radialGradient>
            </defs>
            <path
              d="M9 9 L35 35 M35 9 L9 35"
              stroke="#e6d4b3"
              strokeWidth="4"
              strokeLinecap="round"
            />
            <circle
              cx="22"
              cy="22"
              r="16"
              fill={`url(#atk-grad-${card.cardId})`}
              stroke={isGolden ? '#fff0a6' : '#4a2606'}
              strokeWidth="2.8"
            />
          </svg>
          <span className="hs-stat-text absolute text-[21px] leading-none text-white">
            {card.attack}
          </span>
        </div>
      )}

      {/* Oversized Ruby Health Teardrop (Bottom-Right) */}
      {hasCombatStats && card.health !== undefined && (
        <div
          data-testid="health-stat"
          className="pointer-events-none absolute -bottom-2.5 -right-2.5 z-20 flex h-11 w-11 items-center justify-center"
        >
          <svg viewBox="0 0 44 44" className="h-full w-full drop-shadow-[0_3px_5px_rgba(10,5,2,0.88)]">
            <defs>
              <radialGradient id={`hp-grad-${card.cardId}`} cx="36%" cy="32%" r="68%">
                <stop offset="0%" stopColor="#ff8787" />
                <stop offset="48%" stopColor="#cf201a" />
                <stop offset="100%" stopColor="#5e0705" />
              </radialGradient>
            </defs>
            <path
              d="M22 3 C29 13, 37.5 20.5, 37.5 28.5 C37.5 36.8, 30.5 42, 22 42 C13.5 42, 6.5 36.8, 6.5 28.5 C6.5 20.5, 15 13, 22 3 Z"
              fill={`url(#hp-grad-${card.cardId})`}
              stroke={isGolden ? '#fff0a6' : '#4a0d09'}
              strokeWidth="2.8"
            />
            <ellipse cx="16.5" cy="23" rx="3" ry="5" fill="#ffc9c9" opacity="0.52" />
          </svg>
          <span className="hs-stat-text absolute pt-2 text-[21px] leading-none text-white">
            {card.health}
          </span>
        </div>
      )}

      {/* Hearthstone Parchment Keyword Tooltip */}
      {hoveredKeyword && (
        <div
          role="tooltip"
          data-testid={`keyword-tooltip-${hoveredKeyword}`}
          className="pointer-events-none absolute -top-2 left-full z-50 ml-2 w-44 rounded-lg border-2 border-[#b8924f] bg-[#f4e7cb] p-2 text-left text-[#2b1a0c] shadow-[0_8px_18px_rgba(18,10,4,0.65)]"
        >
          <div className="flex items-center gap-1 font-serif text-[11px] font-bold text-[#5e2c0c]">
            <span>{KEYWORD_META[hoveredKeyword].symbol}</span>
            <span>{KEYWORD_META[hoveredKeyword].label}</span>
          </div>
          <p className="mt-0.5 font-serif text-[10px] leading-snug text-[#3d2815]">
            {KEYWORD_META[hoveredKeyword].description}
          </p>
        </div>
      )}
    </div>
  );
};
