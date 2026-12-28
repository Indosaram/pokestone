import React, { useId, useMemo, useState } from 'react';
import {
  getAssetsByDexId,
  moveArtwork,
  type CardClass,
  type CardFinish,
  type PokemonType,
  type Rarity,
} from '../assets/manifest';
import { GameIcon, TypeIcon } from './GameIcon';
import {
  KEYWORD_META,
  POKEMON_TYPE_META,
  type CardKeyword,
} from './typeEffectiveness';
import { applySpellDamageToText } from './spellDamage';
import './cards.css';
import { t } from '../i18n';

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
  /** Localized name of the pre-evolution Pokémon this card can evolve onto. */
  evolvesFromName?: string;
  text: string;
  artworkUrl?: string;
}

export interface CardViewProps {
  card: CardViewData;
  playable?: boolean;
  comboActive?: boolean;
  /** Active friendly Spell Damage bonus (board minions + passives) for live spell/secret text boost. */
  spellDamageBonus?: number;
  /** Discounted mana cost when this card can currently evolve a friendly minion on board. */
  evolveReadyCost?: number;
  selected?: boolean;
  hoverable?: boolean;
  /** Suppresses the built-in inline keyword chip tooltip when a parent inspector renders tooltips. */
  disableKeywordTooltip?: boolean;
  /** Optional override for data-testid (defaults to `card-view-${card.cardId}`). */
  testId?: string;
  size?: 'sm' | 'md' | 'lg' | 'xl';
  className?: string;
  style?: React.CSSProperties;
  onClick?: (card: CardViewData, e: React.MouseEvent<HTMLDivElement>) => void;
  onPointerDown?: (card: CardViewData, e: React.PointerEvent<HTMLDivElement>) => void;
  onMouseEnter?: (card: CardViewData) => void;
  onMouseLeave?: (card: CardViewData) => void;
}

/** The card is drawn once at 200x292 and scaled, so every size has the same proportions. */
const CARD_W = 200;
const CARD_H = 292;

const SIZE_MAP = {
  sm: { width: 152, height: 222 },
  md: { width: 184, height: 268 },
  lg: { width: 216, height: 314 },
  xl: { width: 248, height: 362 },
} as const;

const RARITY_STYLES: Record<Rarity, { core: string; highlight: string; shadow: string }> = {
  Common: { core: '#e9ecef', highlight: '#ffffff', shadow: '#868e96' },
  Rare: { core: '#1c7ed6', highlight: '#a5d8ff', shadow: '#0b3d91' },
  Epic: { core: '#7950f2', highlight: '#d0bfff', shadow: '#3b1c8c' },
  Legendary: { core: '#f08c00', highlight: '#ffec99', shadow: '#9c4200' },
};

/** Follows the painted name banner of each frame. */
const NAME_PATH = {
  minion: 'M24 177 C70 178, 122 163, 178 167',
  spell: 'M24 177 C70 164, 130 164, 176 177',
};

/** Splits rules text so that keyword names and the evolution clause print bold in place. */
function splitRulesText(
  text: string,
  keywords: CardKeyword[],
  evolvesFromName?: string,
): Array<{ text: string; keyword?: CardKeyword; isEvolveRule?: boolean }> {
  const parts: Array<{ text: string; keyword?: CardKeyword; isEvolveRule?: boolean }> = [];
  let body = text;
  if (evolvesFromName) {
    const prefix = t('Evolves from {0}.', evolvesFromName);
    if (body.startsWith(prefix)) {
      parts.push({ text: prefix, isEvolveRule: true });
      body = body.slice(prefix.length);
    }
  }
  const missing: CardKeyword[] = [];
  const found = keywords
    .map((keyword) => ({ keyword, at: body.toLowerCase().indexOf(KEYWORD_META[keyword].label.toLowerCase()) }))
    .filter((hit) => {
      if (hit.at < 0) missing.push(hit.keyword);
      return hit.at >= 0;
    })
    .sort((a, b) => a.at - b.at);

  let cursor = 0;
  for (const { keyword, at } of found) {
    if (at < cursor) {
      missing.push(keyword);
      continue;
    }
    const end = at + KEYWORD_META[keyword].label.length;
    if (at > cursor) parts.push({ text: body.slice(cursor, at) });
    parts.push({ text: body.slice(at, end), keyword });
    cursor = end;
  }
  if (cursor < body.length) parts.push({ text: body.slice(cursor) });
  const evolvePrefix = parts[0]?.isEvolveRule ? [parts.shift()!] : [];
  const missingParts: Array<{ text: string; keyword?: CardKeyword; isEvolveRule?: boolean }> = [];
  if (evolvePrefix.length > 0 && missing.length > 0) {
    missingParts.push({ text: ' ' });
  }
  for (const keyword of missing) {
    missingParts.push({ text: `${KEYWORD_META[keyword].label}.`, keyword });
    missingParts.push({ text: ' ' });
  }
  return [...evolvePrefix, ...missingParts, ...parts];
}

function resolveArtworkChain(card: CardViewData): string[] {
  if (card.artworkUrl) {
    return [card.artworkUrl];
  }
  if (card.kind !== 'Minion') {
    return [moveArtwork(card.cardId), `/ui/types/${card.pokemonType}.webp`];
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

export const CardView: React.NamedExoticComponent<CardViewProps> = React.memo(({
  card,
  playable = false,
  comboActive = false,
  spellDamageBonus = 0,
  evolveReadyCost,
  selected = false,
  hoverable = true,
  disableKeywordTooltip = false,
  testId,
  size = 'md',
  className = '',
  style,
  onClick,
  onPointerDown,
  onMouseEnter,
  onMouseLeave,
}) => {
  const [hoveredKeyword, setHoveredKeyword] = useState<CardKeyword | null>(null);
  const [hoveredEvolveRule, setHoveredEvolveRule] = useState(false);

  const artworkChain = useMemo(
    () => resolveArtworkChain(card),
    [card.artworkUrl, card.cardId, card.dexId, card.finish, card.kind, card.pokemonType],
  );
  const artworkKey = artworkChain.join('|');
  const [fallbackState, setFallbackState] = useState<{ key: string; index: number }>({
    key: artworkKey,
    index: 0,
  });
  const fallbackIndex = fallbackState.key === artworkKey ? fallbackState.index : 0;
  const activeArtworkUrl =
    artworkChain[Math.min(fallbackIndex, artworkChain.length - 1)] ?? '';

  const typeMeta = POKEMON_TYPE_META[card.pokemonType];
  const rarityStyle = RARITY_STYLES[card.rarity];
  const dims = SIZE_MAP[size];
  const isGolden = card.finish === 'golden';
  const isLegendary = card.rarity === 'Legendary';
  const isEvolveReady = evolveReadyCost !== undefined;
  const hasCombatStats = card.kind === 'Minion' || card.kind === 'Weapon';

  const costColor =
    card.baseCost !== undefined && card.cost < card.baseCost
      ? '#7ce868'
      : card.baseCost !== undefined && card.cost > card.baseCost
        ? '#ff7875'
        : '#ffffff';

  const { rules, isSpellBoosted, renderedTextLength } = useMemo(() => {
    const baseParts = splitRulesText(card.text, card.keywords ?? [], card.evolvesFromName);
    const canBoost =
      spellDamageBonus > 0 && (card.kind === 'Spell' || card.kind === 'Secret');
    if (!canBoost) {
      return {
        rules: baseParts.map((part) => ({
          text: part.text,
          keyword: part.keyword,
          isEvolveRule: part.isEvolveRule,
          boosted: false,
        })),
        isSpellBoosted: false,
        renderedTextLength: card.text.length,
      };
    }

    let anyBoosted = false;
    let totalLen = 0;
    const expanded: Array<{
      text: string;
      keyword?: CardKeyword;
      isEvolveRule?: boolean;
      boosted?: boolean;
    }> = [];
    for (const part of baseParts) {
      if (part.keyword || part.isEvolveRule) {
        expanded.push({
          text: part.text,
          keyword: part.keyword,
          isEvolveRule: part.isEvolveRule,
        });
        totalLen += part.text.length;
        continue;
      }
      const res = applySpellDamageToText(part.text, spellDamageBonus, card.kind);
      if (res.boosted) anyBoosted = true;
      for (const seg of res.segments) {
        expanded.push({ text: seg.text, boosted: seg.boosted });
        totalLen += seg.text.length;
      }
    }
    return {
      rules: expanded,
      isSpellBoosted: anyBoosted,
      renderedTextLength: totalLen,
    };
  }, [card.evolvesFromName, card.kind, card.text, card.keywords, spellDamageBonus]);
  const uid = useId();
  const frame = card.kind === 'Minion' ? 'minion' : 'spell';

  return (
    <div
      data-testid={testId ?? `card-view-${card.cardId}`}
      data-card-id={card.cardId}
      data-finish={card.finish}
      data-rarity={card.rarity}
      data-hero-class={card.heroClass}
      data-pokemon-type={card.pokemonType}
      data-playable={playable ? 'true' : 'false'}
      data-combo-active={comboActive ? 'true' : 'false'}
      data-spell-boosted={isSpellBoosted ? 'true' : 'false'}
      data-evolve-ready={isEvolveReady ? 'true' : 'false'}
      role="button"
      tabIndex={0}
      aria-label={t('{0} ({1} {2} {3} {4}, {5} Mana)', card.name, isGolden ? t('Golden Shiny') : t('Normal##finish'), t(card.rarity), typeMeta.label, t(card.kind), card.cost)}
      className={[
        'hs-card-root inline-block select-none',
        hoverable ? 'hs-card-hoverable cursor-grab active:cursor-grabbing' : '',
        isGolden ? 'hs-card-golden' : 'hs-card-normal',
        playable ? 'hs-card-playable' : '',
        comboActive ? 'hs-card-combo' : '',
        isSpellBoosted ? 'hs-card-spell-boosted' : '',
        isEvolveReady ? 'hs-card-evolve-ready' : '',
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
        setHoveredEvolveRule(false);
        onMouseLeave?.(card);
      }}
    >
      <div
        className="hs-card-body"
        style={{ width: CARD_W, height: CARD_H, transform: `scale(${dims.width / CARD_W})` }}
      >
        <div className="hs-card-glow" aria-hidden="true" />

        <div
          className="hs-card-scene"
          data-frame={frame}
          style={{ backgroundColor: typeMeta.bg, backgroundImage: `url('/ui/types/${card.pokemonType}.webp')` }}
          aria-hidden="true"
        />

        {activeArtworkUrl && (
          <img
            src={activeArtworkUrl}
            alt=""
            data-testid={`card-artwork-${card.cardId}`}
            data-artwork-finish={card.finish}
            draggable={false}
            onError={() => {
              if (fallbackIndex < artworkChain.length - 1) {
                setFallbackState({ key: artworkKey, index: fallbackIndex + 1 });
              }
            }}
            className={
              card.kind !== 'Minion' && !card.artworkUrl
                ? 'hs-card-move'
                : isLegendary
                  ? 'hs-card-art hs-card-art--burst'
                  : 'hs-card-art'
            }
          />
        )}

        {isGolden && card.kind !== 'Minion' && (
          <div
            data-testid="golden-spell-aura"
            className="hs-card-move-golden-aura"
            aria-hidden="true"
          />
        )}

        {isSpellBoosted && (
          <div
            data-testid="spell-boosted-aura"
            className="hs-card-spell-boosted-aura"
            aria-hidden="true"
          >
            <span className="hs-spell-glint hs-spell-glint--a" />
            <span className="hs-spell-glint hs-spell-glint--b" />
          </div>
        )}

        <img
          src={`/ui/cards/${frame}-${isGolden ? 'golden' : card.heroClass}.webp`}
          alt=""
          draggable={false}
          className="hs-card-frame"
        />

        {isGolden && (
          <div data-testid="golden-holo-layer" className="hs-card-foil" aria-hidden="true">
            <div className="hs-golden-sheen" />
            <div className="hs-golden-prism" />
            <span className="hs-golden-glint hs-golden-glint--tl" />
            <span className="hs-golden-glint hs-golden-glint--tr" />
            <span className="hs-golden-glint hs-golden-glint--br" />
          </div>
        )}

        {isLegendary && (
          <img
            data-testid="legendary-dragon-crown"
            src="/ui/dragon.webp"
            alt=""
            draggable={false}
            className="hs-card-dragon"
          />
        )}

        {/* Name ribbon, rarity gem */}
        <svg viewBox="0 0 200 292" className="pointer-events-none absolute inset-0 h-full w-full overflow-visible">
          <path id={`${uid}-name`} d={NAME_PATH[frame]} fill="none" />
          <text className="hs-card-name" fontSize={card.name.length > 15 ? 13.5 : card.name.length > 11 ? 16 : 18.5}>
            <textPath href={`#${uid}-name`} startOffset="50%" textAnchor="middle">
              {card.name}
            </textPath>
          </text>
          <g data-testid="rarity-gem" data-rarity={card.rarity} transform="translate(100 191)">
            <title>{t('{0} rarity', t(card.rarity))}</title>
            <ellipse rx="12" ry="8.500" fill="#1b0d04" />
            <ellipse rx="10" ry="6.800" fill={isGolden ? '#ffe07a' : '#d9a748'} />
            <ellipse rx="7.200" ry="4.800" fill={rarityStyle.core} />
            <path d="M-7 0 A7.200 4.800 0 0 1 7 0 Z" fill={rarityStyle.highlight} opacity="0.75" />
            <path d="M-5 3 A7 4.600 0 0 0 5 3 Z" fill={rarityStyle.shadow} opacity="0.7" />
          </g>
        </svg>

        <p className="hs-card-text" data-long={renderedTextLength > 62 ? 'true' : 'false'}>
          <span>
            {rules.map((part, i) =>
              part.isEvolveRule ? (
                <b
                  key={i}
                  data-testid="evolve-rule-chip"
                  className="hs-card-evolve-chip"
                  onMouseEnter={() => {
                    setHoveredKeyword(null);
                    setHoveredEvolveRule(true);
                  }}
                  onMouseLeave={() => setHoveredEvolveRule(false)}
                >
                  {part.text}
                </b>
              ) : part.keyword ? (
                <b
                  key={i}
                  data-testid={`keyword-chip-${part.keyword}`}
                  onMouseEnter={() => {
                    setHoveredEvolveRule(false);
                    setHoveredKeyword(part.keyword ?? null);
                  }}
                  onMouseLeave={() => setHoveredKeyword(null)}
                >
                  {part.text}
                </b>
              ) : part.boosted ? (
                <em
                  key={i}
                  data-testid="spell-damage-boosted-value"
                  className="hs-spell-boosted"
                >
                  {part.text}
                </em>
              ) : (
                <React.Fragment key={i}>{part.text}</React.Fragment>
              ),
            )}
          </span>
        </p>

        {isEvolveReady && (
          <span
            data-testid="card-evolve-pill"
            className="hs-card-evolve-pill"
            onMouseEnter={() => {
              setHoveredKeyword(null);
              setHoveredEvolveRule(true);
            }}
            onMouseLeave={() => setHoveredEvolveRule(false)}
          >
            <GameIcon name="power" className="h-3.5 w-3.5 text-[#a8ffcf]" />
            <span>{t('Evolve')}</span>
            <b>{evolveReadyCost}</b>
          </span>
        )}

        <span
          data-testid={`type-badge-${card.pokemonType}`}
          className="hs-card-type"
          style={{ backgroundColor: typeMeta.bg, color: typeMeta.text }}
        >
          <TypeIcon type={card.pokemonType} className="h-3 w-3" />
          {typeMeta.label}
        </span>

        {isGolden && (
          <span data-testid="shiny-badge" title={t('Shiny')} className="hs-card-shiny">
            <GameIcon name="star" className="h-3.5 w-3.5" />
          </span>
        )}

        {/* Mana, attack and health */}
        <div data-testid="mana-crystal" className="hs-card-orb -left-[15px] -top-[13px] h-[64px] w-[57px]">
          <img src="/ui/mana.webp" alt="" draggable={false} className="absolute inset-0 h-full w-full" />
          <span className="hs-stat-text relative text-[33px]" style={{ color: costColor }}>
            {card.cost}
          </span>
        </div>

        {hasCombatStats && card.attack !== undefined && (
          <div data-testid="attack-stat" className="hs-card-orb -bottom-[15px] -left-[19px] h-[64px] w-[64px]">
            <img src="/ui/attack.webp" alt="" draggable={false} className="absolute inset-0 h-full w-full" />
            <span className="hs-stat-text relative text-[30px] text-white">{card.attack}</span>
          </div>
        )}

        {hasCombatStats && card.health !== undefined && (
          <div data-testid="health-stat" className="hs-card-orb -bottom-[11px] -right-[11px] h-[72px] w-[54px]">
            <img src="/ui/health.webp" alt="" draggable={false} className="absolute inset-0 h-full w-full" />
            <span className="hs-stat-text relative top-[8px] text-[31px] text-white">{card.health}</span>
          </div>
        )}
      </div>

      {/* Hearthstone Parchment Keyword / Evolution Tooltip */}
      {!disableKeywordTooltip && hoveredEvolveRule && card.evolvesFromName && (
        <div
          role="tooltip"
          data-testid="evolve-rule-tooltip"
          className="pk-paper pointer-events-none absolute left-full top-0 z-50 ml-4 w-56 p-3 text-left"
        >
          <p className="font-[family-name:var(--pk-display)] text-[16px] text-[#14552b]">
            {t('Evolve onto {0}', card.evolvesFromName)}
          </p>
          <p className="mt-1 text-[13.5px] font-semibold leading-snug">
            {t('Pay only the mana difference. Gains +1/+1, heals to full, unfreezes, keeps buffs, and can attack again. Can also be played normally for full mana.')}
          </p>
        </div>
      )}
      {!disableKeywordTooltip && !hoveredEvolveRule && hoveredKeyword && (
        <div
          role="tooltip"
          data-testid={`keyword-tooltip-${hoveredKeyword}`}
          className="pk-paper pointer-events-none absolute left-full top-0 z-50 ml-4 w-48 p-3 text-left"
        >
          <p className="font-[family-name:var(--pk-display)] text-[16px]">{KEYWORD_META[hoveredKeyword].label}</p>
          <p className="text-[14px] font-semibold leading-snug">{KEYWORD_META[hoveredKeyword].description}</p>
        </div>
      )}
    </div>
  );
});
CardView.displayName = 'CardView';
