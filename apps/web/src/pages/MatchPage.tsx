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
        'pkst-hero-medallion relative flex h-[88px] w-[88px] shrink-0 select-none items-center justify-center rounded-full',
        targetable || canAttack ? 'cursor-pointer' : 'cursor-default',
        canAttack ? 'ring-4 ring-[#74cf4e]' : '',
      ]
        .filter(Boolean)
        .join(' ')}
    >
      {/* Live Damage Preview Badge */}
      {damagePreview && (
        <div
          data-testid="hero-damage-preview-badge"
          data-effectiveness={damagePreview.effectiveness}
          data-multiplier={damagePreview.multiplierLabel}
          className="pointer-events-none absolute -top-9 left-1/2 z-40 whitespace-nowrap rounded-lg border-2 border-[#f7c85c] bg-gradient-to-b from-[#b82918] to-[#7d150b] px-2 py-0.5 text-[10px] font-extrabold text-[#fff7e0] shadow-lg -translate-x-1/2"
        >
          <span className="mr-1 font-mono">{damagePreview.multiplierLabel}</span>
          <span>
            {damagePreview.effectiveness === 'Immune'
              ? '0 DMG · Immune'
              : `${damagePreview.finalDamage} DMG · ${damagePreview.label}`}
          </span>
        </div>
      )}

      {/* Portrait Artwork */}
      <div className="relative h-[74px] w-[74px] overflow-hidden rounded-full">
        <img
          src={assets.officialArtworkRegular}
          alt={heroMeta?.pokemonName ?? hero.class}
          draggable={false}
          className="h-full w-full object-contain p-1 drop-shadow-[0_3px_4px_rgba(24,12,4,0.55)]"
        />
        {hero.frozen && (
          <div
            data-testid={`${testId}-frozen`}
            className="pointer-events-none absolute inset-0 rounded-full border-2 border-[#74c0fc] bg-[#74c0fc]/25"
          />
        )}
      </div>

      {/* Top Type Crest */}
      <span
        className="pointer-events-none absolute -top-2.5 z-20 inline-flex items-center gap-0.5 rounded-full border px-1.5 py-[1px] text-[8px] font-extrabold uppercase tracking-wider shadow"
        style={{
          backgroundColor: typeMeta.bg,
          borderColor: typeMeta.border,
          color: typeMeta.text,
        }}
      >
        <span aria-hidden="true">{typeMeta.crest}</span>
        <span>{typeMeta.label}</span>
      </span>

      {/* Active Secrets Indicator Orbs */}
      {secretCount > 0 && (
        <div
          data-testid={`${testId}-secrets`}
          title={`${secretCount} active Secret${secretCount === 1 ? '' : 's'}`}
          className="pointer-events-none absolute -top-2 -right-2 z-30 flex items-center gap-0.5 rounded-full border border-[#f5d47a] bg-[#4a2b63] px-1.5 py-0.5 text-[9px] font-black text-[#fff3cc] shadow"
        >
          <span aria-hidden="true">?</span>
          <span>{secretCount}</span>
        </div>
      )}

      {/* Hero Name Ribbon */}
      <div className="pointer-events-none absolute -bottom-2.5 left-1/2 z-20 max-w-[104px] -translate-x-1/2 truncate rounded border border-[#c9a66b] bg-[#2e1b0d]/95 px-2 py-[1px] font-serif text-[9px] font-bold text-[#fff4d4] shadow">
        {label}
      </div>

      {/* Attack Badge (Bottom-Left, when armed) */}
      {heroAttack > 0 && (
        <div
          data-testid={`${testId}-attack`}
          className="pointer-events-none absolute -bottom-1 -left-2 z-30 flex h-7 w-7 items-center justify-center rounded-full border-2 border-[#f7dc7e] bg-[#d98316] font-black text-xs text-white shadow"
        >
          {heroAttack}
        </div>
      )}

      {/* Health Ruby Droplet (Bottom-Right) */}
      <div
        data-testid={`${testId}-hp`}
        className="pointer-events-none absolute -bottom-1 -right-2 z-30 flex h-8 w-8 items-center justify-center rounded-full border-2 border-[#f7dc7e] bg-gradient-to-b from-[#d93829] to-[#8f1810] font-black text-xs text-white shadow"
      >
        {hero.hp}
      </div>

      {/* Armor Shield Badge (Right) */}
      {hero.armor > 0 && (
        <div
          data-testid={`${testId}-armor`}
          title={`${hero.armor} Armor`}
          className="pointer-events-none absolute right-[-12px] top-4 z-30 flex h-6 w-6 items-center justify-center rounded-md border-2 border-[#d4dce3] bg-gradient-to-b from-[#8b98a6] to-[#4c5763] text-[10px] font-black text-white shadow"
        >
          {hero.armor}
        </div>
      )}

      {/* Subtle Enemy Indicator */}
      {isEnemy && hero.type_burst_charges > 0 && (
        <span
          title={`Opponent Type Burst charges: ${hero.type_burst_charges}`}
          className="pointer-events-none absolute -left-2 top-3 z-20 rounded-full border border-[#f0c76e] bg-[#4a2810] px-1 py-[0.5px] font-mono text-[8px] font-bold text-[#fae18e] shadow"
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
      className="pkst-match-shell fixed inset-0 z-40 flex items-center justify-center overflow-hidden p-2 text-[#f8ead0]"
    >
      {/* Strict 16:9 Horizontal Hearthstone Tabletop Arena */}
      <div
        ref={stageRef}
        data-testid="match-tabletop-stage"
        className="pkst-match-stage-frame relative aspect-video w-full max-h-[calc(100vh-16px)] max-w-[min(calc(100vw-16px),calc((100vh-16px)*16/9))] overflow-hidden rounded-2xl"
      >
        {/* Layer 1: Single Shared WebGL2 BattlefieldCanvas (strictly 1 <canvas>, 2D fallback on webglcontextlost) */}
        <BattlefieldCanvas
          themeId={boardThemeId}
          occupants={boardOccupants}
          showPerfHud={showPerfHud}
          onTogglePerfHud={() => setShowPerfHud((prev) => !prev)}
          onToyTriggered={handleToyTriggered}
          className="h-full w-full"
        />

        {/* Layer 2: Hearthstone 16:9 Tabletop Gameplay HUD */}
        <div className="pointer-events-none absolute inset-0 z-20 flex flex-col justify-between">
          {/* TOP BAR: Opponent Hand Card-Backs, Opponent Hero, Weapon, Hero Power, Mana & Match Utility Controls */}
          <div className="relative flex items-start justify-between px-3 pt-2">
            {/* Top-Left: Match Info Plaque & Opponent Weapon */}
            <div className="pointer-events-auto flex items-center gap-2">
              <div className="rounded-xl border-2 border-[#c99a45] bg-[#362010]/90 px-2.5 py-1 text-[10px] shadow-md">
                <div className="flex items-center gap-1.5 font-serif font-bold text-[#fae3a8]">
                  <span>{boardTheme.name}</span>
                  <span className="opacity-60">·</span>
                  <span data-testid="match-turn-badge">Turn {match.state.turn_number}</span>
                </div>
                <div className="flex items-center gap-1.5 font-mono text-[9px] text-[#e5cba0]/85">
                  <span data-testid="active-match-id">{match.matchId}</span>
                  <span>·</span>
                  <span>{isYourTurn ? 'Your Turn' : `${match.opponentNickname}'s Turn`}</span>
                </div>
              </div>

              {opponent.hero.weapon && (
                <div
                  data-testid="opponent-weapon-slot"
                  className="flex items-center gap-1.5 rounded-xl border-2 border-[#b88735] bg-[#422814]/95 px-2.5 py-1 text-[10px] font-bold text-[#fff3d2] shadow"
                >
                  <span aria-hidden="true">🗡</span>
                  <span>
                    {opponent.hero.weapon.attack}/{opponent.hero.weapon.durability}
                  </span>
                </div>
              )}
            </div>

            {/* Top-Center: Opponent Redacted Hand Card-Backs + Opponent Hero Medallion + Opponent Hero Power */}
            <div className="pointer-events-auto flex items-start gap-3">
              {/* Opponent Card Backs */}
              <div
                data-testid="opponent-hand-backs"
                aria-label={`Opponent holds ${match.state.opponent_hand_count} cards`}
                className="mt-1 hidden sm:flex items-center"
              >
                {Array.from({ length: Math.min(10, match.state.opponent_hand_count) }).map((_, i) => (
                  <div
                    key={i}
                    className="pkst-card-back -ml-3 first:ml-0 h-12 w-8 rounded-md"
                    style={{ transform: `rotate(${(i - 2) * 3}deg)` }}
                  />
                ))}
              </div>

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

              {/* Opponent Hero Power Disc (read-only indicator) */}
              <div
                data-testid="opponent-hero-power"
                data-used={opponent.hero.hero_power_used ? 'true' : 'false'}
                title={`${opponentHeroPowerMeta.name}: ${opponentHeroPowerMeta.description}`}
                className="pkst-hero-power-disc mt-2 flex h-12 w-12 flex-col items-center justify-center rounded-full text-center text-[8px] font-bold text-[#fff8e0]"
              >
                <span className="font-mono text-[10px] font-black text-[#a5d8ff]">2</span>
                <span className="max-w-[40px] truncate leading-tight">
                  {opponent.hero.hero_power_used ? 'Used' : opponentHeroPowerMeta.name}
                </span>
              </div>
            </div>

            {/* Top-Right: Opponent Mana/Deck + Audio Mute + Concede (offset from BattlefieldCanvas Perf HUD pill) */}
            <div className="pointer-events-auto mr-28 flex items-center gap-1.5">
              <div
                data-testid="opponent-mana-deck"
                className="flex items-center gap-2 rounded-xl border-2 border-[#b88735] bg-[#362010]/90 px-2.5 py-1 text-[10px] font-bold text-[#fae3a8] shadow"
              >
                <span className="font-mono text-[#a5d8ff]">
                  ◆ {opponent.mana}/{opponent.max_mana}
                </span>
                <span className="opacity-50">|</span>
                <span title="Opponent deck remaining">Deck: {match.state.opponent_deck_count}</span>
              </div>

              <button
                type="button"
                data-testid="match-audio-mute-btn"
                aria-pressed={isMuted}
                onClick={() => audio.toggleMute()}
                title={isMuted ? 'Unmute Match Audio' : 'Mute Match Audio'}
                className="cursor-pointer rounded-lg border border-[#c99a45] bg-[#462a14]/95 px-2 py-1 text-xs font-bold text-[#fae8bc] shadow hover:brightness-110"
              >
                {isMuted ? '🔇' : '🔊'}
              </button>

              {!match.ended && (
                <button
                  type="button"
                  data-testid="match-concede-btn"
                  onClick={() =>
                    client.sendAction({ Concede: { player: match.yourPlayerId } })
                  }
                  className="cursor-pointer rounded-lg border border-[#b57a3c] bg-[#6e2418]/92 px-2.5 py-1 text-[10px] font-extrabold uppercase tracking-wider text-[#fff2d6] shadow hover:brightness-110"
                >
                  Concede
                </button>
              )}
            </div>
          </div>

          {/* CENTER BATTLEFIELD: 7-Slot Opponent Row + Burning Rope + 7-Slot Player Row */}
          <div className="relative flex flex-1 flex-col items-center justify-center gap-2 px-24">
            {/* Opponent Disconnected Banner */}
            {match.opponentDisconnected && (
              <div
                role="status"
                data-testid="match-opponent-disconnected"
                className="pointer-events-auto rounded-full border-2 border-[#e5b858] bg-[#4f2c12]/95 px-4 py-1 text-xs font-bold text-[#fff3cc] shadow-lg"
              >
                {match.opponentNickname} disconnected — waiting {match.opponentDisconnected.graceSeconds}s for reconnect…
              </div>
            )}

            {/* Opponent 7-Slot Minion Row */}
            <div
              data-testid="opponent-board-row"
              className="pointer-events-auto flex min-h-[126px] min-w-[440px] max-w-[92%] items-center justify-center gap-2.5 rounded-2xl border border-[#c99a45]/45 bg-[#2a1a0e]/28 px-4 py-1"
            >
              {opponent.board.length === 0 ? (
                <span className="font-serif text-[11px] italic text-[#f3dfb8]/70">
                  Opponent battlefield empty
                </span>
              ) : (
                opponent.board.slice(0, 7).map((m) => {
                  const targetRef: TargetRef = { Minion: m.entity_id };
                  const valid = isTargetValid(targetRef);
                  const token = minionToTokenData(m, true, false);
                  return (
                    <div
                      key={m.entity_id}
                      ref={(el) => {
                        minionRefs.current[m.entity_id] = el;
                      }}
                      className="scale-[0.84] origin-center"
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
                })
              )}
            </div>

            {/* 15s Burning Turn Rope Bar */}
            {match.rope && ropeRemainingMs !== null && (
              <div
                data-testid="turn-rope-bar"
                role="status"
                className="pointer-events-none relative my-0.5 flex h-3 w-[72%] items-center rounded-full border border-[#8f5e24] bg-[#29170a]/85 px-1 shadow-md"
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

            {/* Player 7-Slot Minion Row & Play-Card Drop Zone */}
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
                'pointer-events-auto flex min-h-[126px] min-w-[440px] max-w-[92%] items-center justify-center gap-2.5 rounded-2xl border-2 px-4 py-1 transition-all duration-150',
                isSelectingUntargetedCard || dragState?.mode === 'play'
                  ? 'cursor-pointer border-[#8ce99a] bg-[#2e4d20]/45 shadow-[0_0_20px_rgba(116,207,78,0.4)]'
                  : 'border-[#c99a45]/45 bg-[#2a1a0e]/25',
              ].join(' ')}
            >
              {viewer.board.length === 0 ? (
                <span className="font-serif text-[11px] italic text-[#f3dfb8]/80">
                  {isSelectingUntargetedCard
                    ? 'Click here to play card onto the battlefield'
                    : 'Summon Pokemon minions here (up to 7)'}
                </span>
              ) : (
                viewer.board.slice(0, 7).map((m) => {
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
                      className="scale-[0.84] origin-center"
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
                })
              )}
            </div>
          </div>

          {/* BOTTOM EDGE: Player Hero, Weapon, Hero Power, Fanned HandArc, TypeBurstGauge & Mana/Overload Tray */}
          <div className="relative flex items-end justify-between px-3 pb-1.5">
            {/* Bottom-Left: Weapon + Player Hero Medallion + 2-Mana Hero Power Disc */}
            <div className="pointer-events-auto flex items-end gap-2.5 pb-1">
              {/* Player Weapon Slot */}
              <div
                data-testid="player-weapon-slot"
                className={[
                  'flex h-14 w-14 flex-col items-center justify-center rounded-xl border-2 text-center shadow-md',
                  viewer.hero.weapon
                    ? 'border-[#f0cb72] bg-gradient-to-b from-[#6e4620] to-[#3b210d] text-[#fff6dc]'
                    : 'border-[#8c6b3a]/60 bg-[#2a180c]/75 text-[#c7b08a]/65',
                ].join(' ')}
              >
                {viewer.hero.weapon ? (
                  <>
                    <span className="text-sm" aria-hidden="true">
                      🗡
                    </span>
                    <span className="font-mono text-[11px] font-black">
                      {viewer.hero.weapon.attack}/{viewer.hero.weapon.durability}
                    </span>
                  </>
                ) : (
                  <span className="font-serif text-[9px] font-bold uppercase">Weapon</span>
                )}
              </div>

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

              {/* Interactive 2-Mana Hero Power Disc */}
              <button
                type="button"
                data-testid="hero-power-button"
                data-used={viewer.hero.hero_power_used ? 'true' : 'false'}
                data-ready={viewerHeroPowerReady ? 'true' : 'false'}
                disabled={!viewerHeroPowerReady}
                onClick={handleHeroPowerClick}
                title={`${viewerHeroPowerMeta.name} (${viewerHeroPowerMeta.cost} Mana): ${viewerHeroPowerMeta.description}`}
                className={[
                  'pkst-hero-power-disc relative flex h-16 w-16 flex-col items-center justify-center rounded-full text-center text-[#fff8e0]',
                  viewerHeroPowerReady ? 'cursor-pointer ring-2 ring-[#8ce99a]' : 'cursor-not-allowed',
                  selection?.kind === 'hero_power' ? 'ring-4 ring-[#fae082] scale-105' : '',
                ]
                  .filter(Boolean)
                  .join(' ')}
              >
                <span className="absolute -top-2 flex h-5 w-5 items-center justify-center rounded-full border border-[#d0ebff] bg-[#1956a6] font-mono text-[10px] font-black text-white shadow">
                  {viewerHeroPowerMeta.cost}
                </span>
                <span className="px-1 font-serif text-[9px] font-extrabold leading-tight">
                  {viewer.hero.hero_power_used ? 'Used' : viewerHeroPowerMeta.name}
                </span>
              </button>
            </div>

            {/* Bottom-Center: Fanned HandArc */}
            <div className="pointer-events-auto flex flex-1 justify-center">
              <HandArc
                className="scale-[0.76] origin-bottom !pt-1 !pb-0"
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
                    // Check if dropped on a valid target minion or hero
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

                  // Non-targeted card: play if released above hand area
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

            {/* Bottom-Right: TypeBurstGauge + Mana Crystals & Overload Tray */}
            <div className="pointer-events-auto flex flex-col items-end gap-1.5 pb-1">
              <div className="scale-[0.84] origin-bottom-right">
                <TypeBurstGauge
                  charges={viewer.hero.type_burst_charges}
                  active={typeBurstActive}
                  disabled={!isYourTurn}
                  onToggle={handleToggleTypeBurst}
                />
              </div>

              {/* Carved Mana Crystal & Overload Tray */}
              <div
                data-testid="mana-crystal-tray"
                className="flex flex-col items-end gap-1 rounded-xl border-2 border-[#c99a45] bg-[#362010]/94 px-2.5 py-1.5 shadow-lg"
              >
                <div className="flex items-center gap-2">
                  <span
                    data-testid="mana-readout"
                    className="font-mono text-xs font-extrabold text-[#a5d8ff]"
                  >
                    {viewer.mana} / {viewer.max_mana}
                  </span>
                  {viewer.overloaded_mana > 0 && (
                    <span
                      data-testid="mana-overloaded-badge"
                      className="rounded border border-[#d4a654] bg-[#5c3c1e] px-1.5 py-[1px] text-[9px] font-bold text-[#ffd89b]"
                    >
                      🔒 {viewer.overloaded_mana} Locked
                    </span>
                  )}
                  {viewer.next_turn_overload > 0 && (
                    <span
                      data-testid="mana-next-overload-badge"
                      className="rounded border border-[#e07a3d] bg-[#632c14] px-1.5 py-[1px] text-[9px] font-bold text-[#ffd1b3]"
                    >
                      ⚡ Next: -{viewer.next_turn_overload}
                    </span>
                  )}
                </div>

                <div className="flex items-center gap-1" aria-label="Mana crystals">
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
            </div>
          </div>

          {/* LEFT VERTICAL ACTION HISTORY BAR */}
          <aside
            data-testid="action-history-bar"
            aria-label="Action history"
            className="pkst-history-rail pointer-events-auto absolute left-2.5 top-1/2 z-20 flex max-h-[56%] w-[148px] -translate-y-1/2 flex-col gap-1 overflow-y-auto rounded-xl p-2"
          >
            <div className="border-b border-[#b5883e]/50 pb-1 font-serif text-[10px] font-extrabold uppercase tracking-wider text-[#f3d48c]">
              Battle Log
            </div>
            {historyEntries.length === 0 ? (
              <p className="py-2 text-[10px] italic text-[#dfcaa4]/75">
                Duel begins on {boardTheme.name}…
              </p>
            ) : (
              historyEntries.map((entry) => (
                <div
                  key={entry.id}
                  data-testid="action-history-item"
                  className={[
                    'rounded-lg border px-1.5 py-1 text-[10px] leading-tight',
                    entry.tone === 'burst'
                      ? 'border-[#f5c742] bg-[#6e2a12]/85 text-[#fff6db]'
                      : entry.tone === 'combat'
                        ? 'border-[#b86f42] bg-[#4a2614]/80 text-[#fae7cc]'
                        : 'border-[#8f6a38]/60 bg-[#2e1b0d]/80 text-[#ead6b3]',
                  ].join(' ')}
                >
                  <div className="flex items-center gap-1 font-bold">
                    <span aria-hidden="true">{entry.icon}</span>
                    <span className="truncate">{entry.label}</span>
                  </div>
                  <div className="truncate text-[9px] opacity-80">{entry.detail}</div>
                </div>
              ))
            )}
          </aside>

          {/* RIGHT SIDE: End Turn Bronze Button + Player Deck Stack */}
          <aside className="pointer-events-auto absolute right-3 top-1/2 z-20 flex -translate-y-1/2 flex-col items-center gap-2">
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
              className="pkst-end-turn-btn cursor-pointer rounded-full px-4 py-2.5 font-serif text-xs font-black uppercase tracking-wider"
            >
              {isYourTurn ? 'End Turn' : 'Enemy Turn'}
            </button>

            <div
              data-testid="player-deck-counter"
              className="rounded-xl border-2 border-[#b88735] bg-[#362010]/92 px-2.5 py-1 text-center text-[10px] font-bold text-[#fae3a8] shadow"
            >
              <div>Deck: {viewer.deck_count}</div>
              {viewer.deck_count === 0 && (
                <div className="text-[9px] text-[#ff9a8b]">
                  Fatigue ({viewer.fatigue_counter + 1})
                </div>
              )}
            </div>
          </aside>

          {/* Super Effective / Type Burst Impact Callout */}
          {impactCallout && (
            <div
              data-testid="type-burst-callout"
              data-tone={impactCallout.tone}
              className="pkst-super-effective-callout pointer-events-none absolute left-1/2 top-1/2 z-40 rounded-2xl border-4 border-[#fae187] bg-gradient-to-b from-[#b82918] via-[#8c1d10] to-[#541008] px-6 py-3 text-center shadow-2xl"
            >
              <div className="font-mono text-2xl font-black text-[#ffe066]">
                {impactCallout.multiplier} {impactCallout.headline}
              </div>
              <div className="mt-0.5 font-serif text-xs font-bold text-[#fff4d6]">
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
