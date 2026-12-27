import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  getAssetsByDexId,
  getHeroByClass,
  getTokenById,
  type HeroClass,
  type PokemonType,
} from '../assets/manifest';
import { matchAudio, type MatchAudioEngine } from '../audio/matchAudio';
import { BattlefieldCanvas } from '../boards/BattlefieldCanvas';
import type { SlotOccupant, ToyTriggerEvent } from '../boards/boardManager';
import { BOARD_THEMES, getBoardTheme, type BoardThemeId } from '../boards/boardThemes';
import { CardView, type CardViewData } from '../components/CardView';
import { HandArc, type HandCardEntry, type ScreenPoint } from '../components/HandArc';
import { HeroPowerIcon } from '../components/HeroPowerIcon';
import { MinionToken, type MinionTokenData } from '../components/MinionToken';
import { TargetingArrow } from '../components/TargetingArrow';
import { TypeBurstGauge } from '../components/TypeBurstGauge';
import {
  POKEMON_TYPE_META,
  calculateTypeDamage,
  type CardKeyword,
  type TypeDamagePreview,
} from '../components/typeEffectiveness';
import { hydrateSession } from '../state/authStore';
import { getCatalogCard } from '../state/collectionApi';
import {
  canAttackWith,
  canEndTurn,
  canPlayCard,
  canUseHeroPower,
  matchClient,
  targetsEqual,
  validTargetsFor,
  type ActiveMatchState,
  type CardInstance,
  type GameEvent,
  type HeroState,
  type MatchClient,
  type MinionInstance,
  type PlayerId,
  type TargetRef,
  type ValidAction,
} from '../state/matchClient';
import './match.css';

export interface MatchPageProps {
  match: ActiveMatchState;
  client?: MatchClient;
  audio?: MatchAudioEngine;
  onReturnToLobby?: () => void;
}

interface HeroPowerUiMeta {
  name: string;
  description: string;
  cost: number;
  baseDamage?: number;
}

const HERO_POWER_META: Record<HeroClass, HeroPowerUiMeta> = {
  Esper: {
    name: 'Psybeam',
    description: 'Deal 1 Psychic damage to any target.',
    cost: 2,
    baseDamage: 1,
  },
  SteelRock: {
    name: 'Iron Defense',
    description: 'Gain 2 Armor.',
    cost: 2,
  },
  Fire: {
    name: 'Ember Shot',
    description: 'Deal 2 Fire damage to the enemy hero.',
    cost: 2,
    baseDamage: 2,
  },
  Electric: {
    name: 'Call Pichu',
    description: 'Summon a 1/1 Pichu token.',
    cost: 2,
  },
  Fairy: {
    name: 'Wish Heal',
    description: 'Restore 2 Health to any target.',
    cost: 2,
  },
  DarkPoison: {
    name: 'Shadow Kunai',
    description: 'Equip a 1/2 Poison Dagger weapon.',
    cost: 2,
  },
  Water: {
    name: 'Water Totem',
    description: 'Summon a random Water Totem.',
    cost: 2,
  },
  Ghost: {
    name: 'Life Drain',
    description: 'Draw a card and take 2 damage.',
    cost: 2,
  },
  Grass: {
    name: 'Vine Shift',
    description: '+1 Attack this turn and +1 Armor.',
    cost: 2,
  },
};

const KNOWN_KEYWORDS = new Set<CardKeyword>([
  'Taunt',
  'Battlecry',
  'Deathrattle',
  'DivineShield',
  'Charge',
  'Rush',
  'Windfury',
  'Stealth',
  'Lifesteal',
  'Poisonous',
  'Freeze',
  'Silence',
  'Discover',
  'Overload',
  'Combo',
  'ChooseOne',
  'SpellDamage',
  'Secret',
]);

function resolveBoardThemeId(raw: string): BoardThemeId {
  const found = BOARD_THEMES.find((t) => t.id === raw);
  return found ? found.id : BOARD_THEMES[0].id;
}

function toCardKeywords(rawKeywords: readonly string[]): CardKeyword[] {
  const result: CardKeyword[] = [];
  for (const kw of rawKeywords) {
    if (KNOWN_KEYWORDS.has(kw as CardKeyword)) {
      result.push(kw as CardKeyword);
    }
  }
  return result;
}

function resolveCardName(cardId: string): string {
  const catalog = getCatalogCard(cardId);
  if (catalog) return catalog.name;
  const token = getTokenById(cardId);
  if (token) return token.name;
  return cardId.replace(/_/g, ' ');
}

function cardInstanceToViewData(card: CardInstance): CardViewData {
  const catalog = getCatalogCard(card.card_id);
  const finish = card.finish === 'Golden' ? 'golden' : 'normal';
  if (catalog) {
    return {
      cardId: catalog.cardId,
      name: catalog.name,
      dexId: catalog.dexId,
      heroClass: catalog.heroClass,
      pokemonType: catalog.pokemonType,
      kind: catalog.kind,
      rarity: catalog.rarity,
      finish,
      cost: card.cost,
      baseCost: catalog.cost,
      attack: catalog.attack,
      health: catalog.health,
      keywords: catalog.keywords,
      spellDamage: catalog.spellDamage,
      text: catalog.text,
    };
  }
  const token = getTokenById(card.card_id);
  return {
    cardId: card.card_id,
    name: token?.name ?? resolveCardName(card.card_id),
    dexId: token?.dexId ?? 25,
    heroClass: token?.heroClass ?? 'Neutral',
    pokemonType: token?.primaryType ?? 'Normal',
    kind: 'Minion',
    rarity: 'Common',
    finish,
    cost: card.cost,
    attack: 1,
    health: 1,
    keywords: [],
    text: '',
  };
}

function cardIdToViewData(cardId: string): CardViewData {
  return cardInstanceToViewData({
    entity_id: 0,
    card_id: cardId,
    finish: 'Normal',
    cost: getCatalogCard(cardId)?.cost ?? 1,
    owner: 'P1',
  });
}

function minionToTokenData(
  m: MinionInstance,
  isEnemy: boolean,
  canAttack: boolean,
): MinionTokenData {
  const catalog = getCatalogCard(m.card_id);
  const token = getTokenById(m.card_id);
  const keywords = toCardKeywords(m.keywords);
  return {
    entityId: String(m.entity_id),
    cardId: m.card_id,
    name: catalog?.name ?? token?.name ?? resolveCardName(m.card_id),
    dexId: catalog?.dexId ?? token?.dexId ?? 25,
    pokemonType: m.pokemon_type,
    finish: m.finish === 'Golden' ? 'golden' : 'normal',
    attack: m.attack,
    baseAttack: catalog?.attack,
    health: m.health,
    maxHealth: m.max_health,
    keywords,
    taunt: keywords.includes('Taunt'),
    divineShield: m.divine_shield || keywords.includes('DivineShield'),
    stealth: m.stealth || keywords.includes('Stealth'),
    frozen: m.frozen,
    windfury: keywords.includes('Windfury'),
    poisonous: keywords.includes('Poisonous'),
    lifesteal: keywords.includes('Lifesteal'),
    deathrattle: keywords.includes('Deathrattle'),
    canAttack,
    isEnemy,
  };
}

function parseChooseOneOptions(text: string): [string, string] {
  const match = text.match(/Choose One:\s*(.+?);\s*or\s*(.+?)\.?$/i);
  if (match) {
    return [match[1].trim(), match[2].trim()];
  }
  return ['Option A', 'Option B'];
}

function extractDamageFromCardText(text: string, fallback = 2): number {
  const match = text.match(/Deal\s+(\d+)\s+/i);
  if (match) {
    const parsed = Number.parseInt(match[1], 10);
    if (Number.isFinite(parsed) && parsed > 0) return parsed;
  }
  return fallback;
}

interface ActionHistoryEntry {
  id: string;
  icon: string;
  label: string;
  detail: string;
  tone: 'play' | 'combat' | 'burst' | 'neutral';
}

function formatGameEvent(
  event: GameEvent,
  index: number,
  viewerId: PlayerId,
  opponentName: string,
): ActionHistoryEntry | null {
  const who = (pid: unknown) => (pid === viewerId ? 'You' : opponentName);

  if ('TypeBurstActivated' in event) {
    const p = event.TypeBurstActivated as {
      player: PlayerId;
      attack_type: string;
      defender_type: string;
      effectiveness: string;
    };
    const effLabel =
      p.effectiveness === 'SuperEffective'
        ? '×2 Super Effective!'
        : p.effectiveness === 'NotVeryEffective'
          ? '×0.5 Resisted'
          : p.effectiveness === 'Immune'
            ? '×0 Immune'
            : '×1 Neutral';
    return {
      id: `ev-${index}-burst`,
      icon: '⚡',
      label: `Type Burst (${effLabel})`,
      detail: `${who(p.player)}: ${p.attack_type} → ${p.defender_type}`,
      tone: 'burst',
    };
  }

  if ('CardPlayed' in event) {
    const p = event.CardPlayed as {
      player: PlayerId;
      card_id: string;
      cost_paid: number;
      type_burst_used?: boolean;
    };
    return {
      id: `ev-${index}-play`,
      icon: '🃏',
      label: `${resolveCardName(p.card_id)}`,
      detail: `${who(p.player)} played (${p.cost_paid} Mana)${p.type_burst_used ? ' · Burst' : ''}`,
      tone: p.type_burst_used ? 'burst' : 'play',
    };
  }

  if ('HeroPowerUsed' in event) {
    const p = event.HeroPowerUsed as { player: PlayerId; type_burst_used?: boolean };
    return {
      id: `ev-${index}-hp`,
      icon: '✦',
      label: 'Hero Power',
      detail: `${who(p.player)} activated Hero Power${p.type_burst_used ? ' · Burst' : ''}`,
      tone: p.type_burst_used ? 'burst' : 'play',
    };
  }

  if ('AttackDeclared' in event) {
    const p = event.AttackDeclared as {
      attacker: TargetRef;
      defender: TargetRef;
      type_burst_used?: boolean;
    };
    const targetLabel = 'Hero' in p.defender ? `${who(p.defender.Hero)} Hero` : 'Minion';
    return {
      id: `ev-${index}-atk`,
      icon: '⚔',
      label: `Attack → ${targetLabel}`,
      detail: p.type_burst_used ? 'Type Burst Strike' : 'Direct Clash',
      tone: p.type_burst_used ? 'burst' : 'combat',
    };
  }

  if ('DamageDealt' in event) {
    const p = event.DamageDealt as {
      target: TargetRef;
      amount: number;
      effectiveness?: string | null;
    };
    if (p.amount <= 0 && !p.effectiveness) return null;
    const effTag =
      p.effectiveness === 'SuperEffective'
        ? ' (×2!)'
        : p.effectiveness === 'NotVeryEffective'
          ? ' (×0.5)'
          : p.effectiveness === 'Immune'
            ? ' (Immune)'
            : '';
    const targetLabel = 'Hero' in p.target ? `${who(p.target.Hero)} Hero` : 'Minion';
    return {
      id: `ev-${index}-dmg`,
      icon: '💥',
      label: `${p.amount} DMG${effTag}`,
      detail: `Hit ${targetLabel}`,
      tone: p.effectiveness === 'SuperEffective' ? 'burst' : 'combat',
    };
  }

  if ('MinionDied' in event) {
    const p = event.MinionDied as { owner: PlayerId; card_id: string };
    return {
      id: `ev-${index}-die`,
      icon: '💀',
      label: `${resolveCardName(p.card_id)} fell`,
      detail: `${who(p.owner)}'s minion defeated`,
      tone: 'neutral',
    };
  }

  if ('SecretTriggered' in event) {
    const p = event.SecretTriggered as { owner: PlayerId; card_id: string };
    return {
      id: `ev-${index}-secret`,
      icon: '🔮',
      label: `Secret: ${resolveCardName(p.card_id)}`,
      detail: `${who(p.owner)}'s Secret triggered`,
      tone: 'play',
    };
  }

  if ('TurnStarted' in event) {
    const p = event.TurnStarted as { player: PlayerId; turn_number: number };
    return {
      id: `ev-${index}-turn`,
      icon: '⏳',
      label: `Turn ${p.turn_number}`,
      detail: `${who(p.player)}'s turn`,
      tone: 'neutral',
    };
  }

  return null;
}

type ActiveSelection =
  | {
      kind: 'card';
      handIndex: number;
      instanceId: string;
      card: CardViewData;
      chooseOneIndex: number | null;
    }
  | {
      kind: 'attacker';
      attacker: TargetRef;
      attackPower: number;
      pokemonType: PokemonType;
    }
  | {
      kind: 'hero_power';
    };

interface ActiveDragState {
  mode: 'play' | 'attack';
  origin: ScreenPoint;
  target: ScreenPoint;
  handIndex?: number;
  instanceId?: string;
  card?: CardViewData;
  attacker?: TargetRef;
  attackPower?: number;
  pokemonType?: PokemonType;
}

interface ImpactCallout {
  id: number;
  headline: string;
  multiplier: string;
  detail: string;
  tone: 'super' | 'resist' | 'immune';
}

function HeroMedallion({
  hero,
  label,
  isEnemy,
  secretCount,
  targetable,
  targeted,
  canAttack,
  damagePreview,
  onClick,
  onPointerDown,
  onMouseEnter,
  onMouseLeave,
  medallionRef,
  testId,
}: {
  hero: HeroState;
  label: string;
  isEnemy: boolean;
  secretCount: number;
  targetable: boolean;
  targeted: boolean;
  canAttack?: boolean;
  damagePreview?: TypeDamagePreview | null;
  onClick?: () => void;
  onPointerDown?: (e: React.PointerEvent<HTMLDivElement>) => void;
  onMouseEnter?: () => void;
  onMouseLeave?: () => void;
  medallionRef?: (el: HTMLDivElement | null) => void;
  testId: string;
}) {
  const heroMeta = getHeroByClass(hero.class);
  const assets = getAssetsByDexId(heroMeta?.dexId ?? 25);
  const typeMeta = POKEMON_TYPE_META[hero.primary_type];
  const heroAttack = hero.weapon ? hero.weapon.attack : 0;

  return (
    <div
      ref={medallionRef}
      data-testid={testId}
      data-targetable={targetable ? 'true' : 'false'}
      data-targeted={targeted ? 'true' : 'false'}
      role="button"
      tabIndex={0}
      aria-label={`${label} (${hero.class}, ${hero.hp}/${hero.max_hp} HP${hero.armor > 0 ? `, ${hero.armor} Armor` : ''})`}
      onClick={onClick}
      onPointerDown={onPointerDown}
      onMouseEnter={onMouseEnter}
      onMouseLeave={onMouseLeave}
      className={[
        'pkst-hero-arch relative flex h-[116px] w-[108px] shrink-0 select-none items-center justify-center',
        targetable || canAttack ? 'cursor-pointer' : 'cursor-default',
      ]
        .filter(Boolean)
        .join(' ')}
    >
      {/* Live Damage Preview Badge (only during targeting hover) */}
      {damagePreview && (
        <div
          data-testid="hero-damage-preview-badge"
          data-effectiveness={damagePreview.effectiveness}
          data-multiplier={damagePreview.multiplierLabel}
          className="pointer-events-none absolute -top-9 left-1/2 z-40 whitespace-nowrap rounded-lg border-2 border-[#f7c85c] bg-gradient-to-b from-[#b82918] to-[#7d150b] px-2.5 py-0.5 text-[10px] font-extrabold text-[#fff7e0] shadow-lg -translate-x-1/2"
        >
          <span className="mr-1 font-mono">{damagePreview.multiplierLabel}</span>
          <span>
            {damagePreview.effectiveness === 'Immune'
              ? '0 DMG · Immune'
              : `${damagePreview.finalDamage} DMG · ${damagePreview.label}`}
          </span>
        </div>
      )}

      {/* Sculpted Blizzard Cathedral-Arch Metallic Gold & Stone Frame SVG */}
      <svg
        viewBox="0 0 116 124"
        className="pointer-events-none absolute -inset-1 z-10 h-[calc(100%+8px)] w-[calc(100%+8px)] overflow-visible"
        aria-hidden="true"
      >
        <defs>
          <linearGradient id={`hero-gold-${testId}`} x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stopColor="#fff3b0" />
            <stop offset="30%" stopColor="#d99f32" />
            <stop offset="68%" stopColor="#8c5a14" />
            <stop offset="100%" stopColor="#422505" />
          </linearGradient>
        </defs>
        {(canAttack || targetable || targeted) && (
          <path
            d="M58 3 C92 3, 111 28, 111 66 L111 112 C111 117, 106 121, 100 121 L16 121 C10 121, 5 117, 5 112 L5 66 C5 28, 24 3, 58 3 Z"
            fill="none"
            stroke={targeted ? '#f04a26' : '#7ae054'}
            strokeWidth="5"
          />
        )}
        <path
          d="M58 6 C90 6, 108 30, 108 66 L108 110 C108 115, 104 118, 99 118 L17 118 C12 118, 8 115, 8 110 L8 66 C8 30, 26 6, 58 6 Z"
          fill="none"
          stroke={`url(#hero-gold-${testId})`}
          strokeWidth="8.5"
        />
        <path
          d="M58 6 C90 6, 108 30, 108 66 L108 110 C108 115, 104 118, 99 118 L17 118 C12 118, 8 115, 8 110 L8 66 C8 30, 26 6, 58 6 Z"
          fill="none"
          stroke="#2c1604"
          strokeWidth="2"
        />
        {/* Top Ornamental Keystone Crest */}
        <polygon
          points="58,0 67,10 58,18 49,10"
          fill={`url(#hero-gold-${testId})`}
          stroke="#2c1604"
          strokeWidth="1.8"
        />
        <circle cx="58" cy="10" r="3" fill={typeMeta.border} stroke="#2c1604" strokeWidth="1" />
      </svg>

      {/* Recessed Cathedral-Arch Portrait Artwork with Elemental Aura */}
      <div
        className="pkst-hero-portrait-clip relative h-[102px] w-[94px] overflow-hidden"
        style={{
          background: `radial-gradient(ellipse at 50% 38%, ${typeMeta.border}cc 0%, ${typeMeta.bg} 56%, #140b05 100%)`,
        }}
      >
        <img
          src={assets.officialArtworkRegular}
          alt={heroMeta?.pokemonName ?? hero.class}
          draggable={false}
          className="h-full w-full scale-[1.18] object-contain object-center drop-shadow-[0_6px_8px_rgba(10,4,1,0.85)]"
        />
        {hero.frozen && (
          <div
            data-testid={`${testId}-frozen`}
            className="pkst-hero-portrait-clip pointer-events-none absolute inset-0 border-2 border-[#74c0fc] bg-[#74c0fc]/30"
          />
        )}
      </div>

      {/* Active Secrets Indicator Orbs */}
      {secretCount > 0 && (
        <div
          data-testid={`${testId}-secrets`}
          title={`${secretCount} active Secret${secretCount === 1 ? '' : 's'}`}
          className="pointer-events-none absolute -top-2 -right-2 z-30 flex h-6 w-6 items-center justify-center rounded-full border-2 border-[#fae082] bg-[#5c2b82] font-black text-[11px] text-[#fff8dc] shadow-lg"
        >
          ?
        </div>
      )}

      {/* Oversized Attack Orb (Bottom-Left, when Hero has Attack) */}
      {heroAttack > 0 && (
        <div
          data-testid={`${testId}-attack`}
          className="pointer-events-none absolute -bottom-2 -left-3 z-30 flex h-9 w-9 items-center justify-center"
        >
          <svg viewBox="0 0 40 40" className="absolute inset-0 h-full w-full drop-shadow-[0_3px_5px_rgba(0,0,0,0.85)]" aria-hidden="true">
            <circle cx="20" cy="20" r="16.5" fill="#e59a1c" stroke="#361c04" strokeWidth="3" />
          </svg>
          <span className="hs-stat-text relative z-10 text-[20px] leading-none text-white">
            {heroAttack}
          </span>
        </div>
      )}

      {/* Iconic Glossy Crimson Blood-Drop Health Gem (Bottom-Right) */}
      <div
        data-testid={`${testId}-hp`}
        className="pointer-events-none absolute -bottom-2.5 -right-3.5 z-30 flex h-[46px] w-[42px] items-center justify-center"
      >
        <svg viewBox="0 0 40 46" className="absolute inset-0 h-full w-full drop-shadow-[0_4px_6px_rgba(0,0,0,0.88)]" aria-hidden="true">
          <defs>
            <radialGradient id={`hero-hp-${testId}`} cx="36%" cy="32%" r="68%">
              <stop offset="0%" stopColor="#ff7a75" />
              <stop offset="48%" stopColor="#d12019" />
              <stop offset="100%" stopColor="#5e0705" />
            </radialGradient>
          </defs>
          <path
            d="M20 2 C27 14, 37 21, 37 29.5 C37 38.5, 29.5 44, 20 44 C10.5 44, 3 38.5, 3 29.5 C3 21, 13 14, 20 2 Z"
            fill={`url(#hero-hp-${testId})`}
            stroke="#360906"
            strokeWidth="3"
          />
          <path
            d="M12.5 25 C12.5 21, 15.5 16.5, 17.5 12.5"
            fill="none"
            stroke="rgba(255,232,232,0.58)"
            strokeWidth="2.2"
            strokeLinecap="round"
          />
        </svg>
        <span className="hs-stat-text relative z-10 mt-2 text-[22px] leading-none text-white">
          {hero.hp}
        </span>
      </div>

      {/* Metallic Heater Armor Shield (Right, above Health) */}
      {hero.armor > 0 && (
        <div
          data-testid={`${testId}-armor`}
          title={`${hero.armor} Armor`}
          className="pointer-events-none absolute -right-3.5 top-8 z-30 flex h-8 w-7 items-center justify-center"
        >
          <svg viewBox="0 0 32 36" className="absolute inset-0 h-full w-full drop-shadow-[0_3px_4px_rgba(0,0,0,0.85)]" aria-hidden="true">
            <path
              d="M16 2 L30 7 L28 21 C27 28, 22 32, 16 34 C10 32, 5 28, 4 21 L2 7 Z"
              fill="#7c8a99"
              stroke="#242b33"
              strokeWidth="2.4"
            />
          </svg>
          <span className="hs-stat-text relative z-10 text-[15px] leading-none text-white">
            {hero.armor}
          </span>
        </div>
      )}

      {/* Subtle Enemy Type Burst Indicator */}
      {isEnemy && hero.type_burst_charges > 0 && (
        <span
          title={`Opponent Type Burst charges: ${hero.type_burst_charges}`}
          className="pointer-events-none absolute -left-2.5 top-3 z-20 rounded-full border border-[#f0c76e] bg-[#4a2810] px-1.5 py-[0.5px] font-mono text-[9px] font-black text-[#fae18e] shadow"
        >
          ⚡{hero.type_burst_charges}
        </span>
      )}
    </div>
  );
}

export const MatchPage: React.FC<MatchPageProps> = ({
  match,
  client = matchClient,
  audio = matchAudio,
  onReturnToLobby,
}) => {
  const viewerIdx = match.yourPlayerId === 'P1' ? 0 : 1;
  const opponentIdx = viewerIdx === 0 ? 1 : 0;
  const viewer = match.state.players[viewerIdx];
  const opponent = match.state.players[opponentIdx];

  const isMulliganPhase = match.state.phase === 'Mulligan';
  const isYourTurn =
    match.state.active_player === match.yourPlayerId &&
    match.state.phase === 'Main' &&
    !match.ended;
  const boardThemeId = useMemo(
    () => resolveBoardThemeId(match.boardTheme),
    [match.boardTheme],
  );
  const boardTheme = useMemo(() => getBoardTheme(boardThemeId), [boardThemeId]);

  const [showPerfHud, setShowPerfHud] = useState(false);
  const [isMuted, setIsMuted] = useState(() => audio.isMuted());
  const [typeBurstActive, setTypeBurstActive] = useState(false);
  const [mulliganReplace, setMulliganReplace] = useState<Set<number>>(() => new Set());
  const [selection, setSelection] = useState<ActiveSelection | null>(null);
  const [chooseOnePending, setChooseOnePending] = useState<{
    handIndex: number;
    instanceId: string;
    card: CardViewData;
    options: [string, string];
  } | null>(null);
  const [hoveredTarget, setHoveredTarget] = useState<TargetRef | null>(null);
  const [dragState, setDragState] = useState<ActiveDragState | null>(null);
  const [impactCallout, setImpactCallout] = useState<ImpactCallout | null>(null);
  const [ropeRemainingMs, setRopeRemainingMs] = useState<number | null>(null);
  const [toyToast, setToyToast] = useState<string | null>(null);

  const stageRef = useRef<HTMLDivElement | null>(null);
  const boardDropRef = useRef<HTMLDivElement | null>(null);
  const minionRefs = useRef<Record<number, HTMLDivElement | null>>({});
  const heroRefs = useRef<Record<PlayerId, HTMLDivElement | null>>({ P1: null, P2: null });
  const attackDragRef = useRef<{
    attacker: TargetRef;
    attackPower: number;
    pokemonType: PokemonType;
    origin: ScreenPoint;
    started: boolean;
  } | null>(null);
  const lastProcessedUpdateRef = useRef<number>(0);
  const endedSoundPlayedRef = useRef<string | null>(null);

  // Reset per-match UI state when matchId changes
  useEffect(() => {
    setMulliganReplace(new Set());
    setSelection(null);
    setChooseOnePending(null);
    setTypeBurstActive(false);
    setDragState(null);
    setImpactCallout(null);
    endedSoundPlayedRef.current = null;
  }, [match.matchId]);

  // Auto-disarm Type Burst when charges run out or turn ends
  useEffect(() => {
    if (viewer.hero.type_burst_charges <= 0 || !isYourTurn) {
      setTypeBurstActive(false);
    }
  }, [viewer.hero.type_burst_charges, isYourTurn]);

  // Clear selection whenever turn changes or match ends
  useEffect(() => {
    if (!isYourTurn) {
      setSelection(null);
      setChooseOnePending(null);
      setDragState(null);
    }
  }, [isYourTurn]);

  // Sync mute state
  useEffect(() => {
    return audio.subscribe(() => setIsMuted(audio.isMuted()));
  }, [audio]);

  // Burning 15s Turn Rope countdown ticker
  useEffect(() => {
    if (!match.rope) {
      setRopeRemainingMs(null);
      return;
    }
    const update = () => {
      if (!match.rope) return;
      const elapsed = Date.now() - match.rope.receivedAt;
      setRopeRemainingMs(Math.max(0, match.rope.remainingMs - elapsed));
    };
    update();
    const timer = window.setInterval(update, 200);
    return () => window.clearInterval(timer);
  }, [match.rope]);

  // Process newly arrived server GameEvents for SFX & Super Effective impact callout
  useEffect(() => {
    if (
      match.lastUpdatedAt === lastProcessedUpdateRef.current ||
      match.lastEvents.length === 0
    ) {
      return;
    }
    lastProcessedUpdateRef.current = match.lastUpdatedAt;

    let playedSuper = false;
    let playedAttack = false;
    let playedSummon = false;
    let playedCard = false;
    let playedHeroPower = false;

    for (const ev of match.lastEvents) {
      if ('TypeBurstActivated' in ev) {
        const p = ev.TypeBurstActivated as {
          attack_type: string;
          defender_type: string;
          effectiveness: string;
        };
        if (p.effectiveness === 'SuperEffective') {
          setImpactCallout({
            id: match.lastUpdatedAt,
            headline: 'SUPER EFFECTIVE!',
            multiplier: '×2',
            detail: `${p.attack_type} crushes ${p.defender_type}`,
            tone: 'super',
          });
          if (!playedSuper) {
            audio.playSuperEffective();
            playedSuper = true;
          }
        } else if (p.effectiveness === 'NotVeryEffective') {
          setImpactCallout({
            id: match.lastUpdatedAt,
            headline: 'NOT VERY EFFECTIVE',
            multiplier: '×0.5',
            detail: `${p.attack_type} resisted by ${p.defender_type}`,
            tone: 'resist',
          });
        } else if (p.effectiveness === 'Immune') {
          setImpactCallout({
            id: match.lastUpdatedAt,
            headline: 'IMMUNE!',
            multiplier: '×0',
            detail: `${p.defender_type} is immune to ${p.attack_type}`,
            tone: 'immune',
          });
        }
      } else if ('DamageDealt' in ev) {
        const p = ev.DamageDealt as { effectiveness?: string | null; amount: number };
        if (p.effectiveness === 'SuperEffective' && !playedSuper) {
          setImpactCallout({
            id: match.lastUpdatedAt,
            headline: 'SUPER EFFECTIVE!',
            multiplier: '×2',
            detail: `${p.amount} Type Burst Damage!`,
            tone: 'super',
          });
          audio.playSuperEffective();
          playedSuper = true;
        } else if (!playedAttack && p.amount > 0) {
          audio.playAttackHit();
          playedAttack = true;
        }
      } else if ('MinionSummoned' in ev && !playedSummon) {
        audio.playSummonThud();
        playedSummon = true;
      } else if ('CardPlayed' in ev && !playedCard) {
        audio.playCardFlip();
        playedCard = true;
      } else if ('HeroPowerUsed' in ev && !playedHeroPower) {
        audio.playHeroPower();
        playedHeroPower = true;
      } else if ('TurnStarted' in ev) {
        const p = ev.TurnStarted as { player: PlayerId };
        if (p.player === match.yourPlayerId) {
          audio.playTurnStart();
        }
      }
    }
  }, [audio, match.lastEvents, match.lastUpdatedAt, match.yourPlayerId]);

  // Auto-clear impact callout after animation completes
  useEffect(() => {
    if (!impactCallout) return;
    const t = window.setTimeout(() => setImpactCallout(null), 1950);
    return () => window.clearTimeout(t);
  }, [impactCallout]);

  // Play Victory / Defeat fanfare once on match end
  useEffect(() => {
    if (!match.ended) return;
    if (endedSoundPlayedRef.current === match.matchId) return;
    endedSoundPlayedRef.current = match.matchId;
    if (match.ended.winner === match.yourPlayerId) {
      audio.playVictoryFanfare();
    } else {
      audio.playDefeatFanfare();
    }
  }, [audio, match.ended, match.matchId, match.yourPlayerId]);

  // Sync active board minions & heroes into the single shared WebGL2 BattlefieldCanvas (<=16 rigs)
  const boardOccupants = useMemo<SlotOccupant[]>(() => {
    const oppHeroMeta = getHeroByClass(opponent.hero.class);
    const myHeroMeta = getHeroByClass(viewer.hero.class);
    const occupants: SlotOccupant[] = [
      {
        slotId: 'opponent-hero',
        dexId: oppHeroMeta?.dexId ?? 150,
        name: oppHeroMeta?.pokemonName ?? opponent.hero.class,
        finish: 'normal',
      },
      {
        slotId: 'player-hero',
        dexId: myHeroMeta?.dexId ?? 6,
        name: myHeroMeta?.pokemonName ?? viewer.hero.class,
        finish: 'normal',
      },
    ];
    opponent.board.slice(0, 7).forEach((m, idx) => {
      const cat = getCatalogCard(m.card_id);
      const tok = getTokenById(m.card_id);
      occupants.push({
        slotId: `opponent-${idx}` as SlotOccupant['slotId'],
        dexId: cat?.dexId ?? tok?.dexId ?? 25,
        name: cat?.name ?? tok?.name ?? m.card_id,
        finish: m.finish === 'Golden' ? 'golden' : 'normal',
      });
    });
    viewer.board.slice(0, 7).forEach((m, idx) => {
      const cat = getCatalogCard(m.card_id);
      const tok = getTokenById(m.card_id);
      occupants.push({
        slotId: `player-${idx}` as SlotOccupant['slotId'],
        dexId: cat?.dexId ?? tok?.dexId ?? 25,
        name: cat?.name ?? tok?.name ?? m.card_id,
        finish: m.finish === 'Golden' ? 'golden' : 'normal',
      });
    });
    return occupants;
  }, [opponent.board, opponent.hero.class, viewer.board, viewer.hero.class]);

  // Hand entries mapped from authoritative viewer.hand + validActions
  const handEntries = useMemo<HandCardEntry[]>(() => {
    const hand = viewer.hand ?? [];
    return hand.map((cardInst, idx) => {
      const cardView = cardInstanceToViewData(cardInst);
      const playable = isYourTurn && canPlayCard(match.validActions, idx);
      const comboActive =
        playable &&
        viewer.cards_played_this_turn > 0 &&
        Boolean(cardView.keywords?.includes('Combo'));
      return {
        instanceId: `hand-${cardInst.entity_id}-${idx}`,
        card: cardView,
        playable,
        comboActive,
      };
    });
  }, [isYourTurn, match.validActions, viewer.cards_played_this_turn, viewer.hand]);

  const viewerSpellDamage = useMemo(
    () => viewer.board.reduce((sum, m) => sum + (m.spell_damage ?? 0), 0),
    [viewer.board],
  );

  // Valid targets for the currently selected card / attacker / hero power
  const validTargets = useMemo<TargetRef[]>(() => {
    if (!isYourTurn) return [];
    if (dragState?.mode === 'attack' && dragState.attacker) {
      return validTargetsFor(match.validActions, {
        kind: 'attack',
        attacker: dragState.attacker,
      });
    }
    if (!selection) return [];
    if (selection.kind === 'card') {
      return validTargetsFor(match.validActions, {
        kind: 'play_card',
        handIndex: selection.handIndex,
        chooseOneIndex: selection.chooseOneIndex ?? undefined,
      });
    }
    if (selection.kind === 'attacker') {
      return validTargetsFor(match.validActions, {
        kind: 'attack',
        attacker: selection.attacker,
      });
    }
    if (selection.kind === 'hero_power') {
      return validTargetsFor(match.validActions, { kind: 'hero_power' });
    }
    return [];
  }, [dragState, isYourTurn, match.validActions, selection]);

  const isTargetValid = useCallback(
    (target: TargetRef): boolean => validTargets.some((t) => targetsEqual(t, target)),
    [validTargets],
  );

  // Helper to check if a given action supports Type Burst according to server validActions
  const canBurstForAction = useCallback(
    (predicate: (va: ValidAction) => boolean): boolean => {
      if (!typeBurstActive || viewer.hero.type_burst_charges <= 0) return false;
      const found = match.validActions.find(predicate);
      return Boolean(found?.can_apply_type_effectiveness);
    },
    [match.validActions, typeBurstActive, viewer.hero.type_burst_charges],
  );

  // Execute PlayCard action cleanly
  const dispatchPlayCard = useCallback(
    (
      handIndex: number,
      target: TargetRef | null,
      chooseOneIndex: number | null,
    ) => {
      const matching = match.validActions.find(
        (va) =>
          'PlayCard' in va.action &&
          va.action.PlayCard.hand_index === handIndex &&
          (chooseOneIndex === null || va.action.PlayCard.choose_one_index === chooseOneIndex) &&
          (target === null
            ? va.action.PlayCard.target === null
            : targetsEqual(va.action.PlayCard.target, target)),
      );
      if (!matching || !('PlayCard' in matching.action)) {
        return false;
      }
      const useBurst =
        typeBurstActive &&
        viewer.hero.type_burst_charges > 0 &&
        matching.can_apply_type_effectiveness;

      client.sendAction({
        PlayCard: {
          player: match.yourPlayerId,
          hand_index: handIndex,
          target,
          position: matching.action.PlayCard.position,
          choose_one_index: matching.action.PlayCard.choose_one_index,
          apply_type_effectiveness: useBurst,
        },
      });
      if (useBurst) setTypeBurstActive(false);
      setSelection(null);
      setChooseOnePending(null);
      return true;
    },
    [client, match.validActions, match.yourPlayerId, typeBurstActive, viewer.hero.type_burst_charges],
  );

  // Execute Attack action cleanly
  const dispatchAttack = useCallback(
    (attacker: TargetRef, defender: TargetRef) => {
      const useBurst = canBurstForAction(
        (va) =>
          'Attack' in va.action &&
          targetsEqual(va.action.Attack.attacker, attacker) &&
          targetsEqual(va.action.Attack.defender, defender),
      );
      const sent = client.sendAction({
        Attack: {
          player: match.yourPlayerId,
          attacker,
          defender,
          apply_type_effectiveness: useBurst,
        },
      });
      if (sent && useBurst) {
        setTypeBurstActive(false);
      }
      setSelection(null);
      return sent;
    },
    [canBurstForAction, client, match.yourPlayerId],
  );

  // Execute UseHeroPower cleanly
  const dispatchHeroPower = useCallback(
    (target: TargetRef | null) => {
      const useBurst = canBurstForAction(
        (va) =>
          'UseHeroPower' in va.action &&
          (target === null
            ? va.action.UseHeroPower.target === null
            : targetsEqual(va.action.UseHeroPower.target, target)),
      );
      const sent = client.sendAction({
        UseHeroPower: {
          player: match.yourPlayerId,
          target,
          apply_type_effectiveness: useBurst,
        },
      });
      if (sent && useBurst) {
        setTypeBurstActive(false);
      }
      setSelection(null);
      return sent;
    },
    [canBurstForAction, client, match.yourPlayerId],
  );

  // Begin playing a card from hand (handles Choose One, Targeted, or Non-Targeted)
  const beginPlayHandIndex = useCallback(
    (handIndex: number, entry: HandCardEntry, immediateIfUntargeted: boolean) => {
      if (!isYourTurn || !entry.playable) return;
      const playActions = match.validActions.filter(
        (va): va is ValidAction & { action: { PlayCard: Extract<ValidAction['action'], { PlayCard: unknown }>['PlayCard'] } } =>
          'PlayCard' in va.action && va.action.PlayCard.hand_index === handIndex,
      );
      if (playActions.length === 0) return;

      // Check for Choose One (multiple distinct choose_one_index values)
      const chooseIndices = new Set<number>();
      for (const pa of playActions) {
        if (pa.action.PlayCard.choose_one_index !== null) {
          chooseIndices.add(pa.action.PlayCard.choose_one_index);
        }
      }
      if (chooseIndices.size >= 2) {
        setChooseOnePending({
          handIndex,
          instanceId: entry.instanceId,
          card: entry.card,
          options: parseChooseOneOptions(entry.card.text),
        });
        setSelection(null);
        return;
      }

      const targets = validTargetsFor(match.validActions, {
        kind: 'play_card',
        handIndex,
      });
      if (targets.length > 0) {
        setSelection({
          kind: 'card',
          handIndex,
          instanceId: entry.instanceId,
          card: entry.card,
          chooseOneIndex: null,
        });
        return;
      }

      if (immediateIfUntargeted) {
        dispatchPlayCard(handIndex, null, null);
      } else {
        setSelection({
          kind: 'card',
          handIndex,
          instanceId: entry.instanceId,
          card: entry.card,
          chooseOneIndex: null,
        });
      }
    },
    [dispatchPlayCard, isYourTurn, match.validActions],
  );

  // Handle clicking a target (minion or hero)
  const handleTargetClick = useCallback(
    (target: TargetRef) => {
      if (!selection || !isTargetValid(target)) return;
      if (selection.kind === 'attacker') {
        dispatchAttack(selection.attacker, target);
      } else if (selection.kind === 'card') {
        dispatchPlayCard(selection.handIndex, target, selection.chooseOneIndex);
      } else if (selection.kind === 'hero_power') {
        dispatchHeroPower(target);
      }
    },
    [dispatchAttack, dispatchHeroPower, dispatchPlayCard, isTargetValid, selection],
  );

  // Global pointer tracking for drag-to-attack from friendly minions / hero
  useEffect(() => {
    const handlePointerMove = (e: PointerEvent) => {
      const cur = attackDragRef.current;
      if (!cur) return;
      const point = { x: e.clientX, y: e.clientY };
      if (!cur.started && Math.hypot(point.x - cur.origin.x, point.y - cur.origin.y) >= 8) {
        cur.started = true;
      }
      if (cur.started) {
        setDragState({
          mode: 'attack',
          origin: cur.origin,
          target: point,
          attacker: cur.attacker,
          attackPower: cur.attackPower,
          pokemonType: cur.pokemonType,
        });
      }
    };

    const handlePointerUp = (e: PointerEvent) => {
      const cur = attackDragRef.current;
      if (!cur) return;
      attackDragRef.current = null;
      if (cur.started) {
        // Check if dropped on an enemy minion or opponent hero
        let droppedTarget: TargetRef | null = null;
        for (const enemy of opponent.board) {
          const el = minionRefs.current[enemy.entity_id];
          if (!el) continue;
          const r = el.getBoundingClientRect();
          if (
            e.clientX >= r.left &&
            e.clientX <= r.right &&
            e.clientY >= r.top &&
            e.clientY <= r.bottom
          ) {
            droppedTarget = { Minion: enemy.entity_id };
            break;
          }
        }
        if (!droppedTarget) {
          const oppHeroEl = heroRefs.current[opponent.id];
          if (oppHeroEl) {
            const r = oppHeroEl.getBoundingClientRect();
            if (
              e.clientX >= r.left &&
              e.clientX <= r.right &&
              e.clientY >= r.top &&
              e.clientY <= r.bottom
            ) {
              droppedTarget = { Hero: opponent.id };
            }
          }
        }
        if (droppedTarget) {
          const allowed = validTargetsFor(match.validActions, {
            kind: 'attack',
            attacker: cur.attacker,
          });
          if (allowed.some((t) => targetsEqual(t, droppedTarget))) {
            dispatchAttack(cur.attacker, droppedTarget);
          }
        }
        setDragState(null);
      }
    };

    window.addEventListener('pointermove', handlePointerMove);
    window.addEventListener('pointerup', handlePointerUp);
    window.addEventListener('pointercancel', handlePointerUp);
    return () => {
      window.removeEventListener('pointermove', handlePointerMove);
      window.removeEventListener('pointerup', handlePointerUp);
      window.removeEventListener('pointercancel', handlePointerUp);
    };
  }, [dispatchAttack, match.validActions, opponent.board, opponent.id]);

  // Compute live Type Effectiveness preview for any enemy target
  const getDamagePreviewForTarget = useCallback(
    (target: TargetRef, defenderType: PokemonType): TypeDamagePreview | null => {
      if (!typeBurstActive || viewer.hero.type_burst_charges <= 0) {
        return null;
      }
      // Active drag attacker
      if (dragState?.mode === 'attack' && dragState.pokemonType && dragState.attackPower !== undefined) {
        return calculateTypeDamage(dragState.attackPower, dragState.pokemonType, defenderType, 0);
      }
      // Active selection
      if (selection?.kind === 'attacker') {
        if (!isTargetValid(target)) return null;
        return calculateTypeDamage(selection.attackPower, selection.pokemonType, defenderType, 0);
      }
      if (selection?.kind === 'card') {
        if (!isTargetValid(target)) return null;
        const base =
          selection.card.kind === 'Spell'
            ? extractDamageFromCardText(selection.card.text, 2)
            : extractDamageFromCardText(selection.card.text, selection.card.attack ?? 1);
        const bonus = selection.card.kind === 'Spell' ? viewerSpellDamage : 0;
        return calculateTypeDamage(base, selection.card.pokemonType, defenderType, bonus);
      }
      if (selection?.kind === 'hero_power') {
        if (!isTargetValid(target)) return null;
        const hpMeta = HERO_POWER_META[viewer.hero.class];
        if (!hpMeta.baseDamage) return null;
        return calculateTypeDamage(hpMeta.baseDamage, viewer.hero.primary_type, defenderType, 0);
      }
      // Default preview when Type Burst is armed: use first attackable friendly minion or hero power
      const firstAttacker = viewer.board.find((m) =>
        canAttackWith(match.validActions, { Minion: m.entity_id }),
      );
      if (firstAttacker) {
        return calculateTypeDamage(
          firstAttacker.attack,
          firstAttacker.pokemon_type,
          defenderType,
          0,
        );
      }
      const hpMeta = HERO_POWER_META[viewer.hero.class];
      if (hpMeta.baseDamage && canUseHeroPower(match.validActions)) {
        return calculateTypeDamage(hpMeta.baseDamage, viewer.hero.primary_type, defenderType, 0);
      }
      return null;
    },
    [
      dragState,
      isTargetValid,
      match.validActions,
      selection,
      typeBurstActive,
      viewer.board,
      viewer.hero.class,
      viewer.hero.primary_type,
      viewer.hero.type_burst_charges,
      viewerSpellDamage,
    ],
  );

  // Recent action history entries (vertical left rail)
  const historyEntries = useMemo<ActionHistoryEntry[]>(() => {
    const items: ActionHistoryEntry[] = [];
    for (let i = 0; i < match.eventLog.length; i += 1) {
      const formatted = formatGameEvent(
        match.eventLog[i],
        i,
        match.yourPlayerId,
        match.opponentNickname,
      );
      if (formatted) items.push(formatted);
    }
    return items.slice(-10).reverse();
  }, [match.eventLog, match.opponentNickname, match.yourPlayerId]);

  const viewerHeroPowerReady = isYourTurn && canUseHeroPower(match.validActions);
  const viewerHeroPowerMeta = HERO_POWER_META[viewer.hero.class];
  const opponentHeroPowerMeta = HERO_POWER_META[opponent.hero.class];
  const viewerHeroCanAttack =
    isYourTurn && canAttackWith(match.validActions, { Hero: viewer.id });

  const hasAnyOtherPlayableAction = useMemo(() => {
    if (!isYourTurn) return false;
    return match.validActions.some(
      (va) =>
        'PlayCard' in va.action ||
        'Attack' in va.action ||
        'UseHeroPower' in va.action ||
        'ChooseDiscover' in va.action,
    );
  }, [isYourTurn, match.validActions]);

  const handleToggleTypeBurst = () => {
    if (viewer.hero.type_burst_charges <= 0 || !isYourTurn) return;
    setTypeBurstActive((prev) => {
      const next = !prev;
      if (next) audio.playTypeBurstArm();
      return next;
    });
  };

  const handleHeroPowerClick = () => {
    if (!viewerHeroPowerReady) return;
    const targets = validTargetsFor(match.validActions, { kind: 'hero_power' });
    if (targets.length > 0) {
      setSelection((prev) =>
        prev?.kind === 'hero_power' ? null : { kind: 'hero_power' },
      );
    } else {
      dispatchHeroPower(null);
    }
  };

  const handleConfirmMulligan = () => {
    const indices = Array.from(mulliganReplace).sort((a, b) => a - b);
    audio.playCardFlip();
    client.sendAction({
      Mulligan: {
        player: match.yourPlayerId,
        replace_indices: indices,
      },
    });
  };

  const handleReturnToLobby = () => {
    client.clearEndedMatch();
    void hydrateSession();
    onReturnToLobby?.();
  };

  const handleToyTriggered = useCallback((event: ToyTriggerEvent) => {
    setToyToast(`${event.toyName} (#${event.triggerCount})`);
    window.setTimeout(() => {
      setToyToast((prev) => (prev === `${event.toyName} (#${event.triggerCount})` ? null : prev));
    }, 1800);
  }, []);

  // Build 10-crystal Mana + Overload tray slots
  const manaSlots = useMemo(() => {
    const slots: Array<'full' | 'spent' | 'locked' | 'empty'> = [];
    const maxM = Math.min(10, Math.max(0, viewer.max_mana));
    const locked = Math.min(maxM, Math.max(0, viewer.overloaded_mana));
    const available = Math.min(maxM - locked, Math.max(0, viewer.mana));
    const spent = Math.max(0, maxM - locked - available);
    for (let i = 0; i < 10; i += 1) {
      if (i < available) slots.push('full');
      else if (i < available + spent) slots.push('spent');
      else if (i < available + spent + locked) slots.push('locked');
      else slots.push('empty');
    }
    return slots;
  }, [viewer.mana, viewer.max_mana, viewer.overloaded_mana]);

  const pendingDiscover =
    match.state.pending_discover &&
    match.state.pending_discover.player === match.yourPlayerId
      ? match.state.pending_discover
      : null;

  const ropePercent =
    ropeRemainingMs !== null ? Math.max(0, Math.min(100, (ropeRemainingMs / 15_000) * 100)) : 0;

  const hoveredDamagePreview = useMemo(() => {
    if (!hoveredTarget) return null;
    if ('Hero' in hoveredTarget) {
      const targetHero = hoveredTarget.Hero === opponent.id ? opponent.hero : viewer.hero;
      return getDamagePreviewForTarget(hoveredTarget, targetHero.primary_type);
    }
    const enemyMinion = opponent.board.find((m) => m.entity_id === hoveredTarget.Minion);
    if (enemyMinion) {
      return getDamagePreviewForTarget(hoveredTarget, enemyMinion.pokemon_type);
    }
    return null;
  }, [getDamagePreviewForTarget, hoveredTarget, opponent.board, opponent.hero, opponent.id, viewer.hero]);

  const isSelectingUntargetedCard =
    selection?.kind === 'card' && validTargets.length === 0;

  return (
    <div
      data-testid="active-match-stage"
      data-match-id={match.matchId}
      className="pkst-match-shell fixed inset-0 z-40 flex items-center justify-center overflow-hidden text-[#f8ead0]"
    >
      {/* Strict 16:9 Blizzard Hearthstone Tabletop Arena */}
      <div
        ref={stageRef}
        data-testid="match-tabletop-stage"
        className="pkst-match-stage-frame relative aspect-video w-full max-h-screen max-w-[min(100vw,calc(100vh*16/9))] overflow-hidden"
      >
        {/* Layer 1: Single Shared WebGL2 BattlefieldCanvas (strictly 1 <canvas>, 2D fallback on webglcontextlost) */}
        <BattlefieldCanvas
          themeId={boardThemeId}
          occupants={boardOccupants}
          showPerfHud={showPerfHud}
          hideChrome={!showPerfHud}
          onTogglePerfHud={() => setShowPerfHud((prev) => !prev)}
          onToyTriggered={handleToyTriggered}
          className="h-full w-full"
        />

        {/* Layer 2: Pixel-Exact 16:9 Blizzard Hearthstone Tabletop HUD */}
        <div className="pointer-events-none absolute inset-0 z-20">
          {/* Classic Hearthstone Top-Left Opponent Nameplate & Subtle Turn Readout */}
          <div className="pointer-events-auto absolute left-[1.4%] top-[2.4%] z-26 flex flex-col leading-tight">
            <span className="pkst-player-nameplate text-[12px] tracking-wide">
              {match.opponentNickname}
            </span>
            <span
              data-testid="match-turn-badge"
              className="mt-0.5 font-serif text-[10px] font-bold text-[#e6cf9c]/85 drop-shadow-[0_1px_2px_rgba(0,0,0,0.95)]"
            >
              Turn {match.state.turn_number} · {isYourTurn ? 'Your Turn' : 'Enemy Turn'}
            </span>
            <span data-testid="active-match-id" className="sr-only">
              {match.matchId}
            </span>
          </div>

          {/* Classic Hearthstone Bottom-Left Player Nameplate */}
          <div className="pointer-events-none absolute bottom-[2.4%] left-[1.4%] z-26 flex flex-col leading-tight">
            <span className="pkst-player-nameplate text-[12px] tracking-wide">
              You
            </span>
            <span className="font-serif text-[9.5px] font-semibold text-[#d9c497]/80 drop-shadow-[0_1px_2px_rgba(0,0,0,0.95)]">
              {viewer.hero.class} Trainer
            </span>
          </div>

          {/* OPPONENT HAND CARD-BACKS (Ornate Hearthstone backs fanning from top-center edge) */}
          <div
            data-testid="opponent-hand-backs"
            aria-label={`Opponent holds ${match.state.opponent_hand_count} cards`}
            className="pointer-events-auto absolute -top-4 left-1/2 z-25 flex -translate-x-1/2 items-center"
          >
            {Array.from({ length: Math.min(10, match.state.opponent_hand_count) }).map((_, i, arr) => {
              const mid = (arr.length - 1) / 2;
              const angle = (i - mid) * 3.2;
              return (
                <div
                  key={i}
                  className="pkst-card-back pkst-card-back-textured -ml-4 first:ml-0 h-[56px] w-[40px] rounded-[6px]"
                  style={{
                    backgroundImage: `url('/boards/hearthstone-cardback.jpg'), radial-gradient(circle at 50% 50%, #f5c742 0%, #9c6216 32%, #1d3c70 68%, #101e3a 100%)`,
                    transform: `rotate(${angle.toFixed(1)}deg)`,
                  }}
                />
              );
            })}
          </div>

          {/* OPPONENT HERO (Top-Center sculpted cathedral-arch portrait) */}
          <div className="pointer-events-auto absolute left-1/2 top-[5.2%] z-26 -translate-x-1/2">
            <HeroMedallion
              testId="opponent-hero-medallion"
              hero={opponent.hero}
              label={match.opponentNickname}
              isEnemy={true}
              secretCount={match.state.opponent_secret_count}
              targetable={isTargetValid({ Hero: opponent.id })}
              targeted={targetsEqual(hoveredTarget, { Hero: opponent.id })}
              damagePreview={getDamagePreviewForTarget(
                { Hero: opponent.id },
                opponent.hero.primary_type,
              )}
              medallionRef={(el) => {
                heroRefs.current[opponent.id] = el;
              }}
              onMouseEnter={() => setHoveredTarget({ Hero: opponent.id })}
              onMouseLeave={() =>
                setHoveredTarget((prev) =>
                  targetsEqual(prev, { Hero: opponent.id }) ? null : prev,
                )
              }
              onClick={() => handleTargetClick({ Hero: opponent.id })}
            />
          </div>

          {/* OPPONENT WEAPON (Left of Opponent Hero, only when equipped) */}
          {opponent.hero.weapon && (
            <div
              data-testid="opponent-weapon-slot"
              className="pointer-events-auto absolute right-[58.2%] top-[10.8%] z-26 flex h-[58px] w-[58px] flex-col items-center justify-center rounded-full border-[3px] border-[#d4a64a] bg-gradient-to-b from-[#5e3a1a] to-[#241306] text-center text-[#fff3d2] shadow-[0_6px_14px_rgba(0,0,0,0.82)]"
            >
              <span className="text-sm" aria-hidden="true">
                ⚔
              </span>
              <span className="hs-stat-text text-[13px] leading-none text-white">
                {opponent.hero.weapon.attack}/{opponent.hero.weapon.durability}
              </span>
            </div>
          )}

          {/* OPPONENT 3D HERO POWER COIN (Right of Opponent Hero) */}
          <div
            data-testid="opponent-hero-power"
            data-used={opponent.hero.hero_power_used ? 'true' : 'false'}
            title={`${opponentHeroPowerMeta.name}: ${opponentHeroPowerMeta.description}`}
            className="pkst-hero-power-coin pointer-events-auto absolute left-[58.2%] top-[10.4%] z-26 flex h-[62px] w-[62px] items-center justify-center rounded-full"
          >
            {!opponent.hero.hero_power_used && (
              <span className="pointer-events-none absolute -top-2.5 flex h-[22px] w-[22px] items-center justify-center rounded-full border-2 border-[#c9ebff] bg-gradient-to-b from-[#45a8ff] to-[#124aa3] shadow-md">
                <span className="hs-stat-text text-[13px] leading-none text-white">2</span>
              </span>
            )}
            <HeroPowerIcon
              heroClass={opponent.hero.class}
              used={opponent.hero.hero_power_used}
              className="h-9 w-9 drop-shadow-[0_2px_3px_rgba(0,0,0,0.75)]"
            />
          </div>

          {/* OPPONENT MANA BADGE (Tucked into top-right stone border) */}
          <div
            data-testid="opponent-mana-deck"
            title={`Opponent Mana ${opponent.mana}/${opponent.max_mana} · Deck ${match.state.opponent_deck_count}`}
            className="pkst-mana-tray pointer-events-auto absolute left-[63.5%] top-[3.4%] z-26 flex items-center gap-1.5 rounded-full px-2.5 py-0.5"
          >
            <span className="pkst-mana-gem !h-[14px] !w-[12px]" data-state="full" aria-hidden="true" />
            <span className="hs-stat-text text-[13px] leading-none text-[#c5e8ff]">
              {opponent.mana}/{opponent.max_mana}
            </span>
          </div>

          {/* OPPONENT 3D DECK STACK (Seated exact pixel-for-pixel in upper-right deck groove) */}
          <div
            title={`Opponent Deck: ${match.state.opponent_deck_count} cards remaining`}
            className="pointer-events-auto absolute left-[84.3%] top-[34%] z-24 flex -translate-x-1/2 -translate-y-1/2 items-center justify-center"
          >
            <div
              className="pkst-card-back pkst-card-back-textured flex h-[96px] w-[42px] items-center justify-center rounded-[5px]"
              style={{
                backgroundImage: `url('/boards/hearthstone-cardback.jpg'), radial-gradient(circle at 50% 50%, #f5c742 0%, #9c6216 32%, #1d3c70 68%, #101e3a 100%)`,
                boxShadow:
                  match.state.opponent_deck_count > 10
                    ? '2px 2px 0 #8a642c, 4px 4px 0 #5c401a, 6px 6px 10px rgba(0,0,0,0.82)'
                    : '2px 2px 0 #6e4e20, 4px 4px 8px rgba(0,0,0,0.75)',
              }}
            >
              <span className="hs-stat-text rounded bg-black/55 px-1.5 py-0.5 text-[14px] leading-none text-[#ffe8a3]">
                {match.state.opponent_deck_count}
              </span>
            </div>
          </div>

          {/* LEFT RECESSED STONE ACTION HISTORY RAIL (Exact fit inside board's left stone groove) */}
          <aside
            data-testid="action-history-bar"
            aria-label="Action history"
            className="pkst-history-rail pointer-events-auto absolute bottom-[31.5%] left-[15.2%] top-[28.0%] z-25 flex w-[3.1%] flex-col items-center gap-1.5 overflow-y-auto py-1"
          >
            {historyEntries.map((entry) => (
              <div
                key={entry.id}
                data-testid="action-history-item"
                title={`${entry.label} — ${entry.detail}`}
                className={[
                  'pkst-history-tile flex h-8 w-8 shrink-0 items-center justify-center rounded-[6px] border-2 text-xs transition-transform hover:scale-115',
                  entry.tone === 'burst'
                    ? 'border-[#ffcf48] text-[#fff6db]'
                    : entry.tone === 'combat'
                      ? 'border-[#e0583c] text-[#ffe2d6]'
                      : 'border-[#4da3ff] text-[#dff0ff]',
                ].join(' ')}
              >
                <span aria-hidden="true">{entry.icon}</span>
              </div>
            ))}
          </aside>

          {/* Opponent Disconnected Banner */}
          {match.opponentDisconnected && (
            <div
              role="status"
              data-testid="match-opponent-disconnected"
              className="pointer-events-auto absolute left-1/2 top-[22%] z-30 -translate-x-1/2 rounded-full border-2 border-[#e5b858] bg-[#4f2c12]/95 px-4 py-1 text-xs font-bold text-[#fff3cc] shadow-lg"
            >
              {match.opponentNickname} disconnected — waiting {match.opponentDisconnected.graceSeconds}s for reconnect…
            </div>
          )}

          {/* OPPONENT 7-SLOT MINION ROW (Open sunlit sandstone battlefield) */}
          <div
            data-testid="opponent-board-row"
            className="pointer-events-auto absolute left-1/2 top-[38.2%] z-24 flex min-h-[118px] w-[56%] -translate-x-1/2 -translate-y-1/2 items-center justify-center gap-2.5 px-2"
          >
            {opponent.board.slice(0, 7).map((m) => {
              const targetRef: TargetRef = { Minion: m.entity_id };
              const valid = isTargetValid(targetRef);
              const token = minionToTokenData(m, true, false);
              return (
                <div
                  key={m.entity_id}
                  ref={(el) => {
                    minionRefs.current[m.entity_id] = el;
                  }}
                  className="scale-[0.86] origin-center"
                >
                  <MinionToken
                    minion={token}
                    highlighted={valid}
                    targeted={targetsEqual(hoveredTarget, targetRef)}
                    damagePreview={getDamagePreviewForTarget(targetRef, m.pokemon_type)}
                    onMouseEnter={() => setHoveredTarget(targetRef)}
                    onMouseLeave={() =>
                      setHoveredTarget((prev) =>
                        targetsEqual(prev, targetRef) ? null : prev,
                      )
                    }
                    onClick={() => handleTargetClick(targetRef)}
                  />
                </div>
              );
            })}
          </div>

          {/* 15s BURNING TURN ROPE (Burns directly along center sandstone crack) */}
          {match.rope && ropeRemainingMs !== null && (
            <div
              data-testid="turn-rope-bar"
              role="status"
              className="pointer-events-none absolute left-1/2 top-[49.8%] z-27 flex h-3 w-[56%] -translate-x-1/2 -translate-y-1/2 items-center rounded-full border border-[#8f5e24] bg-[#29170a]/85 px-1 shadow-md"
            >
              <div
                className="h-1.5 rounded-full bg-gradient-to-r from-[#d9480f] via-[#f08c00] to-[#ffe066] transition-all duration-200"
                style={{ width: `${ropePercent}%` }}
              />
              <span
                className="pkst-rope-spark absolute h-4 w-4 rounded-full border-2 border-[#fff3bf] bg-[#ff6b00] shadow"
                style={{ left: `calc(${ropePercent}% - 8px)`, top: '50%' }}
              />
              <span className="absolute -top-5 right-1 rounded bg-[#5c1e12]/95 px-2 py-0.5 font-mono text-[10px] font-black text-[#ffe8a3] shadow">
                Rope: {Math.ceil(ropeRemainingMs / 1000)}s
              </span>
            </div>
          )}

          {/* PLAYER 7-SLOT MINION ROW & PLAY-CARD DROP ZONE */}
          <div
            ref={boardDropRef}
            data-testid="player-board-row"
            data-drop-active={
              isSelectingUntargetedCard || dragState?.mode === 'play' ? 'true' : 'false'
            }
            onClick={() => {
              if (isSelectingUntargetedCard && selection?.kind === 'card') {
                dispatchPlayCard(selection.handIndex, null, selection.chooseOneIndex);
              }
            }}
            className={[
              'pointer-events-auto absolute left-1/2 top-[56.8%] z-24 flex min-h-[118px] w-[56%] -translate-x-1/2 -translate-y-1/2 items-center justify-center gap-2.5 rounded-2xl px-2 transition-all duration-150',
              isSelectingUntargetedCard || dragState?.mode === 'play'
                ? 'cursor-pointer border-2 border-[#8ce99a]/90 bg-[#366b24]/25 shadow-[0_0_24px_rgba(116,207,78,0.45)]'
                : 'border border-transparent bg-transparent',
            ].join(' ')}
          >
            {viewer.board.slice(0, 7).map((m) => {
              const selfRef: TargetRef = { Minion: m.entity_id };
              const attackable = isYourTurn && canAttackWith(match.validActions, selfRef);
              const validFriendlyTarget = isTargetValid(selfRef);
              const isSelectedAttacker =
                selection?.kind === 'attacker' &&
                targetsEqual(selection.attacker, selfRef);
              const token = minionToTokenData(m, false, attackable);

              return (
                <div
                  key={m.entity_id}
                  ref={(el) => {
                    minionRefs.current[m.entity_id] = el;
                  }}
                  className="scale-[0.86] origin-center"
                >
                  <MinionToken
                    minion={token}
                    highlighted={isSelectedAttacker || validFriendlyTarget}
                    targeted={validFriendlyTarget && targetsEqual(hoveredTarget, selfRef)}
                    onMouseEnter={() => setHoveredTarget(selfRef)}
                    onMouseLeave={() =>
                      setHoveredTarget((prev) =>
                        targetsEqual(prev, selfRef) ? null : prev,
                      )
                    }
                    onClick={(eMinion) => {
                      if (validFriendlyTarget && selection && selection.kind !== 'attacker') {
                        handleTargetClick(selfRef);
                        return;
                      }
                      if (isSelectingUntargetedCard && selection?.kind === 'card') {
                        dispatchPlayCard(selection.handIndex, null, selection.chooseOneIndex);
                        return;
                      }
                      if (!attackable) return;
                      setSelection((prev) =>
                        prev?.kind === 'attacker' && targetsEqual(prev.attacker, selfRef)
                          ? null
                          : {
                              kind: 'attacker',
                              attacker: selfRef,
                              attackPower: eMinion.attack,
                              pokemonType: eMinion.pokemonType,
                            },
                      );
                    }}
                    onPointerDown={(eMinion, e) => {
                      if (e.button !== 0 || !attackable) return;
                      const rect = e.currentTarget.getBoundingClientRect();
                      attackDragRef.current = {
                        attacker: selfRef,
                        attackPower: eMinion.attack,
                        pokemonType: eMinion.pokemonType,
                        origin: {
                          x: rect.left + rect.width / 2,
                          y: rect.top + rect.height / 2,
                        },
                        started: false,
                      };
                    }}
                  />
                </div>
              );
            })}
          </div>

          {/* END TURN PILL (Exact pixel-for-pixel fit inside board's right stone oval socket) */}
          <button
            type="button"
            data-testid="end-turn-button"
            data-all-done={isYourTurn && !hasAnyOtherPlayableAction ? 'true' : 'false'}
            disabled={!isYourTurn || !canEndTurn(match.validActions)}
            onClick={() => {
              setSelection(null);
              setChooseOnePending(null);
              client.sendAction({ EndTurn: { player: match.yourPlayerId } });
            }}
            className="pkst-end-turn-btn pointer-events-auto absolute left-[80.7%] top-[48.8%] z-28 flex h-[40px] min-w-[96px] -translate-x-1/2 -translate-y-1/2 cursor-pointer items-center justify-center rounded-full px-3 text-[11px] uppercase tracking-wider"
          >
            {isYourTurn ? 'End Turn' : 'Enemy Turn'}
          </button>

          {/* PLAYER 3D DECK STACK (Exact pixel-for-pixel fit in lower-right deck groove) */}
          <div
            data-testid="player-deck-counter"
            title={`Your Deck: ${viewer.deck_count} cards remaining`}
            className="pointer-events-auto absolute left-[84.3%] top-[63%] z-24 flex -translate-x-1/2 -translate-y-1/2 flex-col items-center justify-center"
          >
            <div
              className="pkst-card-back pkst-card-back-textured flex h-[96px] w-[42px] flex-col items-center justify-center rounded-[5px]"
              style={{
                backgroundImage: `url('/boards/hearthstone-cardback.jpg'), radial-gradient(circle at 50% 50%, #f5c742 0%, #9c6216 32%, #1d3c70 68%, #101e3a 100%)`,
                boxShadow:
                  viewer.deck_count > 10
                    ? '2px 2px 0 #8a642c, 4px 4px 0 #5c401a, 6px 6px 10px rgba(0,0,0,0.82)'
                    : '2px 2px 0 #6e4e20, 4px 4px 8px rgba(0,0,0,0.75)',
              }}
            >
              <span className="hs-stat-text rounded bg-black/55 px-1.5 py-0.5 text-[14px] leading-none text-[#ffe8a3]">
                {viewer.deck_count}
              </span>
              {viewer.deck_count === 0 && (
                <span className="mt-1 rounded bg-[#6b140d]/95 px-1 text-[8px] font-bold text-[#ffb8ad]">
                  -{viewer.fatigue_counter + 1}
                </span>
              )}
            </div>
          </div>

          {/* PLAYER HERO (Bottom-Center sculpted cathedral-arch portrait, cleanly below minions & above bottom hand) */}
          <div className="pointer-events-auto absolute bottom-[17.4%] left-1/2 z-28 -translate-x-1/2">
            <HeroMedallion
              testId="player-hero-medallion"
              hero={viewer.hero}
              label="You"
              isEnemy={false}
              secretCount={viewer.secret_count}
              targetable={isTargetValid({ Hero: viewer.id })}
              targeted={targetsEqual(hoveredTarget, { Hero: viewer.id })}
              canAttack={viewerHeroCanAttack}
              medallionRef={(el) => {
                heroRefs.current[viewer.id] = el;
              }}
              onMouseEnter={() => setHoveredTarget({ Hero: viewer.id })}
              onMouseLeave={() =>
                setHoveredTarget((prev) =>
                  targetsEqual(prev, { Hero: viewer.id }) ? null : prev,
                )
              }
              onClick={() => {
                if (isTargetValid({ Hero: viewer.id }) && selection && selection.kind !== 'attacker') {
                  handleTargetClick({ Hero: viewer.id });
                  return;
                }
                if (!viewerHeroCanAttack) return;
                const heroRef: TargetRef = { Hero: viewer.id };
                setSelection((prev) =>
                  prev?.kind === 'attacker' && targetsEqual(prev.attacker, heroRef)
                    ? null
                    : {
                        kind: 'attacker',
                        attacker: heroRef,
                        attackPower: viewer.hero.weapon?.attack ?? 1,
                        pokemonType: viewer.hero.primary_type,
                      },
                );
              }}
            />
          </div>

          {/* PLAYER TYPE BURST & WEAPON (Symmetrical LEFT of Player Hero, clear of HandArc) */}
          <div className="pointer-events-auto absolute bottom-[20.2%] right-[58.2%] z-29 flex items-center gap-2">
            {viewer.hero.weapon && (
              <div
                data-testid="player-weapon-slot"
                className="flex h-[60px] w-[60px] flex-col items-center justify-center rounded-full border-[3px] border-[#f0cb72] bg-gradient-to-b from-[#6e4620] to-[#2e1707] text-center text-[#fff6dc] shadow-[0_6px_14px_rgba(0,0,0,0.82)]"
              >
                <span className="text-sm" aria-hidden="true">
                  ⚔
                </span>
                <span className="hs-stat-text text-[13px] leading-none text-white">
                  {viewer.hero.weapon.attack}/{viewer.hero.weapon.durability}
                </span>
              </div>
            )}

            <TypeBurstGauge
              compact
              charges={viewer.hero.type_burst_charges}
              active={typeBurstActive}
              disabled={!isYourTurn}
              onToggle={handleToggleTypeBurst}
            />
          </div>

          {/* PLAYER 3D FLIPPING HERO POWER COIN (Symmetrical RIGHT of Player Hero) */}
          <button
            type="button"
            data-testid="hero-power-button"
            data-used={viewer.hero.hero_power_used ? 'true' : 'false'}
            data-ready={viewerHeroPowerReady ? 'true' : 'false'}
            disabled={!viewerHeroPowerReady}
            onClick={handleHeroPowerClick}
            title={`${viewerHeroPowerMeta.name} (${viewerHeroPowerMeta.cost} Mana): ${viewerHeroPowerMeta.description}`}
            className={[
              'pkst-hero-power-coin pointer-events-auto absolute bottom-[19.6%] left-[58.2%] z-29 flex h-[66px] w-[66px] items-center justify-center rounded-full',
              viewerHeroPowerReady ? 'cursor-pointer' : 'cursor-not-allowed',
              selection?.kind === 'hero_power' ? 'ring-4 ring-[#fae082] scale-106' : '',
            ]
              .filter(Boolean)
              .join(' ')}
          >
            {!viewer.hero.hero_power_used && (
              <span className="pointer-events-none absolute -top-2.5 flex h-[24px] w-[24px] items-center justify-center rounded-full border-2 border-[#d0eeff] bg-gradient-to-b from-[#4db0ff] to-[#124ba8] shadow-md">
                <span className="hs-stat-text text-[14px] leading-none text-white">
                  {viewerHeroPowerMeta.cost}
                </span>
              </span>
            )}
            <HeroPowerIcon
              heroClass={viewer.hero.class}
              used={viewer.hero.hero_power_used}
              className="h-10 w-10 drop-shadow-[0_2px_3px_rgba(0,0,0,0.75)]"
            />
          </button>

          {/* PLAYER FANNED HAND ARC (Bottom-Center — 100% inside 16:9 viewport, ZERO scroll/overlap, zooms cleanly on hover) */}
          <div className="pointer-events-none absolute bottom-0 left-1/2 z-30 -translate-x-1/2">
            <HandArc
              className="scale-[0.51] origin-bottom !pt-0 !pb-0"
              cards={handEntries}
              selectedInstanceId={selection?.kind === 'card' ? selection.instanceId : null}
              draggingInstanceId={dragState?.instanceId ?? null}
              cardSize="sm"
              onCardClick={(entry) => {
                const handIndex = handEntries.findIndex(
                  (h) => h.instanceId === entry.instanceId,
                );
                if (handIndex < 0) return;
                if (selection?.kind === 'card' && selection.handIndex === handIndex) {
                  if (validTargets.length === 0) {
                    dispatchPlayCard(handIndex, null, selection.chooseOneIndex);
                  } else {
                    setSelection(null);
                  }
                  return;
                }
                beginPlayHandIndex(handIndex, entry, false);
              }}
              onDragStart={(entry, origin) => {
                if (!entry.playable) return;
                const handIndex = handEntries.findIndex(
                  (h) => h.instanceId === entry.instanceId,
                );
                if (handIndex < 0) return;
                beginPlayHandIndex(handIndex, entry, false);
                setDragState({
                  mode: 'play',
                  origin,
                  target: origin,
                  handIndex,
                  instanceId: entry.instanceId,
                  card: entry.card,
                });
              }}
              onDragMove={(entry, point) => {
                setDragState((prev) =>
                  prev
                    ? { ...prev, target: point }
                    : { mode: 'play', origin: point, target: point, instanceId: entry.instanceId },
                );
              }}
              onDragEnd={(entry, point) => {
                const handIndex = handEntries.findIndex(
                  (h) => h.instanceId === entry.instanceId,
                );
                setDragState(null);
                if (handIndex < 0 || !entry.playable) return;

                const targets = validTargetsFor(match.validActions, {
                  kind: 'play_card',
                  handIndex,
                });
                if (targets.length > 0) {
                  for (const t of targets) {
                    const el =
                      'Hero' in t
                        ? heroRefs.current[t.Hero]
                        : minionRefs.current[t.Minion];
                    if (!el) continue;
                    const r = el.getBoundingClientRect();
                    if (
                      point.x >= r.left - 12 &&
                      point.x <= r.right + 12 &&
                      point.y >= r.top - 12 &&
                      point.y <= r.bottom + 12
                    ) {
                      dispatchPlayCard(handIndex, t, null);
                      return;
                    }
                  }
                  return;
                }

                const stageEl = stageRef.current;
                if (stageEl) {
                  const sr = stageEl.getBoundingClientRect();
                  if (point.y <= sr.top + sr.height * 0.74) {
                    beginPlayHandIndex(handIndex, entry, true);
                  }
                }
              }}
            />
          </div>

          {/* PLAYER MANA CRYSTAL & OVERLOAD TRAY (Bottom-Right carved bronze Hearthstone tray, clear of 7-card hand) */}
          <div
            data-testid="mana-crystal-tray"
            className="pkst-mana-tray pointer-events-auto absolute bottom-[2.2%] right-[12.2%] z-27 flex items-center gap-1.5 rounded-full px-2.5 py-1"
          >
            <span
              data-testid="mana-readout"
              className="hs-stat-text text-[15px] leading-none text-[#c5e8ff]"
            >
              {viewer.mana}/{viewer.max_mana}
            </span>
            {viewer.overloaded_mana > 0 && (
              <span
                data-testid="mana-overloaded-badge"
                className="rounded border border-[#d4a654] bg-[#5c3c1e] px-1.5 py-[0.5px] text-[9px] font-bold text-[#ffd89b]"
              >
                🔒 {viewer.overloaded_mana} Locked
              </span>
            )}
            {viewer.next_turn_overload > 0 && (
              <span
                data-testid="mana-next-overload-badge"
                className="rounded border border-[#e07a3d] bg-[#632c14] px-1.5 py-[0.5px] text-[9px] font-bold text-[#ffd1b3]"
              >
                ⚡ Next: -{viewer.next_turn_overload}
              </span>
            )}
            <div className="flex items-center gap-0.5" aria-label="Mana crystals">
              {manaSlots.map((slotState, i) => (
                <span
                  key={i}
                  data-testid={`mana-gem-${i}`}
                  data-state={slotState}
                  className="pkst-mana-gem inline-flex items-center justify-center text-[8px] font-black text-[#fff3cc]"
                >
                  {slotState === 'locked' ? '🔒' : ''}
                </span>
              ))}
            </div>
          </div>

          {/* DISCREET HEARTHSTONE BRONZE CORNER ICON CONTROLS (Mute + Concede flag — zero big red box!) */}
          <div className="pointer-events-auto absolute bottom-[2%] right-[1.2%] z-28 flex items-center gap-1.5">
            <button
              type="button"
              data-testid="match-audio-mute-btn"
              aria-pressed={isMuted}
              onClick={() => audio.toggleMute()}
              title={isMuted ? 'Unmute Match Audio' : 'Mute Match Audio'}
              className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-full border-2 border-[#c99a45]/85 bg-gradient-to-b from-[#3d2916] to-[#1f1309] text-xs text-[#fae8bc] shadow-lg transition-transform hover:scale-105 hover:brightness-115"
            >
              {isMuted ? '🔇' : '🔊'}
            </button>

            {!match.ended && (
              <button
                type="button"
                data-testid="match-concede-btn"
                title="Concede Match"
                aria-label="Concede"
                onClick={() =>
                  client.sendAction({ Concede: { player: match.yourPlayerId } })
                }
                className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-full border-2 border-[#c99a45]/85 bg-gradient-to-b from-[#5e2418] to-[#2e100a] text-xs text-[#fae8bc] shadow-lg transition-transform hover:scale-105 hover:brightness-115"
              >
                🏳
              </button>
            )}
          </div>

          {/* Transient Elemental Impact Callout (compact, non-blocking) */}
          {impactCallout && (
            <div
              data-testid="type-burst-callout"
              data-tone={impactCallout.tone}
              className="pkst-super-effective-callout pointer-events-none absolute left-1/2 top-[26%] z-40 rounded-lg border-2 border-[#fae187] bg-gradient-to-b from-[#b82918]/92 via-[#8c1d10]/92 to-[#541008]/92 px-3.5 py-1 text-center shadow-2xl"
            >
              <div className="hs-stat-text text-[15px] text-[#ffe066]">
                {impactCallout.multiplier} {impactCallout.headline}
              </div>
              <div className="font-serif text-[9.5px] font-bold text-[#fff4d6]">
                {impactCallout.detail}
              </div>
            </div>
          )}

          {/* Subtle Corner Toy Toast */}
          {toyToast && (
            <div className="pointer-events-none absolute bottom-20 left-1/2 z-30 -translate-x-1/2 rounded-full border border-[#c99a45] bg-[#f4e6ca]/95 px-3 py-0.5 text-[11px] font-bold text-[#3b2109] shadow">
              {toyToast}
            </div>
          )}
        </div>

        {/* OVERLAY 1: Mulligan Overlay */}
        {isMulliganPhase && !match.ended && (
          <div
            data-testid="mulligan-overlay"
            className="absolute inset-0 z-30 flex items-center justify-center bg-[#1c0f06]/72 p-4 backdrop-blur-[2px]"
          >
            <div className="pkst-parchment-modal flex max-w-[92%] flex-col items-center gap-4 rounded-2xl px-6 py-5 text-[#2b1a0e]">
              <div className="text-center">
                <p className="text-[11px] font-extrabold uppercase tracking-widest text-[#8f5b14]">
                  Opening Hand · {boardTheme.name}
                </p>
                <h2 className="mt-0.5 font-serif text-xl font-black text-[#2b1a0e]">
                  {viewer.mulligan_done
                    ? 'Waiting for Opponent Mulligan…'
                    : 'Choose Cards to Replace'}
                </h2>
                <p className="text-xs text-[#5a3b1b]">
                  {viewer.mulligan_done
                    ? 'Your opening hand is locked in.'
                    : 'Click any card to mark it for replacement, then confirm your hand.'}
                </p>
              </div>

              <div className="flex flex-wrap items-center justify-center gap-4">
                {(viewer.hand ?? []).map((cardInst, idx) => {
                  const marked = mulliganReplace.has(idx);
                  const view = cardInstanceToViewData(cardInst);
                  return (
                    <div
                      key={`${cardInst.entity_id}-${idx}`}
                      data-testid={`mulligan-card-${idx}`}
                      data-marked-replace={marked ? 'true' : 'false'}
                      className="relative cursor-pointer transition-transform hover:-translate-y-1"
                      onClick={() => {
                        if (viewer.mulligan_done) return;
                        audio.playCardFlip();
                        setMulliganReplace((prev) => {
                          const next = new Set(prev);
                          if (next.has(idx)) next.delete(idx);
                          else next.add(idx);
                          return next;
                        });
                      }}
                    >
                      <CardView card={view} size="sm" hoverable={false} />
                      {marked && (
                        <div
                          data-testid={`mulligan-replace-badge-${idx}`}
                          className="pointer-events-none absolute inset-0 flex items-center justify-center rounded-xl bg-[#4a140c]/55"
                        >
                          <span className="rotate-[-12deg] rounded-lg border-2 border-[#fae187] bg-[#9c2316] px-3 py-1 font-serif text-sm font-black uppercase tracking-wider text-[#fff6dc] shadow-lg">
                            Replace
                          </span>
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>

              {!viewer.mulligan_done && (
                <button
                  type="button"
                  data-testid="mulligan-confirm-button"
                  onClick={handleConfirmMulligan}
                  className="pkst-end-turn-btn cursor-pointer rounded-xl px-6 py-2.5 font-serif text-sm font-black uppercase tracking-wider"
                >
                  Confirm Mulligan
                  {mulliganReplace.size > 0 ? ` (Replace ${mulliganReplace.size})` : ' (Keep All)'}
                </button>
              )}
            </div>
          </div>
        )}

        {/* OVERLAY 2: Discover 3-Card Picker */}
        {pendingDiscover && !match.ended && (
          <div
            data-testid="discover-overlay"
            className="absolute inset-0 z-30 flex items-center justify-center bg-[#1c0f06]/75 p-4 backdrop-blur-[2px]"
          >
            <div className="pkst-parchment-modal flex max-w-[92%] flex-col items-center gap-4 rounded-2xl px-6 py-5 text-[#2b1a0e]">
              <div className="text-center">
                <p className="text-[11px] font-extrabold uppercase tracking-widest text-[#8f5b14]">
                  Discover
                </p>
                <h2 className="font-serif text-xl font-black text-[#2b1a0e]">
                  Choose One of Three Cards
                </h2>
              </div>
              <div className="flex flex-wrap items-center justify-center gap-5">
                {pendingDiscover.options.map((cardId, idx) => (
                  <div
                    key={`${cardId}-${idx}`}
                    role="button"
                    tabIndex={0}
                    data-testid={`discover-option-${idx}`}
                    onClick={() => {
                      audio.playCardFlip();
                      client.sendAction({
                        ChooseDiscover: {
                          player: match.yourPlayerId,
                          choice_index: idx,
                        },
                      });
                    }}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' || e.key === ' ') {
                        e.preventDefault();
                        audio.playCardFlip();
                        client.sendAction({
                          ChooseDiscover: {
                            player: match.yourPlayerId,
                            choice_index: idx,
                          },
                        });
                      }
                    }}
                    className="cursor-pointer transition-transform hover:-translate-y-2 focus:outline-none"
                  >
                    <CardView card={cardIdToViewData(cardId)} size="md" hoverable={false} />
                  </div>
                ))}
              </div>
            </div>
          </div>
        )}

        {/* OVERLAY 3: Choose One Dual Picker */}
        {chooseOnePending && !match.ended && (
          <div
            data-testid="choose-one-overlay"
            className="absolute inset-0 z-30 flex items-center justify-center bg-[#1c0f06]/75 p-4 backdrop-blur-[2px]"
          >
            <div className="pkst-parchment-modal flex max-w-[540px] flex-col items-center gap-4 rounded-2xl px-6 py-5 text-[#2b1a0e]">
              <div className="text-center">
                <p className="text-[11px] font-extrabold uppercase tracking-widest text-[#2f7038]">
                  Choose One · {chooseOnePending.card.name}
                </p>
                <h2 className="font-serif text-lg font-black text-[#2b1a0e]">
                  Select Your Effect
                </h2>
              </div>

              <div className="grid w-full grid-cols-2 gap-3">
                {chooseOnePending.options.map((optText, optIdx) => (
                  <button
                    key={optIdx}
                    type="button"
                    data-testid={`choose-one-option-${optIdx}`}
                    onClick={() => {
                      const targets = validTargetsFor(match.validActions, {
                        kind: 'play_card',
                        handIndex: chooseOnePending.handIndex,
                        chooseOneIndex: optIdx,
                      });
                      if (targets.length > 0) {
                        setSelection({
                          kind: 'card',
                          handIndex: chooseOnePending.handIndex,
                          instanceId: chooseOnePending.instanceId,
                          card: chooseOnePending.card,
                          chooseOneIndex: optIdx,
                        });
                        setChooseOnePending(null);
                      } else {
                        dispatchPlayCard(chooseOnePending.handIndex, null, optIdx);
                      }
                    }}
                    className="cursor-pointer rounded-xl border-2 border-[#8f6a2e] bg-[#fbf2dc] p-4 text-left shadow transition hover:-translate-y-0.5 hover:border-[#6e4610] hover:bg-[#fff6df]"
                  >
                    <div className="font-serif text-xs font-extrabold uppercase tracking-wider text-[#7a4b15]">
                      Choice {optIdx + 1}
                    </div>
                    <p className="mt-1 text-xs font-bold leading-snug text-[#2b1a0e]">
                      {optText}
                    </p>
                  </button>
                ))}
              </div>

              <button
                type="button"
                onClick={() => setChooseOnePending(null)}
                className="cursor-pointer rounded-lg border border-[#9e7c48] bg-[#e8d5b0] px-3 py-1 text-xs font-bold text-[#3b2109]"
              >
                Cancel
              </button>
            </div>
          </div>
        )}

        {/* OVERLAY 4: Post-Match Reward Modal */}
        {match.ended && (
          <div
            data-testid="post-match-modal"
            className="absolute inset-0 z-40 flex items-center justify-center bg-[#1a0d05]/78 p-4 backdrop-blur-[2px]"
          >
            <div className="pkst-parchment-modal flex w-full max-w-[460px] flex-col items-center gap-3.5 rounded-2xl px-6 py-5 text-center text-[#2b1a0e]">
              <span
                className={[
                  'rounded-full border-2 px-3 py-0.5 text-[11px] font-extrabold uppercase tracking-widest',
                  match.ended.winner === match.yourPlayerId
                    ? 'border-[#c9963b] bg-[#fae8b4] text-[#6e4309]'
                    : 'border-[#8f3d32] bg-[#f2d0c9] text-[#6e1c14]',
                ].join(' ')}
              >
                {match.ended.reason.replace(/_/g, ' ')}
              </span>

              <h2
                data-testid="post-match-banner"
                className="font-serif text-3xl font-black text-[#2b1a0e]"
              >
                {match.ended.winner === match.yourPlayerId
                  ? 'Victory!'
                  : match.ended.winner === null
                    ? 'Draw Match'
                    : 'Defeat'}
              </h2>

              <p className="text-xs font-semibold text-[#5a3b1b]">
                {match.ended.turnsPlayed} turns played · {match.ended.durationSecs}s on{' '}
                {boardTheme.name}
              </p>

              {match.ended.reward && (
                <div
                  data-testid="post-match-reward-summary"
                  className="w-full rounded-xl border-2 border-[#b88f4a] bg-[#fbf3df] p-3 text-left"
                >
                  <div className="flex items-center justify-between text-xs font-bold">
                    <span className="text-[#5a3b1b]">Gold Earned</span>
                    <span
                      data-testid="post-match-gold-earned"
                      className="font-mono text-sm font-black text-[#8f5a0a]"
                    >
                      +{match.ended.reward.gold_earned} G
                    </span>
                  </div>
                  <div className="mt-1 flex items-center justify-between text-xs font-bold">
                    <span className="text-[#5a3b1b]">New Gold Balance</span>
                    <span
                      data-testid="post-match-gold-balance"
                      className="font-mono text-sm font-black text-[#2b1a0e]"
                    >
                      {match.ended.reward.new_gold_balance} G
                    </span>
                  </div>

                  {match.ended.reward.quest_updates.length > 0 && (
                    <div className="mt-2.5 border-t border-[#d8be92] pt-2">
                      <div className="text-[10px] font-extrabold uppercase tracking-wider text-[#7a4b15]">
                        Quest Progress
                      </div>
                      <ul className="mt-1 flex flex-col gap-1">
                        {match.ended.reward.quest_updates.map((q) => (
                          <li
                            key={q.id}
                            className="flex items-center justify-between text-[11px] font-semibold text-[#3b2109]"
                          >
                            <span className="truncate pr-2">{q.description}</span>
                            <span className="shrink-0 font-mono text-[10px]">
                              {q.progress}/{q.target_count}
                              {q.completed ? ' ✓' : ''}
                            </span>
                          </li>
                        ))}
                      </ul>
                    </div>
                  )}
                </div>
              )}

              <button
                type="button"
                data-testid="post-match-return-lobby"
                onClick={handleReturnToLobby}
                className="pkst-end-turn-btn mt-1 w-full cursor-pointer rounded-xl px-5 py-2.5 font-serif text-sm font-black uppercase tracking-wider"
              >
                Return to Lobby
              </button>
            </div>
          </div>
        )}
      </div>

      {/* Curved SVG Targeting Arrow */}
      {dragState && (
        <TargetingArrow
          origin={dragState.origin}
          target={dragState.target}
          mode={dragState.mode}
          typeBurstActive={typeBurstActive && viewer.hero.type_burst_charges > 0}
          damagePreview={hoveredDamagePreview}
        />
      )}
    </div>
  );
};
