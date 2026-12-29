import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  assetManifest,
  getAssetsByDexId,
  moveArtwork,
  getHeroByClass,
  getLeagueBossPortrait,
  getTokenById,
  type HeroClass,
  type PokemonType,
} from '../assets/manifest';
import { matchAudio, type MatchAudioEngine } from '../audio/matchAudio';
import { BattlefieldCanvas } from '../boards/BattlefieldCanvas';
import type { SlotOccupant, ToyTriggerEvent } from '../boards/boardManager';
import { BOARD_THEMES, getBoardArtUrl, getBoardTheme, type BoardThemeId } from '../boards/boardThemes';
import { AudioControl } from '../components/AudioControl';
import { CardRowList } from '../components/CardRow';
import { CardView, type CardViewData } from '../components/CardView';
import { GameIcon, type GameIconName } from '../components/GameIcon';
import { HandArc, type HandCardEntry, type ScreenPoint } from '../components/HandArc';
import { HERO_POWER_META, type HeroPowerUiMeta } from '../components/heroPowers';
import {
  MinionToken,
  type EvolvePreviewData,
  type MinionTokenData,
} from '../components/MinionToken';
import { BUCKET_TIER_STYLE } from '../components/TowerPanel';
import {
  PartnerPedestal,
  PartnerQuickMenu,
  PartnerResultSpotlight,
  computePartnerCoachSignal,
  type LiveBoardTarget,
  type PartnerMenuTab,
} from '../components/PartnerCompanion';
import { TargetingArrow } from '../components/TargetingArrow';
import { TypeBurstGauge } from '../components/TypeBurstGauge';
import { STAGE_HEIGHT, STAGE_WIDTH, useStageFit } from '../components/useStageFit';
import {
  KEYWORD_META,
  POKEMON_TYPE_META,
  calculateTypeDamage,
  type CardKeyword,
  type TypeDamagePreview,
} from '../components/typeEffectiveness';
import {
  applySpellDamageToText,
  computeSpellDamageBreakdown,
  extractSpellBaseDamage,
  isSpellDamageBoostedCard,
} from '../components/spellDamage';
import { abilityPulse, boardAmbience } from '../fx/effects';
import type { FxEngine } from '../fx/fxEngine';
import { prefersReducedMotion } from '../fx/FxSurface';
import { matchInputTelemetry } from '../state/inputTelemetry';
import {
  hydrateSession,
  resolveAccountPartner,
  syncAccountEconomy,
  useAuthStore,
} from '../state/authStore';
import { fetchEconomyStatus, getCatalogCard, type QuestSummary } from '../state/collectionApi';
import {
  abandonTowerRun,
  continueTowerEndless,
  fetchTowerStatus,
  rerollTowerDraft,
  submitTowerDraft,
  type PendingTowerDraft,
  type TowerRunSummary,
} from '../state/metaApi';
import { fetchQuestHub } from '../state/questApi';
import type { QuestSubTab } from './QuestHubPage';
import {
  canActivateTypeGuard,
  canAttackWith,
  canEndTurn,
  canPlayCard,
  evolveBasesFor,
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
  type PartnerEmoteKind,
  type PassiveEffect,
  type PlayerId,
  type RopeState,
  type TargetRef,
  type ValidAction,
  type WeaponState,
} from '../state/matchClient';
import { MULLIGAN_DEAL_MS, TableDirector } from './matchDirector';
import { useMatchPlayback, type BattleSpeedMultiplier } from './useMatchPlayback';
import './match.css';
import { serverText, t } from '../i18n';

export interface MatchPageProps {
  match: ActiveMatchState;
  client?: MatchClient;
  audio?: MatchAudioEngine;
  onReturnToLobby?: () => void;
  onOpenQuests?: (subTab?: QuestSubTab) => void;
}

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
  'Burn',
  'Toxic',
  'Paralyze',
  'Sleep',
  'Confuse',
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

/** Card id the server sends when the opponent plays a card you may not see. */
const HIDDEN_CARD_ID = 'redacted';
const COIN_CARD_ID = 'the_coin';
const COIN_ARTWORK = '/ui/coin.webp';
const TOWER_POKE_BALL_ID = 'tower_poke_ball';
const TOWER_ULTRA_BALL_ID = 'tower_ultra_ball';
const BATTLE_SPEED_STORAGE_KEY = 'pokestone_battle_speed';

function readStoredBattleSpeed(): BattleSpeedMultiplier {
  try {
    const raw = window.localStorage.getItem(BATTLE_SPEED_STORAGE_KEY);
    if (raw === '2') return 2;
    if (raw === '4') return 4;
  } catch {
    // Ignore storage access failures in private/test environments.
  }
  return 1;
}

function resolveCardName(cardId: string): string {
  if (cardId === HIDDEN_CARD_ID) return t('a Secret');
  const catalog = getCatalogCard(cardId);
  if (catalog) return catalog.name;
  const token = getTokenById(cardId);
  if (token) return token.name;
  if (cardId === COIN_CARD_ID || cardId === 'token_the_coin') return t('The Coin');
  if (cardId === TOWER_POKE_BALL_ID) return t('Poké Ball');
  if (cardId === TOWER_ULTRA_BALL_ID) return t('Ultra Ball');
  return cardId.replace(/_/g, ' ');
}

function resolveCardArtwork(cardId: string): string | undefined {
  if (cardId === COIN_CARD_ID || cardId === 'token_the_coin') return COIN_ARTWORK;
  if (cardId === TOWER_POKE_BALL_ID) return assetManifest.items.poke_ball?.iconUrl;
  if (cardId === TOWER_ULTRA_BALL_ID) return assetManifest.items.ultra_ball?.iconUrl;
  const card = getCatalogCard(cardId);
  if (card && card.kind !== 'Minion') return moveArtwork(cardId);
  const dexId = card?.dexId ?? getTokenById(cardId)?.dexId;
  return dexId === undefined || dexId <= 0 ? undefined : getAssetsByDexId(dexId).officialArtworkRegular;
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
      evolvesFromName: catalog.evolvesFromName,
      text: catalog.text,
    };
  }
  if (card.card_id === COIN_CARD_ID || card.card_id === 'token_the_coin') {
    return {
      cardId: card.card_id,
      name: resolveCardName(card.card_id),
      dexId: 0,
      artworkUrl: COIN_ARTWORK,
      heroClass: 'Neutral',
      pokemonType: 'Normal',
      kind: 'Spell',
      rarity: 'Common',
      finish,
      cost: card.cost,
      keywords: [],
      text: t('Gain 1 Mana Crystal this turn only.'),
    };
  }
  if (card.card_id === TOWER_POKE_BALL_ID || card.card_id === TOWER_ULTRA_BALL_ID) {
    const isUltra = card.card_id === TOWER_ULTRA_BALL_ID;
    return {
      cardId: card.card_id,
      name: resolveCardName(card.card_id),
      dexId: 0,
      artworkUrl: isUltra
        ? assetManifest.items.ultra_ball?.iconUrl
        : assetManifest.items.poke_ball?.iconUrl,
      heroClass: 'Neutral',
      pokemonType: 'Normal',
      kind: 'Spell',
      rarity: isUltra ? 'Rare' : 'Common',
      finish,
      cost: card.cost,
      keywords: [],
      text: isUltra
        ? t('High catch rate! Throw at a weakened enemy Pokémon to capture it for your run & collection.')
        : t('Throw at a weakened enemy Pokémon to capture it for your run & collection.'),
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
  isWild = false,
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
    divineShield: m.divine_shield,
    stealth: m.stealth,
    frozen: m.frozen,
    status: m.status ?? null,
    confusedTurns: m.confused_turns ?? 0,
    windfury: keywords.includes('Windfury'),
    poisonous: keywords.includes('Poisonous'),
    lifesteal: keywords.includes('Lifesteal'),
    deathrattle: keywords.includes('Deathrattle'),
    spellDamage: m.silenced ? 0 : Math.max(0, m.spell_damage ?? 0),
    ongoing: catalog?.ongoing && !m.silenced,
    typeGuard: Boolean(m.type_guard),
    canAttack,
    isEnemy,
    isWild,
  };
}

interface BattleTooltipNote {
  id: string;
  title: string;
  description: string;
}

function collectCardKeywords(card: CardViewData): CardKeyword[] {
  const seen = new Set<CardKeyword>();
  const out: CardKeyword[] = [];
  for (const kw of card.keywords ?? []) {
    if (KNOWN_KEYWORDS.has(kw) && !seen.has(kw)) {
      seen.add(kw);
      out.push(kw);
    }
  }
  if ((card.spellDamage ?? 0) > 0 && !seen.has('SpellDamage')) {
    seen.add('SpellDamage');
    out.push('SpellDamage');
  }
  return out;
}

function buildCardTooltipNotes(card: CardViewData): BattleTooltipNote[] {
  const notes: BattleTooltipNote[] = [];
  if (card.evolvesFromName) {
    notes.push({
      id: 'Evolve',
      title: t('Evolve onto {0}', card.evolvesFromName),
      description: t(
        'Pay only the mana difference. Gains +1/+1, heals to full, unfreezes, keeps buffs, and can attack again. Can also be played normally for full mana.',
      ),
    });
  }
  for (const kw of collectCardKeywords(card)) {
    notes.push({
      id: kw,
      title: KEYWORD_META[kw].label,
      description: KEYWORD_META[kw].description,
    });
  }
  return notes;
}

function minionToCardViewData(m: MinionInstance): CardViewData {
  const catalog = getCatalogCard(m.card_id);
  const token = getTokenById(m.card_id);
  const finish = m.finish === 'Golden' ? 'golden' : 'normal';
  const liveKeywords = new Set<CardKeyword>(m.silenced ? [] : toCardKeywords(m.keywords));
  if (!m.silenced && m.divine_shield) liveKeywords.add('DivineShield');
  if (!m.silenced && m.stealth) liveKeywords.add('Stealth');
  if (!m.silenced && m.spell_damage > 0) liveKeywords.add('SpellDamage');

  return {
    cardId: m.card_id,
    name: catalog?.name ?? token?.name ?? resolveCardName(m.card_id),
    dexId: catalog?.dexId ?? token?.dexId ?? 25,
    heroClass: catalog?.heroClass ?? token?.heroClass ?? 'Neutral',
    pokemonType: m.pokemon_type,
    kind: 'Minion',
    rarity: catalog?.rarity ?? 'Common',
    finish,
    cost: catalog?.cost ?? 1,
    attack: m.attack,
    health: m.health,
    keywords: Array.from(liveKeywords),
    spellDamage: m.silenced ? 0 : m.spell_damage,
    evolvesFromName: catalog?.evolvesFromName,
    text: m.silenced ? '' : (catalog?.text ?? ''),
  };
}

function buildMinionTooltipNotes(m: MinionInstance, isWild: boolean): BattleTooltipNote[] {
  const seen = new Set<string>();
  const notes: BattleTooltipNote[] = [];
  const upsertNote = (note: BattleTooltipNote) => {
    if (seen.has(note.id)) {
      const idx = notes.findIndex((n) => n.id === note.id);
      if (idx >= 0) {
        notes[idx] = note;
        return;
      }
    }
    seen.add(note.id);
    notes.push(note);
  };
  const pushKeyword = (kw: CardKeyword) => {
    if (seen.has(kw)) return;
    seen.add(kw);
    notes.push({
      id: kw,
      title: KEYWORD_META[kw].label,
      description: KEYWORD_META[kw].description,
    });
  };

  if (m.silenced) {
    pushKeyword('Silence');
  } else {
    for (const kw of toCardKeywords(m.keywords)) {
      pushKeyword(kw);
    }
    if (m.divine_shield) pushKeyword('DivineShield');
    if (m.stealth) pushKeyword('Stealth');
    if (m.spell_damage > 0) pushKeyword('SpellDamage');
  }
  if (m.frozen) pushKeyword('Freeze');
  if (m.status) {
    const detail =
      m.status.kind === 'Burn'
        ? t('Burned (-{0} ATK · 1 DMG/turn)', m.status.attack_penalty)
        : m.status.kind === 'Toxic'
          ? t('Toxic (Next turn-end DMG: {0})', m.status.next_damage)
          : m.status.kind === 'Sleep'
            ? t('Asleep ({0} turns left · Wakes on damage)', m.status.turns_left)
            : KEYWORD_META.Paralyze.description;
    upsertNote({
      id: m.status.kind,
      title: KEYWORD_META[m.status.kind].label,
      description: detail,
    });
  }
  if ((m.confused_turns ?? 0) > 0) {
    upsertNote({
      id: 'Confuse',
      title: KEYWORD_META.Confuse.label,
      description: t('Confused ({0} turns left · 33% self-hit 2)', m.confused_turns ?? 0),
    });
  }
  if (m.type_guard) {
    upsertNote({
      id: 'TypeGuard',
      title: t('Type Guard'),
      description: t('Type Guard Active'),
    });
  }
  if (isWild) {
    upsertNote({
      id: 'Wild',
      title: t('WILD'),
      description: t('Wild Pokémon — throw a Poké Ball to capture!'),
    });
  }
  return notes;
}

function weaponToCardViewData(w: WeaponState): CardViewData {
  const catalog = getCatalogCard(w.card_id);
  const keywords = toCardKeywords(w.keywords);
  return {
    cardId: w.card_id,
    name: catalog?.name ?? resolveCardName(w.card_id),
    dexId: catalog?.dexId ?? 0,
    heroClass: catalog?.heroClass ?? 'Neutral',
    pokemonType: w.pokemon_type,
    kind: 'Weapon',
    rarity: catalog?.rarity ?? 'Common',
    finish: 'normal',
    cost: catalog?.cost ?? 1,
    attack: w.attack,
    health: w.durability,
    keywords: keywords.length > 0 ? keywords : (catalog?.keywords ?? []),
    text: catalog?.text ?? '',
  };
}

function clampStage(value: number, min: number, max: number): number {
  if (max < min) return min;
  return Math.max(min, Math.min(max, value));
}

function measureElementInStage(
  stageEl: HTMLElement | null,
  el: HTMLElement | null,
  fallback: { cx: number; cy: number; halfW: number; halfH: number },
): { cx: number; cy: number; halfW: number; halfH: number } {
  if (!stageEl || !el) return fallback;
  const sr = stageEl.getBoundingClientRect();
  const er = el.getBoundingClientRect();
  if (sr.width <= 0 || sr.height <= 0 || er.width <= 0 || er.height <= 0) {
    return fallback;
  }
  const turned = sr.height > sr.width;
  const px = er.left + er.width / 2;
  const py = er.top + er.height / 2;
  if (turned) {
    return {
      cx: ((py - sr.top) / sr.height) * STAGE_WIDTH,
      cy: ((sr.right - px) / sr.width) * STAGE_HEIGHT,
      halfW: ((er.height / sr.height) * STAGE_WIDTH) / 2,
      halfH: ((er.width / sr.width) * STAGE_HEIGHT) / 2,
    };
  }
  return {
    cx: ((px - sr.left) / sr.width) * STAGE_WIDTH,
    cy: ((py - sr.top) / sr.height) * STAGE_HEIGHT,
    halfW: ((er.width / sr.width) * STAGE_WIDTH) / 2,
    halfH: ((er.height / sr.height) * STAGE_HEIGHT) / 2,
  };
}

function parseChooseOneOptions(text: string): [string, string] {
  const match = text.match(/(?:Choose One|선택):\s*(.+?)(?:;\s*or|\. 또는)\s*(.+?)\.?$/i);
  if (match) {
    return [match[1].trim(), match[2].trim()];
  }
  return [t('Option A'), t('Option B')];
}

interface ActionHistoryEntry {
  id: string;
  icon: GameIconName;
  artwork?: string;
  cardId?: string;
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
  const who = (pid: unknown) => (pid === viewerId ? t('You') : opponentName);

  if ('TypeGuardActivated' in event) {
    const p = event.TypeGuardActivated as { player: PlayerId };
    return {
      id: `ev-${index}-guard-on`,
      icon: 'burst',
      label: t('Type Guard activated'),
      detail: `${who(p.player)} · ${t('Type Guard')}`,
      tone: 'play',
    };
  }

  if ('TypeGuardTriggered' in event) {
    const p = event.TypeGuardTriggered as {
      owner: PlayerId;
      attack_type: string;
      defender_type: string;
      burst_canceled?: boolean;
    };
    return {
      id: `ev-${index}-guard-hit`,
      icon: 'burst',
      label: p.burst_canceled ? t('Type Guard blocked Burst') : t('Type Guard resisted'),
      detail: `${who(p.owner)}: ${t(p.attack_type)} → ${t(p.defender_type)}`,
      tone: 'burst',
    };
  }

  if ('TypeChanged' in event) {
    const p = event.TypeChanged as { from: string; to: string };
    return {
      id: `ev-${index}-type-change`,
      icon: 'power',
      label: t('Type changed: {0} → {1}', t(p.from), t(p.to)),
      detail: `${t(p.from)} → ${t(p.to)}`,
      tone: 'play',
    };
  }

  if ('InverseRoomActivated' in event) {
    const p = event.InverseRoomActivated as { player: PlayerId; turns: number };
    return {
      id: `ev-${index}-inverse`,
      icon: 'power',
      label: t('Inverse Room ({0})', p.turns),
      detail: `${who(p.player)} · ${t('Inverse Room active')}`,
      tone: 'burst',
    };
  }

  if ('TypeBurstActivated' in event) {
    const p = event.TypeBurstActivated as {
      player: PlayerId;
      attack_type: string;
      defender_type: string;
      effectiveness: string;
    };
    const effLabel =
      p.effectiveness === 'SuperEffective'
        ? t('×2 Super Effective!')
        : p.effectiveness === 'NotVeryEffective'
          ? t('×0.5 Resisted')
          : p.effectiveness === 'Immune'
            ? t('×0 Immune')
            : t('×1 Neutral');
    return {
      id: `ev-${index}-burst`,
      icon: 'burst',
      label: t('Type Burst ({0})', effLabel),
      detail: `${who(p.player)}: ${p.attack_type} → ${p.defender_type}`,
      tone: 'burst',
    };
  }

  if ('MinionReturnedToHand' in event) {
    const p = event.MinionReturnedToHand as { owner: PlayerId; card_id: string };
    return {
      id: `ev-${index}-bounce`,
      icon: 'card',
      artwork: resolveCardArtwork(p.card_id),
      cardId: p.card_id !== HIDDEN_CARD_ID ? p.card_id : undefined,
      label: resolveCardName(p.card_id),
      detail: t('{0} returned to hand', who(p.owner)),
      tone: 'play',
    };
  }

  if ('SpellCountered' in event) {
    const p = event.SpellCountered as { caster: PlayerId; card_id: string };
    return {
      id: `ev-${index}-countered`,
      icon: 'secret',
      cardId: p.card_id !== HIDDEN_CARD_ID ? p.card_id : undefined,
      label: t('Spell countered'),
      detail: `${who(p.caster)}: ${resolveCardName(p.card_id)}`,
      tone: 'burst',
    };
  }

  if ('StatusApplied' in event) {
    const p = event.StatusApplied as { target: TargetRef; status: string };
    return {
      id: `ev-${index}-status-applied`,
      icon: 'power',
      label: t('Status: {0}', t(p.status)),
      detail: t('Status afflicted: {0}', t(p.status)),
      tone: 'burst',
    };
  }

  if ('StatusTriggered' in event) {
    const p = event.StatusTriggered as {
      target: TargetRef;
      status: string;
      damage: number;
      attack_prevented: boolean;
    };
    const detail = p.attack_prevented
      ? p.status === 'Paralyze'
        ? t('Paralyzed — failed to attack!')
        : t('Hurt itself in confusion!')
      : p.status === 'Burn'
        ? t('Burn damage ({0})', p.damage)
        : t('Toxic damage ({0})', p.damage);
    return {
      id: `ev-${index}-status-trig`,
      icon: 'impact',
      label: t('Status: {0}', t(p.status)),
      detail,
      tone: 'combat',
    };
  }

  if ('StatusCleared' in event) {
    const p = event.StatusCleared as { target: TargetRef; status: string };
    return {
      id: `ev-${index}-status-clear`,
      icon: 'check',
      label: t('Status: {0}', t(p.status)),
      detail: t('Status cleared: {0}', t(p.status)),
      tone: 'neutral',
    };
  }

  if ('StatusImmune' in event) {
    const p = event.StatusImmune as { target: TargetRef; status: string; pokemon_type: string };
    return {
      id: `ev-${index}-status-immune`,
      icon: 'secret',
      label: t('IMMUNE TO STATUS!'),
      detail: t('{0} is immune to {1} ({2})', t('Minion'), t(p.status), t(p.pokemon_type)),
      tone: 'neutral',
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
      icon: 'card',
      artwork: resolveCardArtwork(p.card_id),
      cardId: p.card_id !== HIDDEN_CARD_ID ? p.card_id : undefined,
      label: `${resolveCardName(p.card_id)}`,
      detail: t('{0} played ({1} Mana){2}', who(p.player), p.cost_paid, p.type_burst_used ? t(' · Burst') : ''),
      tone: p.type_burst_used ? 'burst' : 'play',
    };
  }

  if ('MinionEvolved' in event) {
    const p = event.MinionEvolved as { player: PlayerId; from_card_id: string; card_id: string };
    return {
      id: `ev-${index}-evolve`,
      icon: 'impact',
      artwork: resolveCardArtwork(p.card_id),
      cardId: p.card_id !== HIDDEN_CARD_ID ? p.card_id : undefined,
      label: t('{0} evolved', resolveCardName(p.from_card_id)),
      detail: t('Became {0}', resolveCardName(p.card_id)),
      tone: 'play',
    };
  }

  if ('AbilityTriggered' in event) {
    const p = event.AbilityTriggered as { owner: PlayerId; card_id: string };
    return {
      id: `ev-${index}-ability`,
      icon: 'power',
      artwork: resolveCardArtwork(p.card_id),
      cardId: p.card_id !== HIDDEN_CARD_ID ? p.card_id : undefined,
      label: resolveCardName(p.card_id),
      detail: t('{0}\'s ability triggered', who(p.owner)),
      tone: 'play',
    };
  }

  if ('HeroPowerUsed' in event) {
    const p = event.HeroPowerUsed as { player: PlayerId; type_burst_used?: boolean };
    return {
      id: `ev-${index}-hp`,
      icon: 'power',
      label: t('Hero Power'),
      detail: t('{0} activated Hero Power{1}', who(p.player), p.type_burst_used ? t(' · Burst') : ''),
      tone: p.type_burst_used ? 'burst' : 'play',
    };
  }

  if ('AttackDeclared' in event) {
    const p = event.AttackDeclared as {
      attacker: TargetRef;
      defender: TargetRef;
      type_burst_used?: boolean;
    };
    const targetLabel = 'Hero' in p.defender ? t('{0} Hero', who(p.defender.Hero)) : t('Minion');
    return {
      id: `ev-${index}-atk`,
      icon: 'swords',
      label: t('Attack → {0}', targetLabel),
      detail: p.type_burst_used ? t('Type Burst Strike') : t('Direct Clash'),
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
            ? t(' (Immune)')
            : '';
    const targetLabel = 'Hero' in p.target ? t('{0} Hero', who(p.target.Hero)) : t('Minion');
    return {
      id: `ev-${index}-dmg`,
      icon: 'impact',
      label: t('{0} DMG', p.amount) + effTag,
      detail: t('Hit {0}', targetLabel),
      tone: p.effectiveness === 'SuperEffective' ? 'burst' : 'combat',
    };
  }

  if ('MinionDied' in event) {
    const p = event.MinionDied as { owner: PlayerId; card_id: string };
    return {
      id: `ev-${index}-die`,
      icon: 'skull',
      artwork: resolveCardArtwork(p.card_id),
      cardId: p.card_id !== HIDDEN_CARD_ID ? p.card_id : undefined,
      label: t('{0} fell', resolveCardName(p.card_id)),
      detail: t('{0}\'s minion defeated', who(p.owner)),
      tone: 'neutral',
    };
  }

  if ('SecretTriggered' in event) {
    const p = event.SecretTriggered as { owner: PlayerId; card_id: string };
    return {
      id: `ev-${index}-secret`,
      icon: 'secret',
      artwork: resolveCardArtwork(p.card_id),
      cardId: p.card_id !== HIDDEN_CARD_ID ? p.card_id : undefined,
      label: t('Secret: {0}', resolveCardName(p.card_id)),
      detail: t('{0}\'s Secret triggered', who(p.owner)),
      tone: 'play',
    };
  }

  if ('WildPokemonCaught' in event) {
    const p = event.WildPokemonCaught as {
      player: PlayerId;
      card_id: string;
      shiny?: boolean;
    };
    const name = resolveCardName(p.card_id);
    return {
      id: `ev-${index}-caught`,
      icon: 'star',
      artwork: resolveCardArtwork(p.card_id),
      cardId: p.card_id !== HIDDEN_CARD_ID ? p.card_id : undefined,
      label: p.shiny ? t('Shiny {0} Caught!', name) : t('{0} Caught!', name),
      detail: t('{0} captured a Pokémon for collection & run!', who(p.player)),
      tone: 'burst',
    };
  }

  if ('CatchAttemptFailed' in event) {
    const p = event.CatchAttemptFailed as {
      card_id: string;
      catch_chance_pct: number;
    };
    return {
      id: `ev-${index}-catch-miss`,
      icon: 'impact',
      artwork: resolveCardArtwork(p.card_id),
      cardId: p.card_id !== HIDDEN_CARD_ID ? p.card_id : undefined,
      label: t('{0} broke free!', resolveCardName(p.card_id)),
      detail: t('Catch rate was {0}% (dealt 1 damage)', p.catch_chance_pct),
      tone: 'combat',
    };
  }

  if ('TurnStarted' in event) {
    const p = event.TurnStarted as { player: PlayerId; turn_number: number };
    return {
      id: `ev-${index}-turn`,
      icon: 'hourglass',
      label: t('Turn {0}', p.turn_number),
      detail: t('{0}\'s turn', who(p.player)),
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
      /** Set once the player picked the minion to evolve and still has to aim its Battlecry. */
      onto?: number;
    }
  | {
      kind: 'attacker';
      attacker: TargetRef;
      attackPower: number;
      pokemonType: PokemonType;
    }
  | {
      kind: 'hero_power';
    }
  | {
      kind: 'type_guard';
    };

/** Time the replaced cards take to fly back to the deck. */
const MULLIGAN_AWAY_MS = 520;

interface ActiveDragState {
  mode: 'play' | 'attack' | 'hero_power' | 'type_guard';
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
  tone: 'super' | 'resist' | 'immune' | 'evolve';
}

function getEvolvePassiveMods(passives?: readonly PassiveEffect[]) {
  let costReduction = 0;
  let extraAttack = 0;
  let extraHealth = 0;
  let firstCardReduction = 0;
  let grantsRushAndDraw = false;
  for (const p of passives ?? []) {
    if (p.kind === 'evolve_bonus') {
      costReduction += p.cost_reduction ?? 0;
      extraAttack += p.bonus_attack ?? 0;
      extraHealth += p.bonus_health ?? 0;
    } else if (p.kind === 'first_card_cost_reduction') {
      firstCardReduction += p.amount ?? 0;
    } else if (p.kind === 'evolve_grants_rush_and_draw') {
      grantsRushAndDraw = true;
    }
  }
  return { costReduction, extraAttack, extraHealth, firstCardReduction, grantsRushAndDraw };
}

function computeEvolveCost(
  cardCost: number,
  onto: MinionInstance,
  player: { active_passives?: readonly PassiveEffect[]; cards_played_this_turn: number },
): number {
  const paid = getCatalogCard(onto.card_id)?.cost ?? 0;
  const { costReduction, firstCardReduction } = getEvolvePassiveMods(player.active_passives);
  const firstDiscount = player.cards_played_this_turn === 0 ? firstCardReduction : 0;
  return Math.max(0, cardCost - paid - costReduction - firstDiscount);
}

function computeEvolvePreview(
  card: CardViewData,
  onto: MinionInstance,
  player: { active_passives?: readonly PassiveEffect[]; cards_played_this_turn: number },
): EvolvePreviewData {
  const mods = getEvolvePassiveMods(player.active_passives);
  const firstDiscount = player.cards_played_this_turn === 0 ? mods.firstCardReduction : 0;
  const effectiveDirectCost = Math.max(0, card.cost - firstDiscount);
  const cost = computeEvolveCost(card.cost, onto, player);
  const baseCat = getCatalogCard(onto.card_id);
  const baseAtk = baseCat?.attack ?? 0;
  const baseHp = baseCat?.health ?? 1;
  const burnRestore = onto.status?.kind === 'Burn' ? onto.status.attack_penalty : 0;
  const bonusAttack = 1 + mods.extraAttack;
  const bonusHealth = 1 + mods.extraHealth;
  return {
    cost,
    savedMana: Math.max(0, effectiveDirectCost - cost),
    targetName: card.name,
    resultingAttack: Math.max(0, (card.attack ?? 0) + (onto.attack + burnRestore) - baseAtk + bonusAttack),
    resultingHealth: Math.max(1, (card.health ?? 1) + onto.max_health - baseHp + bonusHealth),
    bonusAttack,
    bonusHealth,
    healsDamage: onto.health < onto.max_health,
    unfreezes: onto.frozen,
    curesStatus: Boolean(onto.status || (onto.confused_turns ?? 0) > 0),
    refreshesAttack: !onto.summoning_sick && onto.attacks_this_turn > 0,
    grantsRushAndDraw: mods.grantsRushAndDraw,
  };
}

function describePassiveEffect(p: PassiveEffect): { label: string; detail: string } {
  switch (p.kind) {
    case 'starting_armor':
      return {
        label: t('Armor +{0}', p.amount ?? 0),
        detail: t('Begins battle with +{0} Armor.', p.amount ?? 0),
      };
    case 'starting_max_hp':
      return {
        label: t('Max HP +{0}', p.amount ?? 0),
        detail: t('Begins battle with +{0} Max Health.', p.amount ?? 0),
      };
    case 'starting_type_burst_charges':
      return {
        label: t('Burst +{0}', p.extra ?? 0),
        detail: t('Begins battle with +{0} Type Burst charges.', p.extra ?? 0),
      };
    case 'starting_extra_mana':
      return {
        label: t('Mana +{0}', p.extra ?? 0),
        detail: t('Begins battle with +{0} Mana Crystals.', p.extra ?? 0),
      };
    case 'starting_weapon':
      return {
        label: t('Weapon {0}/{1}', p.attack ?? 1, p.durability ?? 1),
        detail: t('Starts equipped with a {0}/{1} weapon.', p.attack ?? 1, p.durability ?? 1),
      };
    case 'starting_token_minion':
      return {
        label: t('Start Totem'),
        detail: t('Starts with a board totem already summoned.'),
      };
    case 'starting_bonus_legendary':
      return {
        label: t('Master Ball'),
        detail: t('Starts with a bonus Golden Legendary costing {0} less.', p.cost_reduction ?? 0),
      };
    case 'passive_spell_damage':
      return {
        label: t('Spell +{0}', p.amount ?? 0),
        detail: t('Permanent Spell Damage +{0}.', p.amount ?? 0),
      };
    case 'end_of_turn_hero_heal':
      return {
        label: t('Leftovers +{0}', p.amount ?? 0),
        detail: t('Restores {0} Hero Health at end of turn.', p.amount ?? 0),
      };
    case 'bonus_heal_amount':
      return {
        label: t('Heal +{0}', p.amount ?? 0),
        detail: t('All healing restores +{0} extra Health.', p.amount ?? 0),
      };
    case 'friendly_death_enemy_hero_damage':
      return {
        label: t('Curse {0}', p.amount ?? 0),
        detail: t('Friendly minion death deals {0} damage to enemy hero.', p.amount ?? 0),
      };
    case 'friendly_minion_attack_bonus':
      return {
        label: t('Choice Band +{0}', p.amount ?? 0),
        detail: t('Summoned minions gain +{0} Attack.', p.amount ?? 0),
      };
    case 'evolve_bonus':
      return {
        label: t('Rare Candy'),
        detail: t(
          'Evolutions cost {0} less and gain +{1}/+{2}.',
          p.cost_reduction ?? 0,
          p.bonus_attack ?? 0,
          p.bonus_health ?? 0,
        ),
      };
    case 'focus_sash':
      return {
        label: t('Focus Sash'),
        detail: t('Survive lethal once at 1 HP and gain +{0} Armor.', p.armor_gain ?? 0),
      };
    case 'max_revive':
      return {
        label: t('Max Revive'),
        detail: t('Revive your first fallen Pokémon with 1 Health.'),
      };
    case 'hero_power_bonus_damage':
      return {
        label: t('Power +{0}', p.amount ?? 0),
        detail: t('Hero Power deals +{0} extra damage.', p.amount ?? 0),
      };
    case 'permanent_inverse_room':
      return {
        label: t('Inverse Room'),
        detail: t('Type Burst matchups are permanently inverted.'),
      };
    case 'first_card_cost_reduction':
      return {
        label: t('Choice Scarf -{0}', p.amount ?? 0),
        detail: t('First card played each turn costs {0} less mana.', p.amount ?? 0),
      };
    case 'golden_card_stat_bonus':
      return {
        label: t('Shiny +{0}/+{1}', p.attack ?? 1, p.health ?? 1),
        detail: t('Golden (Shiny) minions gain +{0}/+{1}.', p.attack ?? 1, p.health ?? 1),
      };
    case 'friendly_minion_health_bonus':
      return {
        label: t('Eviolite +{0} HP', p.amount ?? 2),
        detail: t('All your summoned Pokémon gain +{0} Health.', p.amount ?? 2),
      };
    case 'double_battlecry':
      return {
        label: t('Throat Spray'),
        detail: t('Your Pokémon Battlecries and Combos trigger twice!'),
      };
    case 'double_deathrattle':
      return {
        label: t('Spell Tag'),
        detail: t('Your Pokémon Deathrattles trigger twice!'),
      };
    case 'echo_first_spell':
      return {
        label: t('Multi-Lens'),
        detail: t('The first spell you cast each turn triggers twice!'),
      };
    case 'evolve_grants_rush_and_draw':
      return {
        label: t('Mega Ring'),
        detail: t('Evolving grants Rush and draws 1 card!'),
      };
    case 'king_rock_freeze_on_attack':
      return {
        label: t("King's Rock"),
        detail: t('Your Pokémon attacks Freeze the defending enemy Pokémon.'),
      };
    case 'shell_bell_hero_heal_on_kill':
      return {
        label: t('Shell Bell +{0}', p.amount ?? 2),
        detail: t('Whenever you defeat an enemy Pokémon on your turn, restore 2 Hero Health.'),
      };
    case 'weakness_overkill_burst':
      return {
        label: t('Weakness Policy Orb'),
        detail: t('Super Effective hits deal 3x damage and splash overkill to the enemy hero!'),
      };
    case 'end_of_turn_hand_discount':
      return {
        label: t('Exp. Share -{0}', p.amount ?? 1),
        detail: t('At the end of your turn, reduce the cost of a random card in hand by 1.'),
      };
    case 'turn_start_type_burst_recharge':
      return {
        label: t('Metronome'),
        detail: t('Recharge +1 Type Burst at the start of every turn.'),
      };
    case 'minion_summon_divine_shield':
      return {
        label: t('Assault Vest'),
        detail: t('Your first Pokémon summoned each turn gains Divine Shield.'),
      };
    case 'bonus_card_draw_on_turn1':
      return {
        label: t('Quick Claw +{0}', p.count ?? 1),
        detail: t('Draw {0} extra card at the start of every battle.', p.count ?? 1),
      };
    case 'wild_tower_encounter': {
      const wildName = p.card_id ? resolveCardName(p.card_id) : t('Wild Pokémon');
      return {
        label: p.shiny ? t('Shiny Wild: {0}', wildName) : t('Wild: {0}', wildName),
        detail: t('Wild Pokémon — throw a Poké Ball to capture!'),
      };
    }
    case 'starting_catch_ball':
      return {
        label: p.ball_card_id === TOWER_ULTRA_BALL_ID ? t('Ultra Ball') : t('Poké Ball'),
        detail: t('Starts with a Catch Ball to capture weakened enemy Pokémon.'),
      };
    default:
      return { label: p.kind, detail: p.kind };
  }
}

function PassiveStrip({
  passives,
  testId,
  isEnemy,
}: {
  passives?: PassiveEffect[];
  testId: string;
  isEnemy?: boolean;
}) {
  if (!passives || passives.length === 0) return null;
  const grouped = new Map<string, { label: string; detail: string; count: number }>();
  for (const p of passives) {
    const info = describePassiveEffect(p);
    const existing = grouped.get(info.label);
    if (existing) {
      existing.count += 1;
    } else {
      grouped.set(info.label, { ...info, count: 1 });
    }
  }
  return (
    <div
      data-testid={testId}
      className="pointer-events-auto flex flex-wrap gap-1"
      aria-label={isEnemy ? t('Opponent active rules') : t('Your active rules')}
    >
      {Array.from(grouped.values()).map((item) => (
        <span
          key={item.label}
          title={item.detail}
          className={`rounded border px-1.5 py-0.5 text-[11px] font-bold leading-none shadow-[0_1px_4px_rgba(0,0,0,0.85)] ${
            isEnemy
              ? 'border-[#e09362]/85 bg-[#471710]/90 text-[#ffdec7]'
              : 'border-[#f2c14e]/85 bg-[#291a0a]/90 text-[#ffe9a8]'
          }`}
        >
          {item.label}
          {item.count > 1 ? ` ×${item.count}` : ''}
        </span>
      ))}
    </div>
  );
}

function DeckStack({
  count,
  fatigue,
  cardBack = 'classic',
}: {
  count: number;
  fatigue?: number;
  cardBack?: string;
}) {
  return (
    <div
      className="pkst-deck"
      data-card-back={cardBack}
      data-thick={count > 10 ? 'true' : 'false'}
      data-empty={count === 0 ? 'true' : 'false'}
    >
      <span className="hs-stat-text text-[19px] leading-none text-[#ffe8a3]">{count}</span>
      {count === 0 && fatigue !== undefined && (
        <span className="hs-stat-text mt-1 text-[13px] leading-none text-[#ff9b8c]">-{fatigue}</span>
      )}
    </div>
  );
}

function WeaponMedal({
  weapon,
  testId,
  onMouseEnter,
  onMouseLeave,
}: {
  weapon: NonNullable<HeroState['weapon']>;
  testId: string;
  onMouseEnter?: (e: React.MouseEvent<HTMLDivElement>) => void;
  onMouseLeave?: () => void;
}) {
  return (
    <div
      data-testid={testId}
      title={t('Weapon: {0} Attack, {1} Durability', weapon.attack, weapon.durability)}
      onMouseEnter={onMouseEnter}
      onMouseLeave={onMouseLeave}
      className="pk-medallion relative flex h-[74px] w-[74px] items-center justify-center"
      style={{ '--tone': '#5f6d7c', '--tone-light': '#c4d2de' } as React.CSSProperties}
    >
      <GameIcon name="swords" className="h-9 w-9 text-[#1f1005]" />
      <span className="pkst-orb -left-2" data-kind="attack">
        {weapon.attack}
      </span>
      <span className="pkst-orb -right-2" data-kind="durability">
        {weapon.durability}
      </span>
    </div>
  );
}

/** Two-sided coin: the painted power in front, bare stone once it is spent. */
function HeroPowerCoin({
  heroClass,
  used,
  ready = false,
  selected = false,
}: {
  heroClass: HeroClass;
  used: boolean;
  ready?: boolean;
  selected?: boolean;
}) {
  return (
    <span
      className="pkst-power-coin"
      data-used={used ? 'true' : 'false'}
      data-ready={ready ? 'true' : 'false'}
      data-selected={selected ? 'true' : 'false'}
    >
      <span className="pkst-power-coin__face">
        <img src="/ui/power.webp" alt="" draggable={false} />
        <img src={`/ui/powers/${heroClass}.webp`} alt="" draggable={false} className="pkst-power-coin__art" />
      </span>
      <span className="pkst-power-coin__face pkst-power-coin__face--back">
        <img src="/ui/power-used.webp" alt="" draggable={false} />
      </span>
    </span>
  );
}

/** The card in hand while it is dragged: it follows the pointer and leans into the movement. */
function DraggedCard({
  card,
  at,
  scale,
  rotated,
  cardRef,
  spellDamageBonus = 0,
}: {
  cardRef?: React.Ref<HTMLDivElement>;
  card: CardViewData;
  at: ScreenPoint;
  scale: number;
  rotated: boolean;
  spellDamageBonus?: number;
}) {
  const lastRef = useRef(at);
  const leanRef = useRef(0);
  const travel = rotated ? at.y - lastRef.current.y : at.x - lastRef.current.x;
  if (at !== lastRef.current) {
    leanRef.current = Math.max(-26, Math.min(26, leanRef.current * 0.7 + travel * 0.9));
    lastRef.current = at;
  }
  return (
    <div
      ref={cardRef}
      className="pkst-dragged-card"
      style={{ transform: `translate(${at.x}px, ${at.y}px) rotate(${rotated ? 90 : 0}deg) scale(${scale})` }}
    >
      <div style={{ transform: `translate(-50%, -50%) perspective(700px) rotateY(${leanRef.current}deg) rotate(${leanRef.current * 0.25}deg)` }}>
        <CardView card={card} size="md" hoverable={false} playable spellDamageBonus={spellDamageBonus} />
      </div>
    </div>
  );
}

function HeroPowerTip({ meta, above }: { meta: HeroPowerUiMeta; above: boolean }) {
  return (
    <span className={`pkst-tip pk-paper ${above ? 'bottom-[96px]' : 'top-[84px]'}`}>
      <strong className="block font-[family-name:var(--pk-display)] text-[17px] font-normal">{meta.name}</strong>
      <span className="text-[15px] font-semibold leading-tight">{meta.description}</span>
    </span>
  );
}

type HpZone = 'high' | 'mid' | 'low' | 'empty';

function resolveHpZone(hp: number, maxHp: number): HpZone {
  if (hp <= 0) return 'empty';
  if (hp * 5 <= maxHp) return 'low';
  if (hp * 2 <= maxHp) return 'mid';
  return 'high';
}

function HeroHpBar({
  hp,
  maxHp,
  testId,
}: {
  hp: number;
  maxHp: number;
  testId: string;
}) {
  const safeMax = Math.max(1, maxHp);
  const shownHp = Math.max(0, hp);
  const rawRatio = Math.max(0, Math.min(1, shownHp / safeMax));
  // Keep a minimal red sliver visible at 1 HP, matching main-series Pokemon bars.
  const fillRatio = shownHp > 0 ? Math.max(rawRatio, 0.04) : 0;
  const zone = resolveHpZone(shownHp, safeMax);

  const [prevHp, setPrevHp] = useState(shownHp);
  const [trend, setTrend] = useState<'steady' | 'damage' | 'heal'>('steady');
  if (shownHp !== prevHp) {
    setTrend(shownHp < prevHp ? 'damage' : 'heal');
    setPrevHp(shownHp);
  }

  return (
    <div
      data-testid={`${testId}-hp-bar`}
      data-hp-zone={zone}
      data-trend={trend}
      className="pkst-hp-plate pointer-events-none absolute -bottom-[2px] left-1/2 z-30 -translate-x-1/2"
    >
      <div className="pkst-hp-bar__gauge" aria-hidden="true">
        <span className="pkst-hp-bar__tag">HP</span>
        <span className="pkst-hp-bar__track">
          <span
            data-testid={`${testId}-hp-trail`}
            className="pkst-hp-bar__trail"
            style={{ transform: `scaleX(${fillRatio})` }}
          />
          <span
            data-testid={`${testId}-hp-fill`}
            className="pkst-hp-bar__fill"
            style={{ transform: `scaleX(${fillRatio})` }}
          />
          <span className="pkst-hp-bar__ticks" />
        </span>
      </div>
      <div className="pkst-hp-bar__meta">
        <span data-testid={`${testId}-hp`} className="pkst-hp-bar__value">
          {shownHp}
          <span className="pkst-hp-bar__sep">/</span>
          <span className="pkst-hp-bar__max">{safeMax}</span>
        </span>
      </div>
    </div>
  );
}

function HeroMedallion({
  hero,
  label,
  portraitSrc,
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
  portraitSrc?: string;
  isEnemy: boolean;
  secretCount: number;
  targetable: boolean;
  targeted: boolean;
  canAttack?: boolean;
  damagePreview?: TypeDamagePreview | null;
  onClick?: (e: React.MouseEvent<HTMLDivElement>) => void;
  onPointerDown?: (e: React.PointerEvent<HTMLDivElement>) => void;
  onMouseEnter?: () => void;
  onMouseLeave?: () => void;
  medallionRef?: (el: HTMLDivElement | null) => void;
  testId: string;
}) {
  const heroMeta = getHeroByClass(hero.class);
  const typeMeta = POKEMON_TYPE_META[hero.primary_type];
  const heroAttack = (hero.weapon ? hero.weapon.attack : 0) + (hero.temp_attack ?? 0);
  // Overkill damage leaves the server's value below zero.
  const shownHp = Math.max(0, hero.hp);

  return (
    <div
      ref={medallionRef}
      data-testid={testId}
      data-targetable={targetable ? 'true' : 'false'}
      data-targeted={targeted ? 'true' : 'false'}
      role="button"
      tabIndex={0}
      aria-label={`${label} (${t(hero.class)}, ${t('{0} HP', `${shownHp}/${hero.max_hp}`)}${hero.armor > 0 ? t(', {0} Armor', hero.armor) : ''})`}
      onClick={onClick}
      onPointerDown={onPointerDown}
      onMouseEnter={onMouseEnter}
      onMouseLeave={onMouseLeave}
      className={[
        'pkst-hero-arch relative flex h-[116px] w-[108px] shrink-0 select-none items-center justify-center',
        canAttack
          ? 'cursor-grab touch-none active:cursor-grabbing'
          : targetable
            ? 'cursor-pointer'
            : 'cursor-default',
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
          className="pointer-events-none absolute -top-9 left-1/2 z-40 whitespace-nowrap rounded-lg border-2 border-[#f7c85c] bg-gradient-to-b from-[#b82918] to-[#7d150b] px-2.5 py-0.5 font-[family-name:var(--pk-display)] text-[14px] text-[#fff7e0] shadow-lg -translate-x-1/2"
        >
          <span className="mr-1">{damagePreview.multiplierLabel}</span>
          <span>
            {damagePreview.effectiveness === 'Immune'
              ? t('0 DMG · Immune')
              : `${t('{0} DMG', damagePreview.finalDamage)} · ${damagePreview.label}`}
          </span>
        </div>
      )}

      {(canAttack || targetable || targeted) && (
        <span className="pkst-hero-ring" data-tone={targeted ? 'target' : 'ready'} aria-hidden="true" />
      )}

      <div
        className="pkst-hero-scene"
        style={{ backgroundColor: typeMeta.bg, backgroundImage: `url('/ui/types/${hero.primary_type}.webp')` }}
      >
        <img
          src={portraitSrc ?? heroMeta?.trainerPortrait}
          alt={portraitSrc ? label : (heroMeta?.trainerName ?? hero.class)}
          draggable={false}
        />
        {hero.frozen && (
          <div
            data-testid={`${testId}-frozen`}
            className="hs-token-frost"
          />
        )}
      </div>

      <img src="/ui/hero.webp" alt="" draggable={false} className="pkst-hero-frame" />

      {/* Active Secrets Indicator Orbs */}
      {secretCount > 0 && (
        <div
          data-testid={`${testId}-secrets`}
          title={t('{0} active Secret{1}', secretCount, secretCount === 1 ? '' : 's')}
          className="pointer-events-none absolute -right-2 -top-3 z-30 flex h-9 w-9 items-center justify-center rounded-full border-[3px] border-[#fae082] bg-[#5c2b82] text-[#fff8dc] shadow-lg"
        >
          <GameIcon name="secret" className="h-5 w-5" />
        </div>
      )}

      {/* Oversized Attack Orb (Left Flank, above HP bar when Hero has Attack) */}
      {heroAttack > 0 && (
        <div
          data-testid={`${testId}-attack`}
          className="pointer-events-none absolute bottom-[34px] -left-4 z-30 flex h-[46px] w-[46px] items-center justify-center"
        >
          <img src="/ui/attack.webp" alt="" draggable={false} className="absolute inset-0 h-full w-full" />
          <span className="hs-stat-text relative z-10 text-[19px] leading-none text-white">
            {heroAttack}
          </span>
        </div>
      )}

      {/* Main-Series Pokemon-Style HP Bar (Bottom-Center) */}
      <HeroHpBar hp={shownHp} maxHp={hero.max_hp} testId={testId} />

      {/* Metallic Heater Armor Shield (Right Flank, above HP bar) */}
      {hero.armor > 0 && (
        <div
          data-testid={`${testId}-armor`}
          title={t('{0} Armor', hero.armor)}
          className="pointer-events-none absolute -right-3.5 top-[34px] z-30 flex h-[42px] w-[38px] items-center justify-center"
        >
          <img src="/ui/armor.webp" alt="" draggable={false} className="absolute inset-0 h-full w-full" />
          <span className="hs-stat-text relative z-10 text-[18px] leading-none text-white">
            {hero.armor}
          </span>
        </div>
      )}

      {/* Subtle Enemy Type Burst Indicator */}
      {isEnemy && hero.type_burst_charges > 0 && (
        <span
          title={t('Opponent Type Burst charges: {0}', hero.type_burst_charges)}
          className="pointer-events-none absolute -left-4 top-3 z-20 flex items-center rounded-full border-2 border-[#f0c76e] bg-[#7c2411] py-px pl-1 pr-1.5 font-[family-name:var(--pk-display)] text-[13px] leading-none text-[#ffe9a8] shadow"
        >
          <GameIcon name="burst" className="h-3 w-3" />
          {hero.type_burst_charges}
        </span>
      )}
    </div>
  );
}

const ROPE_TOTAL_MS = 15_000;
const ROPE_STAGE_LEFT = 254;
const ROPE_STAGE_WIDTH = 722;
const ROPE_STAGE_CENTER_Y = 358;
const POKEBALL_DIAMETER_PX = 28;
const POKEBALL_ROLL_TOTAL_DEG = (ROPE_STAGE_WIDTH / (Math.PI * POKEBALL_DIAMETER_PX)) * 360;

type TurnTimerPhase = 'calm' | 'warn' | 'urgent';

function getTurnTimerPhase(secondsLeft: number): TurnTimerPhase {
  if (secondsLeft <= 5) return 'urgent';
  if (secondsLeft <= 9) return 'warn';
  return 'calm';
}

interface TurnRopeBarProps {
  rope: RopeState;
  ended: boolean;
  audio: MatchAudioEngine;
  fxRef: React.RefObject<FxEngine | null>;
}

/** Smooth 60fps Poké Ball energy rail rolling left-to-right into the End Turn button. */
const TurnRopeBar: React.FC<TurnRopeBarProps> = React.memo(({ rope, ended, audio, fxRef }) => {
  const totalMs = Math.max(ROPE_TOTAL_MS, rope.remainingMs);
  const clipRef = useRef<HTMLDivElement | null>(null);
  const energyRef = useRef<HTMLDivElement | null>(null);
  const ballAnchorRef = useRef<HTMLDivElement | null>(null);
  const rotorRef = useRef<HTMLSpanElement | null>(null);
  const lastTickKeyRef = useRef<string | null>(null);
  const lastTickSecRef = useRef<number | null>(null);
  const frozenRemainingRef = useRef<number | null>(null);

  const liveRemaining = Math.max(0, rope.remainingMs - Math.max(0, Date.now() - rope.receivedAt));
  if (ended) {
    if (frozenRemainingRef.current === null) {
      frozenRemainingRef.current = liveRemaining;
    }
  } else {
    frozenRemainingRef.current = null;
  }

  const effectiveRemaining = frozenRemainingRef.current ?? liveRemaining;
  const [secondsLeft, setSecondsLeft] = useState<number>(() =>
    Math.ceil(effectiveRemaining / 1000),
  );

  useEffect(() => {
    const ropeKey = `${rope.turnNumber}:${rope.receivedAt}`;
    if (lastTickKeyRef.current !== ropeKey) {
      lastTickKeyRef.current = ropeKey;
      lastTickSecRef.current = null;
    }
    const reduced = prefersReducedMotion();

    const applyFrame = (now: number) => {
      const elapsed = Math.max(0, now - rope.receivedAt);
      const remaining = ended
        ? (frozenRemainingRef.current ?? Math.max(0, rope.remainingMs - elapsed))
        : Math.max(0, rope.remainingMs - elapsed);
      const progress = Math.max(0, Math.min(1, remaining / totalMs));
      const burnedFraction = 1 - progress;
      const burnedPct = burnedFraction * 100;
      const rollDeg = reduced ? 0 : burnedFraction * POKEBALL_ROLL_TOTAL_DEG;

      if (clipRef.current) {
        clipRef.current.style.transform = `translate3d(${burnedPct}%, 0, 0)`;
      }
      if (energyRef.current) {
        energyRef.current.style.transform = `translate3d(${-burnedPct}%, 0, 0)`;
      }
      if (ballAnchorRef.current) {
        ballAnchorRef.current.style.transform = `translate3d(${burnedPct}%, 0, 0)`;
      }
      if (rotorRef.current) {
        rotorRef.current.style.transform = `rotate(${rollDeg}deg)`;
      }

      const sec = Math.ceil(remaining / 1000);
      setSecondsLeft((prev) => (prev === sec ? prev : sec));
      if (!ended && sec > 0 && sec <= 15 && sec !== lastTickSecRef.current) {
        lastTickSecRef.current = sec;
        audio.playRopeTick();
      }
      return { remaining, burnedFraction };
    };

    const first = applyFrame(Date.now());
    if (ended || first.remaining <= 0) return;

    let rafId: number | null = null;
    let intervalId: number | null = null;
    let lastEmitAt = 0;

    if (reduced) {
      intervalId = window.setInterval(() => {
        if (applyFrame(Date.now()).remaining <= 0 && intervalId !== null) {
          window.clearInterval(intervalId);
          intervalId = null;
        }
      }, 250);
    } else {
      const tick = () => {
        const now = Date.now();
        const { remaining, burnedFraction } = applyFrame(now);

        if (remaining > 0 && now - lastEmitAt >= 75) {
          lastEmitAt = now;
          const fx = fxRef.current;
          if (fx) {
            const tipX = ROPE_STAGE_LEFT + burnedFraction * ROPE_STAGE_WIDTH;
            const sec = Math.ceil(remaining / 1000);
            const phase = getTurnTimerPhase(sec);
            const [coreColor, endColor] =
              phase === 'urgent'
                ? ['#ffe2d6', '#ff3526']
                : phase === 'warn'
                  ? ['#fff8c4', '#f5a623']
                  : ['#e2ffd2', '#3fd66a'];
            const angle = Math.PI + (Math.random() - 0.5) * 1.15;
            const speed = (phase === 'urgent' ? 120 : 75) + Math.random() * 85;
            fx.emit({
              shape: phase === 'urgent' ? 'streak' : 'star',
              x: tipX - 6,
              y: ROPE_STAGE_CENTER_Y + (Math.random() - 0.5) * 8,
              vx: Math.cos(angle) * speed,
              vy: Math.sin(angle) * speed - 18,
              gravity: phase === 'urgent' ? 140 : 40,
              drag: 2.6,
              align: phase === 'urgent',
              life: 0.28 + Math.random() * 0.22,
              size: phase === 'urgent' ? 16 : 11,
              endSize: 3,
              stretch: phase === 'urgent' ? 0.16 : 1,
              rot: Math.random() * Math.PI * 2,
              spin: phase === 'urgent' ? 0 : (Math.random() - 0.5) * 5,
              color: coreColor,
              endColor,
              alpha: 0.9,
              fadeIn: 0.06,
            });
          }
        }

        if (remaining > 0) {
          rafId = window.requestAnimationFrame(tick);
        } else {
          rafId = null;
        }
      };
      rafId = window.requestAnimationFrame(tick);
    }

    return () => {
      if (rafId !== null) window.cancelAnimationFrame(rafId);
      if (intervalId !== null) window.clearInterval(intervalId);
    };
  }, [audio, ended, fxRef, rope, totalMs]);

  const progress = Math.max(0, Math.min(1, effectiveRemaining / totalMs));
  const burnedFraction = 1 - progress;
  const burnedPct = burnedFraction * 100;
  const rollDeg = prefersReducedMotion() ? 0 : burnedFraction * POKEBALL_ROLL_TOTAL_DEG;
  const phase = getTurnTimerPhase(secondsLeft);

  return (
    <div
      data-testid="turn-rope-bar"
      role="status"
      data-phase={phase}
      data-urgent={secondsLeft > 0 && secondsLeft <= 5 ? 'true' : 'false'}
      data-extinguished={secondsLeft <= 0 ? 'true' : 'false'}
      className="pkst-rope absolute left-[254px] top-[352px] z-27 w-[722px]"
    >
      <div className="pkst-rope__track" aria-hidden="true">
        <div
          ref={clipRef}
          className="pkst-rope__clip"
          style={{ transform: `translate3d(${burnedPct}%, 0, 0)` }}
        >
          <div
            ref={energyRef}
            className="pkst-rope__energy"
            style={{ transform: `translate3d(${-burnedPct}%, 0, 0)` }}
          >
            <span className="pkst-rope__sheen" />
          </div>
          <span className="pkst-rope__lead-glow" />
        </div>
      </div>
      <div
        ref={ballAnchorRef}
        className="pkst-rope-ball-anchor"
        style={{ transform: `translate3d(${burnedPct}%, 0, 0)` }}
        aria-hidden="true"
      >
        <span className="pkst-rope-ball-wrap">
          <span className="pkst-rope-ball-aura" />
          <span className="pkst-rope-ball-shadow" />
          <span className="pkst-rope-glint pkst-rope-glint--1" />
          <span className="pkst-rope-glint pkst-rope-glint--2" />
          <span className="pkst-rope-glint pkst-rope-glint--3" />
          <span className="pkst-rope-ball">
            <span
              ref={rotorRef}
              className="pkst-rope-ball__rotor"
              style={{ transform: `rotate(${rollDeg}deg)` }}
            >
              <svg viewBox="0 0 28 28" width="28" height="28" aria-hidden="true">
                <path d="M0 14 A14 14 0 0 1 28 14 Z" fill="#dc2d22" />
                <path d="M0 14 A14 14 0 0 0 28 14 Z" fill="#f7f4eb" />
                <rect x="0" y="12" width="28" height="4" fill="#1e1714" />
                <circle cx="14" cy="14" r="5.5" fill="#1e1714" />
                <circle cx="14" cy="14" r="3.6" fill="#d8e1e8" />
              </svg>
            </span>
            <span className="pkst-rope-ball__gloss" />
            <span className="pkst-rope-ball__led" />
          </span>
        </span>
      </div>
      <span className="pk-title pkst-rope__label absolute -top-[36px] right-[18px] text-[19px]">
        {t('Rope: {0}s', secondsLeft)}
      </span>
    </div>
  );
});

export const MatchPage: React.FC<MatchPageProps> = ({
  match: live,
  client = matchClient,
  audio = matchAudio,
  onReturnToLobby,
  onOpenQuests,
}) => {
  const auth = useAuthStore();
  const yourCardBack = live.yourCardBack || auth.account?.equipped_card_back || 'classic';
  const opponentCardBack = live.opponentCardBack || 'classic';
  const fxRef = useRef<FxEngine | null>(null);
  const fxLayerRef = useRef<HTMLDivElement | null>(null);
  const stageRef = useRef<HTMLDivElement | null>(null);
  const audioRef = useRef<MatchAudioEngine>(audio);
  audioRef.current = audio;
  const minionRefs = useRef<Record<number, HTMLDivElement | null>>({});
  const heroRefs = useRef<Record<PlayerId, HTMLDivElement | null>>({ P1: null, P2: null });
  const partnerRefs = useRef<Record<PlayerId, HTMLButtonElement | null>>({ P1: null, P2: null });
  const [partnerReaction, setPartnerReaction] = useState<
    Record<PlayerId, 'none' | 'pet' | 'cheer' | 'flinch' | 'intro'>
  >({ P1: 'intro', P2: 'intro' });
  const partnerReactTimers = useRef<Record<PlayerId, ReturnType<typeof setTimeout> | null>>({
    P1: null,
    P2: null,
  });
  const triggerPartnerReaction = useCallback(
    (player: PlayerId, kind: 'pet' | 'cheer' | 'flinch' | 'intro') => {
      const prevTimer = partnerReactTimers.current[player];
      if (prevTimer) clearTimeout(prevTimer);
      setPartnerReaction((prev) => ({ ...prev, [player]: 'none' }));
      requestAnimationFrame(() => {
        setPartnerReaction((prev) => ({ ...prev, [player]: kind }));
      });
      partnerReactTimers.current[player] = setTimeout(() => {
        setPartnerReaction((prev) => ({ ...prev, [player]: 'none' }));
        partnerReactTimers.current[player] = null;
      }, 620);
    },
    [],
  );
  const triggerPartnerReactionRef = useRef(triggerPartnerReaction);
  triggerPartnerReactionRef.current = triggerPartnerReaction;

  useEffect(() => {
    const t0 = setTimeout(() => {
      setPartnerReaction({ P1: 'none', P2: 'none' });
    }, 620);
    const timers = partnerReactTimers.current;
    return () => {
      clearTimeout(t0);
      if (timers.P1) clearTimeout(timers.P1);
      if (timers.P2) clearTimeout(timers.P2);
    };
  }, [live.matchId]);

  const [revealed, setRevealed] = useState<{
    key: number;
    cardId: string;
    spellDamageBonus?: number;
  } | null>(null);
  const [director] = useState(
    () =>
      new TableDirector({
        fx: () => fxRef.current,
        stage: () => stageRef.current,
        layer: () => fxLayerRef.current,
        minion: (entityId) => minionRefs.current[entityId] ?? null,
        hero: (player) => heroRefs.current[player],
        partner: (player) => partnerRefs.current[player],
        onPartnerReact: (player, kind) => triggerPartnerReactionRef.current(player, kind),
        placedCard: () => placingRef.current,
        handCard: (entityId) =>
          stageRef.current?.querySelector<HTMLElement>(`[data-testid="hand-slot-hand-${entityId}"]`) ?? null,
        reveal: (cardId, spellDamageBonus) =>
          setRevealed((last) => ({ key: (last?.key ?? 0) + 1, cardId, spellDamageBonus })),
        fanfare: () => audioRef.current.playLegendaryEntrance(),
        audio: () => audioRef.current,
      }),
  );
  useEffect(() => () => director.dispose(), [director]);
  const [battleSpeed, setBattleSpeed] = useState<BattleSpeedMultiplier>(() =>
    readStoredBattleSpeed(),
  );
  const handleCycleBattleSpeed = useCallback(() => {
    audio.playUiClick();
    setBattleSpeed((prev) => {
      const next: BattleSpeedMultiplier = prev === 1 ? 2 : prev === 2 ? 4 : 1;
      try {
        window.localStorage.setItem(BATTLE_SPEED_STORAGE_KEY, String(next));
      } catch {
        // Ignore storage write errors.
      }
      return next;
    });
  }, [audio]);
  const { shown: match, isCurrent } = useMatchPlayback(live, director, battleSpeed);

  // Zero-friction in-match Battle Tower continuity state (draft / reroll / campfire / endless choice)
  const [inMatchTowerRun, setInMatchTowerRun] = useState<TowerRunSummary | null>(null);
  const [inMatchTowerDraft, setInMatchTowerDraft] = useState<PendingTowerDraft | null>(null);
  const [inMatchEndlessUnlocked, setInMatchEndlessUnlocked] = useState(false);
  const [inMatchBucket, setInMatchBucket] = useState(0);
  const [inMatchRelic, setInMatchRelic] = useState(0);
  const [inMatchCampAction, setInMatchCampAction] = useState<'none' | 'trim' | 'forge'>('none');
  const [inMatchCampCardIndex, setInMatchCampCardIndex] = useState(0);
  const [inMatchTowerBusy, setInMatchTowerBusy] = useState(false);
  const [inMatchTowerError, setInMatchTowerError] = useState<string | null>(null);

  useEffect(() => {
    setInMatchTowerRun(null);
    setInMatchTowerDraft(null);
    setInMatchEndlessUnlocked(false);
    setInMatchBucket(0);
    setInMatchRelic(0);
    setInMatchCampAction('none');
    setInMatchCampCardIndex(0);
    setInMatchTowerBusy(false);
    setInMatchTowerError(null);
  }, [live.matchId]);

  const endedTowerOutcome =
    match.ended?.metaOutcome?.kind === 'tower' ? match.ended.metaOutcome : null;

  useEffect(() => {
    if (!endedTowerOutcome || !endedTowerOutcome.won || endedTowerOutcome.run_finished) {
      return;
    }
    setInMatchTowerDraft((prev) => prev ?? endedTowerOutcome.pending_draft ?? null);
    setInMatchEndlessUnlocked(!endedTowerOutcome.reached_standard_victory);
    const token = auth.sessionToken;
    if (!token) return;
    let cancelled = false;
    void fetchTowerStatus(token)
      .then((status) => {
        if (cancelled) return;
        const run = status.active_run;
        if (run && run.id === endedTowerOutcome.run_id) {
          setInMatchTowerRun(run);
          if (run.pending_draft) {
            setInMatchTowerDraft(run.pending_draft);
          }
          if (run.status === 'awaiting_draft' || run.endless_mode) {
            setInMatchEndlessUnlocked(true);
          }
        }
      })
      .catch(() => {
        // Fallback smoothly to pending_draft already embedded in MatchEnded.
      });
    return () => {
      cancelled = true;
    };
  }, [
    auth.sessionToken,
    endedTowerOutcome,
  ]);

  const handleInMatchTowerReroll = useCallback(async () => {
    const token = auth.sessionToken;
    if (!token || !endedTowerOutcome) return;
    setInMatchTowerBusy(true);
    setInMatchTowerError(null);
    audio.playCardFlip();
    try {
      const updated = await rerollTowerDraft(token, endedTowerOutcome.run_id);
      setInMatchTowerRun(updated);
      if (updated.pending_draft) {
        setInMatchTowerDraft(updated.pending_draft);
      }
      setInMatchBucket(0);
      setInMatchRelic(0);
    } catch (err) {
      setInMatchTowerError(err instanceof Error ? err.message : t('Could not reroll draft.'));
    } finally {
      setInMatchTowerBusy(false);
    }
  }, [audio, auth.sessionToken, endedTowerOutcome]);

  const handleInMatchEnterEndless = useCallback(async () => {
    const token = auth.sessionToken;
    if (!token || !endedTowerOutcome) return;
    setInMatchTowerBusy(true);
    setInMatchTowerError(null);
    audio.playUiSelect();
    try {
      const updated = await continueTowerEndless(token, endedTowerOutcome.run_id);
      setInMatchTowerRun(updated);
      if (updated.pending_draft) {
        setInMatchTowerDraft(updated.pending_draft);
      }
      setInMatchEndlessUnlocked(true);
    } catch (err) {
      setInMatchTowerError(err instanceof Error ? err.message : t('Could not enter Endless Mode.'));
    } finally {
      setInMatchTowerBusy(false);
    }
  }, [audio, auth.sessionToken, endedTowerOutcome]);

  const handleInMatchClaimVictory = useCallback(async () => {
    const token = auth.sessionToken;
    if (!token || !endedTowerOutcome) return;
    setInMatchTowerBusy(true);
    setInMatchTowerError(null);
    audio.playUiClick();
    try {
      const res = await abandonTowerRun(token, endedTowerOutcome.run_id);
      syncAccountEconomy({ gold: res.gold_balance, dust: res.dust_balance });
      client.clearEndedMatch();
      void hydrateSession();
      onReturnToLobby?.();
    } catch (err) {
      setInMatchTowerError(err instanceof Error ? err.message : t('Could not finish Tower run.'));
      setInMatchTowerBusy(false);
    }
  }, [audio, auth.sessionToken, client, endedTowerOutcome, onReturnToLobby]);

  const handleInMatchConfirmNextFloor = useCallback(async () => {
    const token = auth.sessionToken;
    if (!token || !endedTowerOutcome || !inMatchTowerDraft) return;
    setInMatchTowerBusy(true);
    setInMatchTowerError(null);
    audio.playCardFlip();
    const hasRelics = inMatchTowerDraft.relic_choices.length > 0;
    const deckLen = inMatchTowerRun?.deck.length ?? 0;
    const safeIdx = Math.min(inMatchCampCardIndex, Math.max(0, deckLen - 1));
    try {
      await submitTowerDraft(
        token,
        endedTowerOutcome.run_id,
        inMatchBucket,
        hasRelics ? inMatchRelic : undefined,
        inMatchCampAction === 'none' ? undefined : inMatchCampAction,
        inMatchCampAction === 'none' ? undefined : safeIdx,
      );
      client.startTowerMatch(endedTowerOutcome.run_id);
    } catch (err) {
      setInMatchTowerError(
        err instanceof Error ? err.message : t('Could not advance to the next floor.'),
      );
      setInMatchTowerBusy(false);
    }
  }, [
    audio,
    auth.sessionToken,
    client,
    endedTowerOutcome,
    inMatchBucket,
    inMatchCampAction,
    inMatchCampCardIndex,
    inMatchRelic,
    inMatchTowerDraft,
    inMatchTowerRun?.deck.length,
  ]);

  const viewerIdx = match.yourPlayerId === 'P1' ? 0 : 1;
  const opponentIdx = viewerIdx === 0 ? 1 : 0;
  const viewer = match.state.players[viewerIdx];
  const opponent = match.state.players[opponentIdx];

  const isMulliganPhase = match.state.phase === 'Mulligan';
  // The first turn adds cards to the hand while the opening hand is still being dealt
  const mulliganHandSize = useRef(0);
  if (isMulliganPhase) mulliganHandSize.current = viewer.hand?.length ?? 0;
  const isYourTurnShown =
    match.state.active_player === match.yourPlayerId &&
    match.state.phase === 'Main' &&
    !match.ended;
  // Input waits until the table shows the newest server state.
  const isYourTurn = isYourTurnShown && isCurrent;
  const boardThemeId = useMemo(
    () => resolveBoardThemeId(match.boardTheme),
    [match.boardTheme],
  );
  const boardTheme = useMemo(() => getBoardTheme(boardThemeId), [boardThemeId]);

  const { scale, rotated } = useStageFit();
  const [showPerfHud, setShowPerfHud] = useState(false);
  const [typeBurstActive, setTypeBurstActive] = useState(false);
  const [mulliganReplace, setMulliganReplace] = useState<Set<number>>(() => new Set());
  const [mulliganStep, setMulliganStep] = useState<'choosing' | 'sending' | 'dealing'>('choosing');
  // A dropped card stays where it was let go until the server answers
  const [placing, setPlacing] = useState<{ card: CardViewData; at: ScreenPoint; instanceId: string } | null>(null);
  const placingRef = useRef<HTMLDivElement | null>(null);
  const [selection, setSelection] = useState<ActiveSelection | null>(null);
  const [chooseOnePending, setChooseOnePending] = useState<{
    handIndex: number;
    instanceId: string;
    card: CardViewData;
    options: [string, string];
  } | null>(null);
  const [hoveredTarget, setHoveredTarget] = useState<TargetRef | null>(null);
  const [hoveredHandId, setHoveredHandId] = useState<string | null>(null);
  const [hoveredHistoryCard, setHoveredHistoryCard] = useState<{
    id: string;
    cardId: string;
    detail: string;
    el: HTMLElement | null;
  } | null>(null);
  const [hoveredWeapon, setHoveredWeapon] = useState<{
    side: 'player' | 'opponent';
    el: HTMLElement | null;
  } | null>(null);
  const [hoveredOverlayCard, setHoveredOverlayCard] = useState<{
    key: string;
    card: CardViewData;
    el: HTMLElement | null;
  } | null>(null);
  const [dragState, setDragState] = useState<ActiveDragState | null>(null);
  const [aimPoint, setAimPoint] = useState<ScreenPoint | null>(null);
  const [impactCallout, setImpactCallout] = useState<ImpactCallout | null>(null);
  const [graceSeconds, setGraceSeconds] = useState(0);
  const [toyToast, setToyToast] = useState<string | null>(null);

  const boardDropRef = useRef<HTMLDivElement | null>(null);
  const heroPowerButtonRef = useRef<HTMLButtonElement | null>(null);
  const typeGuardButtonRef = useRef<HTMLButtonElement | null>(null);
  const lastPointerRef = useRef<ScreenPoint | null>(null);
  const heroPowerDragRef = useRef<{
    pointerId: number;
    origin: ScreenPoint;
    started: boolean;
    startedAt: number;
    pointerSamples: number;
    pointerType: string;
    isTrusted: boolean;
  } | null>(null);
  const typeGuardDragRef = useRef<{
    pointerId: number;
    origin: ScreenPoint;
    started: boolean;
    startedAt: number;
    pointerSamples: number;
    pointerType: string;
    isTrusted: boolean;
  } | null>(null);
  const suppressHeroPowerClickRef = useRef(false);
  const suppressTypeGuardClickRef = useRef(false);
  const suppressAttackClickRef = useRef<TargetRef | null>(null);
  const suppressContextMenuRef = useRef(false);
  const suppressNextStageClickRef = useRef(false);
  const handDragActiveRef = useRef(false);
  const mulliganTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const hasActiveTargetingRef = useRef(false);
  hasActiveTargetingRef.current = Boolean(selection || dragState);
  const attackDragRef = useRef<{
    pointerId: number;
    attacker: TargetRef;
    sourceEl: HTMLElement | null;
    attackPower: number;
    pokemonType: PokemonType;
    origin: ScreenPoint;
    started: boolean;
    startedAt: number;
    pointerSamples: number;
    pointerType: string;
    isTrusted: boolean;
  } | null>(null);
  const lastProcessedEventsRef = useRef<readonly GameEvent[] | null>(null);
  const endedSoundPlayedRef = useRef<string | null>(null);
  const matchStartSoundPlayedRef = useRef<string | null>(null);

  // Reset per-match UI state when matchId changes
  useEffect(() => {
    if (mulliganTimerRef.current !== null) {
      window.clearTimeout(mulliganTimerRef.current);
      mulliganTimerRef.current = null;
    }
    setMulliganReplace(new Set());
    setMulliganStep('choosing');
    setSelection(null);
    setChooseOnePending(null);
    setTypeBurstActive(false);
    setHoveredTarget(null);
    setHoveredHandId(null);
    setHoveredHistoryCard(null);
    setHoveredWeapon(null);
    setHoveredOverlayCard(null);
    setDragState(null);
    setAimPoint(null);
    heroPowerDragRef.current = null;
    typeGuardDragRef.current = null;
    attackDragRef.current = null;
    suppressHeroPowerClickRef.current = false;
    suppressTypeGuardClickRef.current = false;
    suppressAttackClickRef.current = null;
    suppressNextStageClickRef.current = false;
    handDragActiveRef.current = false;
    lastProcessedEventsRef.current = null;
    setImpactCallout(null);
    endedSoundPlayedRef.current = null;
    return () => {
      if (mulliganTimerRef.current !== null) {
        window.clearTimeout(mulliganTimerRef.current);
        mulliganTimerRef.current = null;
      }
    };
  }, [match.matchId]);

  // Auto-disarm Type Burst when charges run out or turn ends
  useEffect(() => {
    if (viewer.hero.type_burst_charges <= 0 || !isYourTurnShown) {
      setTypeBurstActive(false);
    }
  }, [viewer.hero.type_burst_charges, isYourTurnShown]);

  // Clear selection whenever turn changes or match ends
  useEffect(() => {
    if (!isYourTurn) {
      setSelection(null);
      setChooseOnePending(null);
      setDragState(null);
      setAimPoint(null);
      setHoveredTarget(null);
      heroPowerDragRef.current = null;
      typeGuardDragRef.current = null;
      attackDragRef.current = null;
      suppressHeroPowerClickRef.current = false;
      suppressTypeGuardClickRef.current = false;
      suppressAttackClickRef.current = null;
    }
  }, [isYourTurn]);

  // Arena-themed Battle BGM + match start gong
  useEffect(() => {
    if (match.ended) {
      audio.stopBgm();
      return;
    }
    audio.setBgm('battle', { boardTheme: boardThemeId });
    if (matchStartSoundPlayedRef.current !== match.matchId) {
      matchStartSoundPlayedRef.current = match.matchId;
      audio.playMatchStart();
    }
  }, [audio, boardThemeId, match.ended, match.matchId]);

  useEffect(() => {
    return () => {
      audio.stopBgm();
    };
  }, [audio]);

  const isHighTension =
    !live.ended &&
    (viewer.hero.hp <= 12 || opponent.hero.hp <= 12 || live.rope !== null || match.rope !== null);

  useEffect(() => {
    audio.setBattleIntensity(isHighTension);
  }, [audio, isHighTension]);

  // Seconds the opponent has left to come back (always driven by live WS state)
  useEffect(() => {
    const absent = live.opponentDisconnected;
    if (!absent) return;
    const update = () =>
      setGraceSeconds(Math.max(0, Math.ceil((absent.disconnectedAt + absent.graceMs - Date.now()) / 1000)));
    update();
    const timer = window.setInterval(update, 500);
    return () => window.clearInterval(timer);
  }, [live.opponentDisconnected]);

  // Process newly arrived server GameEvents for SFX & Super Effective impact callout
  useEffect(() => {
    if (
      match.lastEvents === lastProcessedEventsRef.current ||
      match.lastEvents.length === 0
    ) {
      return;
    }
    lastProcessedEventsRef.current = match.lastEvents;

    const needsFallbackAudio = !director.wasAudioHandled(match.lastEvents);

    let playedSuper = false;
    let playedResist = false;
    let playedImmune = false;
    let playedAttack = false;
    let playedSummon = false;
    let playedCard = false;
    let playedHeroPower = false;
    let playedHeal = false;
    let playedShield = false;
    let playedDeath = false;
    let playedSecret = false;
    let playedWeaponEquip = false;
    let playedWeaponBreak = false;
    let playedFatigue = false;
    let playedBurn = false;
    let playedDeathrattle = false;
    let playedDraw = false;
    let playedGuardActivate = false;
    let playedTypeChange = false;
    let playedInverseRoom = false;

    for (const ev of match.lastEvents) {
      if ('WildPokemonCaught' in ev) {
        const p = ev.WildPokemonCaught as { card_id: string; shiny?: boolean };
        const name = resolveCardName(p.card_id);
        setImpactCallout({
          id: match.lastUpdatedAt,
          headline: p.shiny ? t('SHINY CAUGHT!') : t('CAUGHT!'),
          multiplier: '★',
          detail: t('{0} joined your collection & run!', name),
          tone: 'super',
        });
        audio.playEvolve();
        continue;
      }
      if ('CatchAttemptFailed' in ev) {
        const p = ev.CatchAttemptFailed as { card_id: string; catch_chance_pct: number };
        setImpactCallout({
          id: match.lastUpdatedAt,
          headline: t('BROKE FREE!'),
          multiplier: `${p.catch_chance_pct}%`,
          detail: t('{0} broke free!', resolveCardName(p.card_id)),
          tone: 'resist',
        });
        audio.playNotVeryEffective();
        continue;
      }
      if ('TypeGuardActivated' in ev) {
        if (needsFallbackAudio && !playedGuardActivate) {
          audio.playTypeGuardActivate();
          playedGuardActivate = true;
        }
        continue;
      }
      if ('TypeChanged' in ev) {
        if (needsFallbackAudio && !playedTypeChange) {
          audio.playTypeChange();
          playedTypeChange = true;
        }
        continue;
      }
      if ('InverseRoomActivated' in ev) {
        if (needsFallbackAudio && !playedInverseRoom) {
          audio.playInverseRoom();
          playedInverseRoom = true;
        }
        continue;
      }
      if ('StatusImmune' in ev) {
        const p = ev.StatusImmune as { status: string; pokemon_type: string };
        setImpactCallout({
          id: match.lastUpdatedAt,
          headline: t('IMMUNE TO STATUS!'),
          multiplier: '',
          detail: t('{0} is immune to {1} ({2})', t('Minion'), t(p.status), t(p.pokemon_type)),
          tone: 'immune',
        });
        if (needsFallbackAudio && !playedImmune) {
          audio.playImmune();
          playedImmune = true;
        }
        continue;
      }
      if ('StatusTriggered' in ev) {
        const p = ev.StatusTriggered as {
          status: string;
          damage: number;
          attack_prevented: boolean;
        };
        if (p.attack_prevented) {
          setImpactCallout({
            id: match.lastUpdatedAt,
            headline: p.status === 'Paralyze' ? t('PARALYZED!') : t('CONFUSED!'),
            multiplier: p.damage > 0 ? `-${p.damage}` : '',
            detail:
              p.status === 'Paralyze'
                ? t('Paralyzed — failed to attack!')
                : t('Hurt itself in confusion!'),
            tone: 'resist',
          });
        }
        continue;
      }
      if ('TypeGuardTriggered' in ev) {
        const p = ev.TypeGuardTriggered as {
          attack_type: string;
          defender_type: string;
          effectiveness: string;
          burst_canceled?: boolean;
        };
        if (p.burst_canceled) {
          setImpactCallout({
            id: match.lastUpdatedAt,
            headline: t('Type Guard blocked Burst'),
            multiplier: '×1',
            detail: t('{0} resisted by {1}', t(p.attack_type), t(p.defender_type)),
            tone: 'resist',
          });
          if (needsFallbackAudio && !playedResist) {
            audio.playTypeGuardBlock();
            playedResist = true;
          }
        } else if (p.effectiveness === 'Immune') {
          setImpactCallout({
            id: match.lastUpdatedAt,
            headline: t('IMMUNE!'),
            multiplier: '×0',
            detail: t('{0} is immune to {1}', t(p.defender_type), t(p.attack_type)),
            tone: 'immune',
          });
          if (needsFallbackAudio && !playedImmune) {
            audio.playTypeGuardBlock();
            audio.playImmune();
            playedImmune = true;
          }
        } else if (p.effectiveness === 'NotVeryEffective') {
          setImpactCallout({
            id: match.lastUpdatedAt,
            headline: t('NOT VERY EFFECTIVE'),
            multiplier: '×0.5',
            detail: t('{0} resisted by {1}', t(p.attack_type), t(p.defender_type)),
            tone: 'resist',
          });
          if (needsFallbackAudio && !playedResist) {
            audio.playTypeGuardBlock();
            playedResist = true;
          }
        }
      }
      if ('MinionEvolved' in ev) {
        const p = ev.MinionEvolved as {
          player?: PlayerId;
          from_card_id: string;
          card_id: string;
        };
        const evOwner = match.state.players.find((pl) => pl.id === p.player);
        const mods = getEvolvePassiveMods(evOwner?.active_passives);
        setImpactCallout({
          id: match.lastUpdatedAt,
          headline: t('EVOLVED!'),
          multiplier: '',
          detail: t(
            '{0} → {1} (+{2}/+{3})',
            resolveCardName(p.from_card_id),
            resolveCardName(p.card_id),
            1 + mods.extraAttack,
            1 + mods.extraHealth,
          ),
          tone: 'evolve',
        });
        if (needsFallbackAudio) {
          audio.playEvolve();
        }
        continue;
      }
      if ('TypeBurstActivated' in ev) {
        const p = ev.TypeBurstActivated as {
          attack_type: string;
          defender_type: string;
          effectiveness: string;
        };
        if (p.effectiveness === 'SuperEffective') {
          setImpactCallout({
            id: match.lastUpdatedAt,
            headline: t('SUPER EFFECTIVE!'),
            multiplier: '×2',
            detail: t('{0} crushes {1}', t(p.attack_type), t(p.defender_type)),
            tone: 'super',
          });
          if (needsFallbackAudio && !playedSuper) {
            audio.playSuperEffective();
            playedSuper = true;
          }
        } else if (p.effectiveness === 'NotVeryEffective') {
          setImpactCallout({
            id: match.lastUpdatedAt,
            headline: t('NOT VERY EFFECTIVE'),
            multiplier: '×0.5',
            detail: t('{0} resisted by {1}', t(p.attack_type), t(p.defender_type)),
            tone: 'resist',
          });
          if (needsFallbackAudio && !playedResist) {
            audio.playNotVeryEffective();
            playedResist = true;
          }
        } else if (p.effectiveness === 'Immune') {
          setImpactCallout({
            id: match.lastUpdatedAt,
            headline: t('IMMUNE!'),
            multiplier: '×0',
            detail: t('{0} is immune to {1}', t(p.defender_type), t(p.attack_type)),
            tone: 'immune',
          });
          if (needsFallbackAudio && !playedImmune) {
            audio.playImmune();
            playedImmune = true;
          }
        }
      } else if ('DamageDealt' in ev) {
        const p = ev.DamageDealt as { effectiveness?: string | null; amount: number };
        if (p.effectiveness === 'SuperEffective' && !playedSuper) {
          setImpactCallout({
            id: match.lastUpdatedAt,
            headline: t('SUPER EFFECTIVE!'),
            multiplier: '×2',
            detail: t('{0} Type Burst Damage!', p.amount),
            tone: 'super',
          });
          if (needsFallbackAudio) audio.playSuperEffective();
          playedSuper = true;
        } else if (needsFallbackAudio && !playedAttack && !playedSuper && !playedResist && p.amount > 0) {
          audio.playAttackHit(p.amount);
          playedAttack = true;
        }
      } else if (!needsFallbackAudio) {
        continue;
      } else if ('MinionSummoned' in ev && !playedSummon) {
        audio.playSummonThud();
        playedSummon = true;
      } else if ('CardPlayed' in ev && !playedCard) {
        const p = ev.CardPlayed as { player?: PlayerId; card_id?: string };
        const playedCardMeta = p.card_id ? getCatalogCard(p.card_id) : undefined;
        if (playedCardMeta && playedCardMeta.kind !== 'Minion') {
          const casterPlayer = match.state.players.find((pl) => pl.id === p.player);
          const sdBonus =
            isSpellDamageBoostedCard(playedCardMeta) && casterPlayer
              ? computeSpellDamageBreakdown(casterPlayer).total
              : 0;
          audio.playSpellCast(playedCardMeta.pokemonType, sdBonus);
        } else {
          audio.playCardPlay();
        }
        playedCard = true;
      } else if ('HeroPowerUsed' in ev && !playedHeroPower) {
        audio.playHeroPower();
        playedHeroPower = true;
      } else if ('HealingApplied' in ev && !playedHeal) {
        const p = ev.HealingApplied as { amount?: number };
        if ((p.amount ?? 0) > 0) {
          audio.playHeal();
          playedHeal = true;
        }
      } else if ('DivineShieldPopped' in ev && !playedShield) {
        audio.playShieldBreak();
        playedShield = true;
      } else if ('MinionDied' in ev && !playedDeath) {
        audio.playMinionDeath();
        playedDeath = true;
      } else if ('SecretTriggered' in ev && !playedSecret) {
        audio.playSecretTrigger();
        playedSecret = true;
      } else if ('WeaponEquipped' in ev && !playedWeaponEquip) {
        audio.playWeaponEquip();
        playedWeaponEquip = true;
      } else if ('WeaponDestroyed' in ev && !playedWeaponBreak) {
        audio.playWeaponBreak();
        playedWeaponBreak = true;
      } else if ('FatigueDamage' in ev && !playedFatigue) {
        audio.playFatigue();
        playedFatigue = true;
      } else if ('CardBurned' in ev && !playedBurn) {
        audio.playCardBurn();
        playedBurn = true;
      } else if ('DeathrattleTriggered' in ev && !playedDeathrattle) {
        audio.playDeathrattle();
        playedDeathrattle = true;
      } else if ('CardDrawn' in ev && !playedDraw) {
        audio.playCardDraw();
        playedDraw = true;
      } else if ('AbilityTriggered' in ev) {
        audio.playAbilityTrigger();
      } else if ('TurnStarted' in ev) {
        const p = ev.TurnStarted as { player: PlayerId };
        if (p.player === match.yourPlayerId) {
          audio.playTurnStart();
        }
      }
    }
  }, [audio, director, match.lastEvents, match.lastUpdatedAt, match.state.players, match.yourPlayerId]);

  useEffect(() => {
    if (!revealed) return;
    const timer = window.setTimeout(() => setRevealed(null), 1500);
    return () => window.clearTimeout(timer);
  }, [revealed]);

  const handleFxReady = useCallback(
    (fx: FxEngine) => {
      fxRef.current = fx;
      if (!prefersReducedMotion()) boardAmbience(fx, boardThemeId);
    },
    [boardThemeId],
  );

  // Auto-clear impact callout after animation completes
  useEffect(() => {
    if (!impactCallout) return;
    const t = window.setTimeout(() => setImpactCallout(null), 1950);
    return () => window.clearTimeout(t);
  }, [impactCallout]);

  // Play Victory / Draw / Defeat fanfare once on match end
  useEffect(() => {
    if (!match.ended) return;
    if (endedSoundPlayedRef.current === match.matchId) return;
    endedSoundPlayedRef.current = match.matchId;
    if (match.ended.winner === match.yourPlayerId) {
      audio.playVictoryFanfare();
    } else if (match.ended.winner === null) {
      audio.playDrawFanfare();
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

  const viewerSpellDamageBreakdown = useMemo(
    () => computeSpellDamageBreakdown(viewer),
    [viewer.active_passives, viewer.board],
  );
  const viewerSpellDamage = viewerSpellDamageBreakdown.total;

  const opponentSpellDamageBreakdown = useMemo(
    () => computeSpellDamageBreakdown(opponent),
    [opponent.active_passives, opponent.board],
  );
  const opponentSpellDamage = opponentSpellDamageBreakdown.total;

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
      let evolveReadyCost: number | undefined;
      if (isYourTurn) {
        const bases = evolveBasesFor(match.validActions, idx);
        for (const baseId of bases) {
          const baseMinion = viewer.board.find((m) => m.entity_id === baseId);
          if (!baseMinion) continue;
          const cost = computeEvolveCost(cardInst.cost, baseMinion, viewer);
          evolveReadyCost =
            evolveReadyCost === undefined ? cost : Math.min(evolveReadyCost, cost);
        }
      }
      return {
        instanceId: `hand-${cardInst.entity_id}`,
        card: cardView,
        playable,
        comboActive,
        spellDamageBonus: viewerSpellDamage,
        evolveReadyCost,
      };
    });
  }, [
    isYourTurn,
    match.validActions,
    viewer,
    viewerSpellDamage,
  ]);

  // Valid targets for the currently selected card / attacker / hero power
  const validTargets = useMemo<TargetRef[]>(() => {
    if (!isYourTurn) return [];
    if (dragState?.mode === 'attack' && dragState.attacker) {
      return validTargetsFor(match.validActions, {
        kind: 'attack',
        attacker: dragState.attacker,
      });
    }
    if (dragState?.mode === 'hero_power') {
      return validTargetsFor(match.validActions, { kind: 'hero_power' });
    }
    if (dragState?.mode === 'type_guard') {
      return validTargetsFor(match.validActions, { kind: 'type_guard' });
    }
    if (!selection) return [];
    if (selection.kind === 'card' && selection.onto !== undefined) {
      return validTargetsFor(match.validActions, {
        kind: 'evolve',
        handIndex: selection.handIndex,
        onto: selection.onto,
      });
    }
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
    if (selection.kind === 'type_guard') {
      return validTargetsFor(match.validActions, { kind: 'type_guard' });
    }
    return [];
  }, [dragState, isYourTurn, match.validActions, selection]);

  // Minions the selected card would evolve. Picking one always means evolving it.
  const evolveBases = useMemo<number[]>(
    () =>
      isYourTurn && selection?.kind === 'card' && selection.onto === undefined
        ? evolveBasesFor(match.validActions, selection.handIndex)
        : [],
    [isYourTurn, match.validActions, selection],
  );

  const isTargetValid = useCallback(
    (target: TargetRef): boolean =>
      validTargets.some((t) => targetsEqual(t, target)) ||
      ('Minion' in target && evolveBases.includes(target.Minion)),
    [evolveBases, validTargets],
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
      setAimPoint(null);
      setHoveredTarget(null);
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
      setAimPoint(null);
      setHoveredTarget(null);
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
      setAimPoint(null);
      setHoveredTarget(null);
      return sent;
    },
    [canBurstForAction, client, match.yourPlayerId],
  );

  const getElementCenter = (el: Element | null | undefined): ScreenPoint | null => {
    if (!el) return null;
    const r = el.getBoundingClientRect();
    return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
  };

  const pointFromEvent = (
    e?: { clientX: number; clientY: number } | null,
    fallback?: ScreenPoint | null,
  ): ScreenPoint | null => {
    if (e && (e.clientX !== 0 || e.clientY !== 0)) {
      return { x: e.clientX, y: e.clientY };
    }
    return lastPointerRef.current ?? fallback ?? null;
  };

  const cancelAllTargeting = useCallback(
    (playSound = true) => {
      const wasActive =
        hasActiveTargetingRef.current ||
        handDragActiveRef.current ||
        Boolean(heroPowerDragRef.current?.started) ||
        Boolean(typeGuardDragRef.current?.started) ||
        Boolean(attackDragRef.current?.started);
      hasActiveTargetingRef.current = false;
      handDragActiveRef.current = false;
      heroPowerDragRef.current = null;
      typeGuardDragRef.current = null;
      attackDragRef.current = null;
      suppressHeroPowerClickRef.current = false;
      suppressTypeGuardClickRef.current = false;
      suppressAttackClickRef.current = null;
      setDragState(null);
      setSelection(null);
      setAimPoint(null);
      setHoveredTarget(null);
      if (playSound && wasActive) audio.playUiClick();
    },
    [audio],
  );

  // Begin playing a card from hand (handles Choose One, Targeted, or Non-Targeted)
  const beginPlayHandIndex = useCallback(
    (
      handIndex: number,
      entry: HandCardEntry,
      immediateIfUntargeted: boolean,
      pointerEvent?: { clientX: number; clientY: number } | null,
    ): 'choose_one' | 'targeted' | 'untargeted' | 'played' | 'none' => {
      if (!isYourTurn || !entry.playable) return 'none';
      const playActions = match.validActions.filter(
        (va): va is ValidAction & { action: { PlayCard: Extract<ValidAction['action'], { PlayCard: unknown }>['PlayCard'] } } =>
          'PlayCard' in va.action && va.action.PlayCard.hand_index === handIndex,
      );
      if (playActions.length === 0) {
        // Affordable only as an evolution
        setSelection({
          kind: 'card',
          handIndex,
          instanceId: entry.instanceId,
          card: entry.card,
          chooseOneIndex: null,
        });
        setAimPoint(null);
        return 'untargeted';
      }

      // Check for Choose One (multiple distinct choose_one_index values)
      const chooseIndices = new Set<number>();
      for (const pa of playActions) {
        if (pa.action.PlayCard.choose_one_index !== null) {
          chooseIndices.add(pa.action.PlayCard.choose_one_index);
        }
      }
      if (chooseIndices.size >= 2) {
        audio.playChoiceOpen();
        setChooseOnePending({
          handIndex,
          instanceId: entry.instanceId,
          card: entry.card,
          options: parseChooseOneOptions(entry.card.text),
        });
        setSelection(null);
        setAimPoint(null);
        return 'choose_one';
      }

      const targets = validTargetsFor(match.validActions, {
        kind: 'play_card',
        handIndex,
      });
      if (targets.length > 0) {
        const slotEl = stageRef.current?.querySelector(
          `[data-testid="hand-slot-${entry.instanceId}"]`,
        );
        setSelection({
          kind: 'card',
          handIndex,
          instanceId: entry.instanceId,
          card: entry.card,
          chooseOneIndex: null,
        });
        setAimPoint(pointFromEvent(pointerEvent, getElementCenter(slotEl)));
        return 'targeted';
      }

      if (immediateIfUntargeted) {
        dispatchPlayCard(handIndex, null, null);
        return 'played';
      }
      setSelection({
        kind: 'card',
        handIndex,
        instanceId: entry.instanceId,
        card: entry.card,
        chooseOneIndex: null,
      });
      setAimPoint(null);
      return 'untargeted';
    },
    [audio, dispatchPlayCard, isYourTurn, match.validActions],
  );

  const evolveBaseAt = (handIndex: number, point: ScreenPoint): number | undefined => {
    const padX = Math.max(6, 14 * scale);
    const padY = Math.max(8, 18 * scale);
    let bestId: number | undefined;
    let bestDist = Infinity;
    for (const id of evolveBasesFor(match.validActions, handIndex)) {
      const r = minionRefs.current[id]?.getBoundingClientRect();
      if (!r) continue;
      if (
        point.x >= r.left - padX &&
        point.x <= r.right + padX &&
        point.y >= r.top - padY &&
        point.y <= r.bottom + padY
      ) {
        const dist = Math.hypot(
          point.x - (r.left + r.width / 2),
          point.y - (r.top + r.height / 2),
        );
        if (dist < bestDist) {
          bestDist = dist;
          bestId = id;
        }
      }
    }
    return bestId;
  };

  const dispatchEvolve = useCallback(
    (handIndex: number, onto: number, target: TargetRef | null) => {
      const matching = match.validActions.find(
        ({ action }) =>
          'Evolve' in action &&
          action.Evolve.hand_index === handIndex &&
          action.Evolve.onto === onto &&
          (target === null
            ? action.Evolve.target === null
            : targetsEqual(action.Evolve.target, target)),
      );
      if (!matching || !('Evolve' in matching.action)) return;
      const useBurst =
        typeBurstActive &&
        viewer.hero.type_burst_charges > 0 &&
        matching.can_apply_type_effectiveness;
      client.sendAction({
        Evolve: { ...matching.action.Evolve, apply_type_effectiveness: useBurst },
      });
      if (useBurst) setTypeBurstActive(false);
      setSelection(null);
      setAimPoint(null);
      setHoveredTarget(null);
    },
    [client, match.validActions, typeBurstActive, viewer.hero.type_burst_charges],
  );

  // Evolve at once, or ask for the Battlecry target first
  const beginEvolve = useCallback(
    (
      handIndex: number,
      entry: { instanceId: string; card: CardViewData },
      onto: number,
      point?: ScreenPoint | null,
    ) => {
      const targets = validTargetsFor(match.validActions, { kind: 'evolve', handIndex, onto });
      if (targets.length === 0) {
        dispatchEvolve(handIndex, onto, null);
        return;
      }
      setSelection({
        kind: 'card',
        handIndex,
        instanceId: entry.instanceId,
        card: entry.card,
        chooseOneIndex: null,
        onto,
      });
      setAimPoint(point ?? lastPointerRef.current ?? getElementCenter(minionRefs.current[onto]));
    },
    [dispatchEvolve, match.validActions],
  );

  // Handle clicking a target (minion or hero); returns true when a valid target consumed the click.
  const handleTargetClick = useCallback(
    (target: TargetRef): boolean => {
      if (!selection || !isTargetValid(target)) return false;
      if (selection.kind === 'attacker') {
        dispatchAttack(selection.attacker, target);
      } else if (selection.kind === 'card' && selection.onto !== undefined) {
        dispatchEvolve(selection.handIndex, selection.onto, target);
      } else if (selection.kind === 'card' && 'Minion' in target && evolveBases.includes(target.Minion)) {
        beginEvolve(selection.handIndex, selection, target.Minion);
      } else if (selection.kind === 'card') {
        dispatchPlayCard(selection.handIndex, target, selection.chooseOneIndex);
      } else if (selection.kind === 'hero_power') {
        dispatchHeroPower(target);
      } else if (selection.kind === 'type_guard') {
        client.sendAction({
          ActivateTypeGuard: {
            player: match.yourPlayerId,
            target,
          },
        });
        setSelection(null);
        setAimPoint(null);
        setHoveredTarget(null);
      }
      return true;
    },
    [audio, beginEvolve, client, dispatchAttack, dispatchEvolve, dispatchHeroPower, dispatchPlayCard, evolveBases, isTargetValid, match.yourPlayerId, selection],
  );

  useEffect(() => {
    matchInputTelemetry.resetTurn();
  }, [match.state.turn_number, match.state.active_player, match.matchId]);

  const findTargetAtPoint = useCallback(
    (allowed: readonly TargetRef[], point: ScreenPoint): TargetRef | null => {
      let bestTarget: TargetRef | null = null;
      let bestDistSq = Number.POSITIVE_INFINITY;
      for (const candidate of allowed) {
        const el =
          'Hero' in candidate
            ? heroRefs.current[candidate.Hero]
            : minionRefs.current[candidate.Minion];
        if (!el) continue;
        const r = el.getBoundingClientRect();
        if (
          point.x >= r.left - 12 &&
          point.x <= r.right + 12 &&
          point.y >= r.top - 12 &&
          point.y <= r.bottom + 12
        ) {
          const cx = r.left + r.width / 2;
          const cy = r.top + r.height / 2;
          const distSq = (point.x - cx) ** 2 + (point.y - cy) ** 2;
          if (distSq < bestDistSq) {
            bestDistSq = distSq;
            bestTarget = candidate;
          }
        }
      }
      return bestTarget;
    },
    [],
  );

  // Global pointer tracking for drag-to-attack from friendly minions & player hero
  useEffect(() => {
    const handlePointerMove = (e: PointerEvent) => {
      const cur = attackDragRef.current;
      if (!cur || (e.pointerId ?? 0) !== cur.pointerId) return;
      cur.pointerSamples += 1;
      cur.isTrusted = cur.isTrusted && e.isTrusted;
      const point = { x: e.clientX, y: e.clientY };
      if (!cur.started && Math.hypot(point.x - cur.origin.x, point.y - cur.origin.y) >= 8) {
        cur.started = true;
        audio.playTargetSelect();
        setSelection(null);
        setAimPoint(null);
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
        const allowed = validTargetsFor(match.validActions, {
          kind: 'attack',
          attacker: cur.attacker,
        });
        const hit = findTargetAtPoint(allowed, point);
        setHoveredTarget((prev) =>
          hit ? (targetsEqual(prev, hit) ? prev : hit) : prev === null ? prev : null,
        );
      }
    };

    const handlePointerUp = (e: PointerEvent) => {
      const cur = attackDragRef.current;
      if (!cur || (e.pointerId ?? 0) !== cur.pointerId) return;
      attackDragRef.current = null;
      if (cur.started) {
        if (e.type === 'pointerup') {
          suppressNextStageClickRef.current = true;
        }
        if (
          e.type === 'pointerup' &&
          e.target instanceof Node &&
          cur.sourceEl?.contains(e.target)
        ) {
          suppressAttackClickRef.current = cur.attacker;
        }
        if (e.type === 'pointerup') {
          const allowed = validTargetsFor(match.validActions, {
            kind: 'attack',
            attacker: cur.attacker,
          });
          const droppedTarget = findTargetAtPoint(allowed, { x: e.clientX, y: e.clientY });
          if (droppedTarget) {
            matchInputTelemetry.recordGesture({
              input_mode: cur.pointerType === 'touch' ? 'touch' : 'drag',
              gesture_ms: Math.max(1, Math.round(performance.now() - cur.startedAt)),
              pointer_samples: cur.pointerSamples,
              is_trusted: cur.isTrusted && e.isTrusted,
            });
            dispatchAttack(cur.attacker, droppedTarget);
          }
        }
        setDragState(null);
        setHoveredTarget(null);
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
  }, [audio, dispatchAttack, findTargetAtPoint, match.validActions]);

  // Global pointer tracking for drag-to-target from targeted Hero Power
  useEffect(() => {
    const handlePointerMove = (e: PointerEvent) => {
      const cur = heroPowerDragRef.current;
      if (!cur || (e.pointerId ?? 0) !== cur.pointerId) return;
      cur.pointerSamples += 1;
      cur.isTrusted = cur.isTrusted && e.isTrusted;
      const point = { x: e.clientX, y: e.clientY };
      if (!cur.started && Math.hypot(point.x - cur.origin.x, point.y - cur.origin.y) >= 8) {
        cur.started = true;
        audio.playTargetSelect();
        setSelection(null);
        setAimPoint(null);
      }
      if (cur.started) {
        setDragState({
          mode: 'hero_power',
          origin: cur.origin,
          target: point,
        });
        const allowed = validTargetsFor(match.validActions, { kind: 'hero_power' });
        const hit = findTargetAtPoint(allowed, point);
        setHoveredTarget((prev) =>
          hit ? (targetsEqual(prev, hit) ? prev : hit) : prev === null ? prev : null,
        );
      }
    };

    const handlePointerUp = (e: PointerEvent) => {
      const cur = heroPowerDragRef.current;
      if (!cur || (e.pointerId ?? 0) !== cur.pointerId) return;
      heroPowerDragRef.current = null;
      if (cur.started) {
        if (e.type === 'pointerup') {
          suppressNextStageClickRef.current = true;
        }
        if (
          e.type === 'pointerup' &&
          e.target instanceof Node &&
          heroPowerButtonRef.current?.contains(e.target)
        ) {
          suppressHeroPowerClickRef.current = true;
        }
        if (e.type === 'pointerup') {
          const allowed = validTargetsFor(match.validActions, { kind: 'hero_power' });
          const droppedTarget = findTargetAtPoint(allowed, { x: e.clientX, y: e.clientY });
          if (droppedTarget) {
            matchInputTelemetry.recordGesture({
              input_mode: cur.pointerType === 'touch' ? 'touch' : 'drag',
              gesture_ms: Math.max(1, Math.round(performance.now() - cur.startedAt)),
              pointer_samples: cur.pointerSamples,
              is_trusted: cur.isTrusted && e.isTrusted,
            });
            dispatchHeroPower(droppedTarget);
          }
        }
        setDragState(null);
        setHoveredTarget(null);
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
  }, [audio, dispatchHeroPower, findTargetAtPoint, match.validActions]);

  // Global pointer tracking for drag-to-target from Type Guard button
  useEffect(() => {
    const handlePointerMove = (e: PointerEvent) => {
      const cur = typeGuardDragRef.current;
      if (!cur || (e.pointerId ?? 0) !== cur.pointerId) return;
      cur.pointerSamples += 1;
      cur.isTrusted = cur.isTrusted && e.isTrusted;
      const point = { x: e.clientX, y: e.clientY };
      if (!cur.started && Math.hypot(point.x - cur.origin.x, point.y - cur.origin.y) >= 8) {
        cur.started = true;
        audio.playTargetSelect();
        setTypeBurstActive(false);
        setSelection(null);
        setAimPoint(null);
      }
      if (cur.started) {
        setDragState({
          mode: 'type_guard',
          origin: cur.origin,
          target: point,
        });
        const allowed = validTargetsFor(match.validActions, { kind: 'type_guard' });
        const hit = findTargetAtPoint(allowed, point);
        setHoveredTarget((prev) =>
          hit ? (targetsEqual(prev, hit) ? prev : hit) : prev === null ? prev : null,
        );
      }
    };

    const handlePointerUp = (e: PointerEvent) => {
      const cur = typeGuardDragRef.current;
      if (!cur || (e.pointerId ?? 0) !== cur.pointerId) return;
      typeGuardDragRef.current = null;
      if (cur.started) {
        if (e.type === 'pointerup') {
          suppressNextStageClickRef.current = true;
        }
        if (
          e.type === 'pointerup' &&
          e.target instanceof Node &&
          typeGuardButtonRef.current?.contains(e.target)
        ) {
          suppressTypeGuardClickRef.current = true;
        }
        if (e.type === 'pointerup') {
          const allowed = validTargetsFor(match.validActions, { kind: 'type_guard' });
          const droppedTarget = findTargetAtPoint(allowed, { x: e.clientX, y: e.clientY });
          if (droppedTarget) {
            matchInputTelemetry.recordGesture({
              input_mode: cur.pointerType === 'touch' ? 'touch' : 'drag',
              gesture_ms: Math.max(1, Math.round(performance.now() - cur.startedAt)),
              pointer_samples: cur.pointerSamples,
              is_trusted: cur.isTrusted && e.isTrusted,
            });
            client.sendAction({
              ActivateTypeGuard: {
                player: match.yourPlayerId,
                target: droppedTarget,
              },
            });
            setSelection(null);
          }
        }
        setDragState(null);
        setHoveredTarget(null);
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
  }, [audio, client, findTargetAtPoint, match.validActions, match.yourPlayerId]);

  // Track last pointer position globally and drive live Hearthstone click-to-aim cursor arrow
  const isClickTargeting = Boolean(selection && !dragState && validTargets.length > 0);
  useEffect(() => {
    const handlePointerMove = (e: PointerEvent) => {
      const point = { x: e.clientX, y: e.clientY };
      lastPointerRef.current = point;
      if (!isClickTargeting) return;
      setAimPoint(point);
      const hit = findTargetAtPoint(validTargets, point);
      setHoveredTarget((prev) =>
        hit ? (targetsEqual(prev, hit) ? prev : hit) : prev === null ? prev : null,
      );
    };
    window.addEventListener('pointermove', handlePointerMove);
    return () => window.removeEventListener('pointermove', handlePointerMove);
  }, [findTargetAtPoint, isClickTargeting, validTargets]);

  // Hearthstone cancel: right-click (even mid-drag!), Escape, or window blur cancels any active targeting/selection.
  // Keep contextmenu suppression active even after pointerdown clears selection so the browser menu never leaks.
  useEffect(() => {
    const handlePointerDown = (e: PointerEvent) => {
      if (e.button === 0) {
        suppressContextMenuRef.current = false;
        suppressNextStageClickRef.current = false;
        return;
      }
      if (e.button === 2 && hasActiveTargetingRef.current) {
        suppressContextMenuRef.current = true;
        e.preventDefault();
        cancelAllTargeting(true);
      }
    };
    const handleContextMenu = (e: MouseEvent) => {
      if (suppressContextMenuRef.current) {
        suppressContextMenuRef.current = false;
        e.preventDefault();
        return;
      }
      if (hasActiveTargetingRef.current) {
        e.preventDefault();
        cancelAllTargeting(true);
      }
    };
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && (hasActiveTargetingRef.current || handDragActiveRef.current)) {
        cancelAllTargeting(true);
      }
    };
    const handleWindowBlur = () => {
      if (
        hasActiveTargetingRef.current ||
        handDragActiveRef.current ||
        attackDragRef.current ||
        heroPowerDragRef.current ||
        typeGuardDragRef.current
      ) {
        cancelAllTargeting(false);
      }
    };
    window.addEventListener('pointerdown', handlePointerDown);
    window.addEventListener('contextmenu', handleContextMenu);
    window.addEventListener('keydown', handleKeyDown);
    window.addEventListener('blur', handleWindowBlur);
    return () => {
      window.removeEventListener('pointerdown', handlePointerDown);
      window.removeEventListener('contextmenu', handleContextMenu);
      window.removeEventListener('keydown', handleKeyDown);
      window.removeEventListener('blur', handleWindowBlur);
    };
  }, [cancelAllTargeting]);

  const inverseRoomTurns = match.state.inverse_type_turns ?? 0;
  const opponentHasWeaknessAura = useMemo(
    () =>
      opponent.board.some(
        (m) =>
          !m.silenced && m.status?.kind !== 'Sleep' && m.health > 0 && m.card_id === 'neutral_82',
      ),
    [opponent.board],
  );
  const viewerHeroPowerBonusDamage = useMemo(
    () =>
      (viewer.active_passives ?? []).reduce(
        (sum, p) => sum + (p.kind === 'hero_power_bonus_damage' ? (p.amount ?? 0) : 0),
        0,
      ),
    [viewer.active_passives],
  );
  const viewerHasWeaknessOverkillBurst = useMemo(
    () => (viewer.active_passives ?? []).some((p) => p.kind === 'weakness_overkill_burst'),
    [viewer.active_passives],
  );

  // Compute live Type Effectiveness preview for enemy Minion targets (heroes are defensively typeless x1)
  const getDamagePreviewForTarget = useCallback(
    (target: TargetRef, defenderType: PokemonType): TypeDamagePreview | null => {
      if ('Hero' in target) {
        return null;
      }
      if (!typeBurstActive || viewer.hero.type_burst_charges <= 0) {
        return null;
      }
      const enemyMinion = opponent.board.find((m) => m.entity_id === target.Minion);
      const previewOptions = {
        inverted: inverseRoomTurns > 0,
        targetGuarded: Boolean(enemyMinion?.type_guard),
        weaknessNegated: opponentHasWeaknessAura,
        weaknessOverkillBurst: viewerHasWeaknessOverkillBurst,
      };
      // Active drag attacker
      if (dragState?.mode === 'attack' && dragState.pokemonType && dragState.attackPower !== undefined) {
        return calculateTypeDamage(
          dragState.attackPower,
          dragState.pokemonType,
          defenderType,
          0,
          previewOptions,
        );
      }
      if (dragState?.mode === 'play' && dragState.card && dragState.handIndex !== undefined) {
        const canBurstTarget = match.validActions.some(
          (va) =>
            va.can_apply_type_effectiveness &&
            'PlayCard' in va.action &&
            va.action.PlayCard.hand_index === dragState.handIndex &&
            va.action.PlayCard.target != null &&
            targetsEqual(va.action.PlayCard.target, target),
        );
        if (!canBurstTarget) return null;
        const base = extractSpellBaseDamage(dragState.card, {
          chooseOneIndex: selection?.kind === 'card' ? selection.chooseOneIndex : null,
          comboActive: viewer.cards_played_this_turn > 0,
          heroArmor: viewer.hero.armor,
        });
        const bonus = isSpellDamageBoostedCard(dragState.card) ? viewerSpellDamage : 0;
        return calculateTypeDamage(
          base,
          dragState.card.pokemonType,
          defenderType,
          bonus,
          previewOptions,
        );
      }
      if (dragState?.mode === 'hero_power') {
        if (!isTargetValid(target)) return null;
        const hpMeta = HERO_POWER_META[viewer.hero.class];
        if (!hpMeta.baseDamage) return null;
        return calculateTypeDamage(
          hpMeta.baseDamage + viewerHeroPowerBonusDamage,
          viewer.hero.primary_type,
          defenderType,
          0,
          previewOptions,
        );
      }
      // Active selection
      if (selection?.kind === 'attacker') {
        if (!isTargetValid(target)) return null;
        return calculateTypeDamage(
          selection.attackPower,
          selection.pokemonType,
          defenderType,
          0,
          previewOptions,
        );
      }
      if (selection?.kind === 'card') {
        if (!isTargetValid(target)) return null;
        const canBurstTarget =
          selection.onto !== undefined
            ? match.validActions.some(
                (va) =>
                  va.can_apply_type_effectiveness &&
                  'Evolve' in va.action &&
                  va.action.Evolve.hand_index === selection.handIndex &&
                  va.action.Evolve.onto === selection.onto &&
                  va.action.Evolve.target != null &&
                  targetsEqual(va.action.Evolve.target, target),
              )
            : match.validActions.some(
                (va) =>
                  va.can_apply_type_effectiveness &&
                  'PlayCard' in va.action &&
                  va.action.PlayCard.hand_index === selection.handIndex &&
                  va.action.PlayCard.target != null &&
                  targetsEqual(va.action.PlayCard.target, target),
              );
        if (!canBurstTarget) return null;
        const base = extractSpellBaseDamage(selection.card, {
          chooseOneIndex: selection.chooseOneIndex,
          comboActive: viewer.cards_played_this_turn > 0,
          heroArmor: viewer.hero.armor,
        });
        const bonus = isSpellDamageBoostedCard(selection.card) ? viewerSpellDamage : 0;
        return calculateTypeDamage(
          base,
          selection.card.pokemonType,
          defenderType,
          bonus,
          previewOptions,
        );
      }
      if (selection?.kind === 'hero_power') {
        if (!isTargetValid(target)) return null;
        const hpMeta = HERO_POWER_META[viewer.hero.class];
        if (!hpMeta.baseDamage) return null;
        return calculateTypeDamage(
          hpMeta.baseDamage + viewerHeroPowerBonusDamage,
          viewer.hero.primary_type,
          defenderType,
          0,
          previewOptions,
        );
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
          previewOptions,
        );
      }
      const hpMeta = HERO_POWER_META[viewer.hero.class];
      if (hpMeta.baseDamage && canUseHeroPower(match.validActions)) {
        return calculateTypeDamage(
          hpMeta.baseDamage + viewerHeroPowerBonusDamage,
          viewer.hero.primary_type,
          defenderType,
          0,
          previewOptions,
        );
      }
      return null;
    },
    [
      dragState,
      inverseRoomTurns,
      isTargetValid,
      match.validActions,
      opponent.board,
      opponentHasWeaknessAura,
      selection,
      typeBurstActive,
      viewer.board,
      viewer.cards_played_this_turn,
      viewer.hero.armor,
      viewer.hero.class,
      viewer.hero.primary_type,
      viewer.hero.type_burst_charges,
      viewerHasWeaknessOverkillBurst,
      viewerHeroPowerBonusDamage,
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
    return items.slice(-7).reverse();
  }, [match.eventLog, match.opponentNickname, match.yourPlayerId]);

  const viewerHeroPowerReady = isYourTurn && canUseHeroPower(match.validActions);
  const viewerHeroPowerTargeted = useMemo(
    () =>
      viewerHeroPowerReady &&
      validTargetsFor(match.validActions, { kind: 'hero_power' }).length > 0,
    [match.validActions, viewerHeroPowerReady],
  );
  const viewerHeroPowerCanBurst = useMemo(
    () =>
      match.validActions.some(
        (va) => 'UseHeroPower' in va.action && va.can_apply_type_effectiveness,
      ),
    [match.validActions],
  );
  const viewerHeroPowerMeta = HERO_POWER_META[viewer.hero.class];
  const opponentHeroPowerMeta = HERO_POWER_META[opponent.hero.class];
  const viewerHeroCanAttack =
    isYourTurn && canAttackWith(match.validActions, { Hero: viewer.id });
  const viewerCanGuard =
    isYourTurn && canActivateTypeGuard(match.validActions);

  const hasAnyOtherPlayableAction = useMemo(() => {
    if (!isYourTurn) return false;
    return match.validActions.some(
      (va) =>
        'PlayCard' in va.action ||
        'Evolve' in va.action ||
        'Attack' in va.action ||
        'UseHeroPower' in va.action ||
        'ChooseDiscover' in va.action,
    );
  }, [isYourTurn, match.validActions]);

  // Partner Pokemon state: purely cosmetic pedestals + diegetic coach + quick utility hub.
  const yourPartner = useMemo(() => {
    if (live.yourPartner && live.yourPartner.dex_id > 0) {
      return { dexId: live.yourPartner.dex_id, shiny: live.yourPartner.shiny };
    }
    return resolveAccountPartner(auth.account);
  }, [live.yourPartner, auth.account]);

  const opponentPartner = useMemo(() => {
    if (live.opponentPartner && live.opponentPartner.dex_id > 0) {
      return { dexId: live.opponentPartner.dex_id, shiny: live.opponentPartner.shiny };
    }
    const oppMeta = getHeroByClass(opponent.hero.class);
    return { dexId: oppMeta?.dexId ?? 25, shiny: false };
  }, [live.opponentPartner, opponent.hero.class]);

  const [partnerMenuOpen, setPartnerMenuOpen] = useState(false);
  const [partnerMenuTab, setPartnerMenuTab] = useState<PartnerMenuTab>('types');
  const [opponentEmotesMuted, setOpponentEmotesMuted] = useState(false);
  const [partnerEmotesShown, setPartnerEmotesShown] = useState<
    Record<PlayerId, PartnerEmoteKind | null>
  >({ P1: null, P2: null });
  const [emoteCooldownUntil, setEmoteCooldownUntil] = useState(0);
  const [emoteNow, setEmoteNow] = useState(() => Date.now());
  const [baseQuests, setBaseQuests] = useState<QuestSummary[]>([]);
  const [questsLoading, setQuestsLoading] = useState(false);
  const questsLoadedRef = useRef(false);
  const lastEmoteIdRef = useRef<number>(0);
  const partnerEmoteTimersRef = useRef<Record<PlayerId, ReturnType<typeof setTimeout> | null>>({
    P1: null,
    P2: null,
  });

  useEffect(() => {
    lastEmoteIdRef.current = 0;
    setPartnerEmotesShown({ P1: null, P2: null });
    const timers = partnerEmoteTimersRef.current;
    return () => {
      if (timers.P1) {
        clearTimeout(timers.P1);
        timers.P1 = null;
      }
      if (timers.P2) {
        clearTimeout(timers.P2);
        timers.P2 = null;
      }
    };
  }, [live.matchId]);

  // Sync incoming partner emotes (both player and opponent) from live WebSocket state.
  useEffect(() => {
    const ev = live.lastPartnerEmote;
    if (!ev || ev.id === lastEmoteIdRef.current) return;
    lastEmoteIdRef.current = ev.id;
    const isOpponent = ev.player !== match.yourPlayerId;
    if (isOpponent && opponentEmotesMuted) return;

    setPartnerEmotesShown((prev) => ({ ...prev, [ev.player]: ev.emote }));
    triggerPartnerReaction(ev.player, 'cheer');
    if (isOpponent) {
      audio.playUiSelect();
    }
    const existing = partnerEmoteTimersRef.current[ev.player];
    if (existing) clearTimeout(existing);
    partnerEmoteTimersRef.current[ev.player] = setTimeout(() => {
      partnerEmoteTimersRef.current[ev.player] = null;
      setPartnerEmotesShown((prev) =>
        prev[ev.player] === ev.emote ? { ...prev, [ev.player]: null } : prev,
      );
    }, 3200);
  }, [live.lastPartnerEmote, match.yourPlayerId, opponentEmotesMuted, triggerPartnerReaction, audio]);

  // Countdown tick only while emote cooldown is active (3s).
  useEffect(() => {
    if (emoteCooldownUntil <= Date.now()) return;
    const interval = setInterval(() => {
      const now = Date.now();
      setEmoteNow(now);
      if (now >= emoteCooldownUntil) {
        clearInterval(interval);
      }
    }, 250);
    return () => clearInterval(interval);
  }, [emoteCooldownUntil]);

  // Load active quests on demand when the player opens the Partner Quests tab.
  useEffect(() => {
    if (!partnerMenuOpen || partnerMenuTab !== 'quests' || questsLoadedRef.current) return;
    const token = auth.sessionToken;
    if (!token) return;
    questsLoadedRef.current = true;
    setQuestsLoading(true);
    let cancelled = false;
    fetchQuestHub(token)
      .then((hub) => {
        if (cancelled) return;
        const weeklyAsSummary: QuestSummary[] = hub.weekly_quests
          .filter((w) => !w.claimed)
          .map((w) => ({
            id: 100000 + w.id,
            quest_type: w.quest_type,
            description: w.description,
            target_count: w.target_count,
            progress: w.progress,
            reward_gold: w.reward_gold,
            reward_dust: w.reward_dust,
            completed: w.completed,
            claimed: w.claimed,
          }));
        setBaseQuests([
          ...(hub.daily_core ?? []),
          ...(hub.daily_challenges ?? []),
          ...weeklyAsSummary,
        ]);
      })
      .catch(() =>
        fetchEconomyStatus(token)
          .then((econ) => {
            if (cancelled) return;
            setBaseQuests([...(econ.quests ?? []), ...(econ.challenge_quests ?? [])]);
          })
          .catch(() => {
            questsLoadedRef.current = false;
          }),
      )
      .finally(() => {
        if (!cancelled) setQuestsLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [partnerMenuOpen, partnerMenuTab, auth.sessionToken]);

  // Compute live in-match quest delta preview so players can track quest progress mid-match.
  const livePartnerQuests = useMemo<QuestSummary[]>(() => {
    if (baseQuests.length === 0) return [];
    let evolvedCount = 0;
    let burstCount = 0;
    let superEffectiveCount = 0;
    let guardCount = 0;
    let secretsTriggered = 0;
    let heroPowersUsed = 0;
    let minionsDestroyed = 0;
    let weaponsEquipped = 0;
    let healingDone = 0;
    let spellsCast = 0;
    let minionsPlayed = 0;
    let enemyHeroDamage = 0;

    for (const ev of match.eventLog) {
      if ('MinionEvolved' in ev) {
        const p = ev.MinionEvolved as { player?: PlayerId };
        if (!p.player || p.player === match.yourPlayerId) evolvedCount += 1;
      } else if ('TypeBurstActivated' in ev) {
        const p = ev.TypeBurstActivated as { player?: PlayerId; effectiveness?: string };
        if (!p.player || p.player === match.yourPlayerId) {
          burstCount += 1;
          if (p.effectiveness === 'SuperEffective') superEffectiveCount += 1;
        }
      } else if ('TypeGuardActivated' in ev) {
        const p = ev.TypeGuardActivated as { player?: PlayerId };
        if (!p.player || p.player === match.yourPlayerId) guardCount += 1;
      } else if ('SecretTriggered' in ev) {
        const p = ev.SecretTriggered as { owner?: PlayerId };
        if (p.owner === match.yourPlayerId) secretsTriggered += 1;
      } else if ('HeroPowerUsed' in ev) {
        const p = ev.HeroPowerUsed as { player?: PlayerId };
        if (p.player === match.yourPlayerId) heroPowersUsed += 1;
      } else if ('MinionDied' in ev) {
        const p = ev.MinionDied as { owner?: PlayerId };
        if (p.owner && p.owner !== match.yourPlayerId) minionsDestroyed += 1;
      } else if ('WeaponEquipped' in ev) {
        const p = ev.WeaponEquipped as { player?: PlayerId };
        if (p.player === match.yourPlayerId) weaponsEquipped += 1;
      } else if ('HealingApplied' in ev) {
        const p = ev.HealingApplied as { target?: TargetRef; amount?: number };
        if (p.target && 'Hero' in p.target && p.target.Hero === match.yourPlayerId) {
          healingDone += Math.max(0, p.amount ?? 0);
        }
      } else if ('CardPlayed' in ev) {
        const p = ev.CardPlayed as { player?: PlayerId; card_id?: string };
        if (p.player === match.yourPlayerId && p.card_id) {
          const meta = getCatalogCard(p.card_id);
          if (meta?.kind === 'Minion') minionsPlayed += 1;
          else if (meta && (meta.kind === 'Spell' || meta.kind === 'Secret')) spellsCast += 1;
        }
      } else if ('DamageDealt' in ev) {
        const p = ev.DamageDealt as { target?: TargetRef; amount?: number };
        if (p.target && 'Hero' in p.target && p.target.Hero !== match.yourPlayerId) {
          enemyHeroDamage += Math.max(0, p.amount ?? 0);
        }
      }
    }

    return baseQuests.map((q) => {
      if (q.completed) return q;
      let delta = 0;
      switch (q.quest_type) {
        case 'evolve_pokemon':
        case 'weekly_evolve':
          delta = evolvedCount;
          break;
        case 'use_type_burst':
          delta = burstCount;
          break;
        case 'super_effective_hits':
        case 'weekly_super_effective':
          delta = superEffectiveCount;
          break;
        case 'use_type_guard':
          delta = guardCount;
          break;
        case 'weekly_type_burst_or_guard':
          delta = burstCount + guardCount;
          break;
        case 'trigger_secrets':
          delta = secretsTriggered;
          break;
        case 'use_hero_power':
          delta = heroPowersUsed;
          break;
        case 'destroy_minions':
          delta = minionsDestroyed;
          break;
        case 'equip_weapons':
          delta = weaponsEquipped;
          break;
        case 'restore_or_armor':
          delta = healingDone;
          break;
        case 'cast_spells':
        case 'weekly_cast_spells':
          delta = spellsCast;
          break;
        case 'play_minions':
          delta = minionsPlayed;
          break;
        case 'deal_hero_damage':
        case 'weekly_hero_damage':
          delta = enemyHeroDamage;
          break;
        default:
          delta = 0;
      }
      const nextProgress = Math.min(q.target_count, q.progress + delta);
      return {
        ...q,
        progress: nextProgress,
        completed: nextProgress >= q.target_count,
      };
    });
  }, [baseQuests, match.eventLog, match.yourPlayerId]);

  const partnerCoachSignal = useMemo(() => {
    const canEvolveInHand =
      isYourTurn && match.validActions.some((va) => 'Evolve' in va.action);
    const burstReady =
      isYourTurn &&
      viewer.hero.type_burst_charges > 0 &&
      (viewerCanGuard || match.validActions.some((va) => va.can_apply_type_effectiveness));
    const ropeActive = Boolean(
      live.rope && live.rope.player === match.yourPlayerId && isYourTurnShown,
    );
    return computePartnerCoachSignal({
      isYourTurn,
      isMulligan: isMulliganPhase,
      isEnded: Boolean(live.ended),
      ropeActive,
      burstReady,
      canEvolveInHand,
      allDone: isYourTurn && !hasAnyOtherPlayableAction,
      heroHp: viewer.hero.hp + viewer.hero.armor,
    });
  }, [
    isYourTurn,
    isYourTurnShown,
    isMulliganPhase,
    live.ended,
    live.rope,
    match.validActions,
    match.yourPlayerId,
    viewer.hero.type_burst_charges,
    viewer.hero.hp,
    viewer.hero.armor,
    viewerCanGuard,
    hasAnyOtherPlayableAction,
  ]);

  const enemyBoardTargets = useMemo<LiveBoardTarget[]>(() => {
    const targets: LiveBoardTarget[] = [
      { label: match.opponentNickname, pokemonType: opponent.hero.primary_type },
    ];
    for (const m of opponent.board) {
      targets.push({ label: resolveCardName(m.card_id), pokemonType: m.pokemon_type });
    }
    return targets;
  }, [match.opponentNickname, opponent.hero.primary_type, opponent.board]);

  const emoteCooldownMs = Math.max(0, emoteCooldownUntil - emoteNow);

  const handlePlayerPartnerClick = () => {
    audio.playUiSelect();
    triggerPartnerReaction(match.yourPlayerId, 'pet');
    const stageEl = stageRef.current;
    const pedEl = partnerRefs.current[match.yourPlayerId];
    if (fxRef.current && stageEl && pedEl) {
      const sr = stageEl.getBoundingClientRect();
      const pr = pedEl.getBoundingClientRect();
      const sx = STAGE_WIDTH / Math.max(1, sr.width);
      const sy = STAGE_HEIGHT / Math.max(1, sr.height);
      const at = {
        x: (pr.left + pr.width / 2 - sr.left) * sx,
        y: (pr.top + pr.height * 0.45 - sr.top) * sy,
      };
      abilityPulse(fxRef.current, at, viewer.hero.primary_type);
    }
    setPartnerMenuOpen((prev) => !prev);
  };

  const handleOpponentPartnerClick = () => {
    audio.playUiClick();
    setOpponentEmotesMuted((prev) => {
      const next = !prev;
      if (next) {
        setPartnerEmotesShown((curr) => ({ ...curr, [opponent.id]: null }));
      }
      return next;
    });
  };

  const handleSendPartnerEmote = (emote: PartnerEmoteKind) => {
    if (emoteCooldownMs > 0) return;
    audio.playUiSelect();
    const nowTs = Date.now();
    setEmoteNow(nowTs);
    setEmoteCooldownUntil(nowTs + 3000);
    setPartnerMenuOpen(false);
    // Show immediate local feedback if offline/mock; server echo deduplicates smoothly.
    setPartnerEmotesShown((prev) => ({ ...prev, [match.yourPlayerId]: emote }));
    triggerPartnerReaction(match.yourPlayerId, 'cheer');
    client.sendPartnerEmote(emote);
  };

  const handleToggleTypeBurst = () => {
    if (viewer.hero.type_burst_charges <= 0 || !isYourTurn) return;
    setSelection((prev) => (prev?.kind === 'type_guard' ? null : prev));
    setTypeBurstActive((prev) => {
      const next = !prev;
      if (next) audio.playTypeBurstArm();
      else audio.playTypeBurstDisarm();
      return next;
    });
  };

  const handleToggleTypeGuard = (e?: React.MouseEvent<HTMLButtonElement>) => {
    if (suppressTypeGuardClickRef.current) {
      suppressTypeGuardClickRef.current = false;
      return;
    }
    if (isClickTargeting && selection?.kind !== 'type_guard') {
      cancelAllTargeting(true);
      return;
    }
    if (!viewerCanGuard || viewer.hero.type_burst_charges <= 0) return;
    setTypeBurstActive(false);
    if (selection?.kind === 'type_guard') {
      audio.playTypeBurstDisarm();
      setSelection(null);
      setAimPoint(null);
      return;
    }
    const origin = getElementCenter(e?.currentTarget ?? typeGuardButtonRef.current);
    audio.playTargetSelect();
    setSelection({ kind: 'type_guard' });
    setAimPoint(pointFromEvent(e, origin));
  };

  const handleTypeGuardPointerDown = (e: React.PointerEvent<HTMLButtonElement>) => {
    suppressTypeGuardClickRef.current = false;
    if (e.button !== 0 || !viewerCanGuard || viewer.hero.type_burst_charges <= 0) return;
    if (isClickTargeting && selection?.kind !== 'type_guard') return;
    const rect = e.currentTarget.getBoundingClientRect();
    typeGuardDragRef.current = {
      pointerId: e.pointerId ?? 0,
      origin: {
        x: rect.left + rect.width / 2,
        y: rect.top + rect.height / 2,
      },
      started: false,
      startedAt: performance.now(),
      pointerSamples: 0,
      pointerType: e.pointerType || 'mouse',
      isTrusted: e.isTrusted,
    };
  };

  const handleHeroPowerPointerDown = (e: React.PointerEvent<HTMLButtonElement>) => {
    suppressHeroPowerClickRef.current = false;
    if (e.button !== 0 || !viewerHeroPowerReady || !viewerHeroPowerTargeted) return;
    if (isClickTargeting && selection?.kind !== 'hero_power') return;
    const rect = e.currentTarget.getBoundingClientRect();
    heroPowerDragRef.current = {
      pointerId: e.pointerId ?? 0,
      origin: {
        x: rect.left + rect.width / 2,
        y: rect.top + rect.height / 2,
      },
      started: false,
      startedAt: performance.now(),
      pointerSamples: 0,
      pointerType: e.pointerType || 'mouse',
      isTrusted: e.isTrusted,
    };
  };

  const handleHeroPowerClick = (e: React.MouseEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    if (suppressHeroPowerClickRef.current) {
      suppressHeroPowerClickRef.current = false;
      return;
    }
    if (isClickTargeting && selection?.kind !== 'hero_power') {
      cancelAllTargeting(true);
      return;
    }
    if (!viewerHeroPowerReady) return;
    const targets = validTargetsFor(match.validActions, { kind: 'hero_power' });
    if (targets.length > 0) {
      if (selection?.kind === 'hero_power') {
        cancelAllTargeting(true);
        return;
      }
      const origin = getElementCenter(e.currentTarget);
      audio.playTargetSelect();
      setSelection({ kind: 'hero_power' });
      setAimPoint(pointFromEvent(e, origin));
    } else {
      dispatchHeroPower(null);
    }
  };

  const handleConfirmMulligan = () => {
    const indices = Array.from(mulliganReplace).sort((a, b) => a - b);
    const targetMatchId = match.matchId;
    const player = match.yourPlayerId;
    audio.playCardFlip();
    setMulliganStep('sending');
    if (mulliganTimerRef.current !== null) {
      window.clearTimeout(mulliganTimerRef.current);
      mulliganTimerRef.current = null;
    }
    const delayMs = indices.length > 0 && !prefersReducedMotion() ? MULLIGAN_AWAY_MS : 0;
    mulliganTimerRef.current = window.setTimeout(() => {
      mulliganTimerRef.current = null;
      const snap = typeof client.getSnapshot === 'function' ? client.getSnapshot() : null;
      if (snap && snap.activeMatchId && snap.activeMatchId !== targetMatchId) {
        return;
      }
      const sent = client.sendAction({
        Mulligan: { player, replace_indices: indices },
      });
      if (!sent) {
        setMulliganStep('choosing');
      }
    }, delayMs);
  };

  // Recover Mulligan confirm UI if the server rejects the action (e.g. stale_state_nonce) or reconnects while still in Mulligan.
  useEffect(() => {
    if (mulliganStep !== 'sending' || viewer.mulligan_done) return;
    if (typeof client.subscribe !== 'function' || typeof client.getSnapshot !== 'function') {
      return;
    }
    const initialErrTs = client.getSnapshot().lastError?.timestamp ?? 0;
    return client.subscribe(() => {
      const nextErrTs = client.getSnapshot().lastError?.timestamp ?? 0;
      if (nextErrTs > initialErrTs) {
        setMulliganStep('choosing');
      }
    });
  }, [client, mulliganStep, viewer.mulligan_done]);

  useEffect(() => {
    if (mulliganStep === 'sending' && !viewer.mulligan_done && (live.reconnectSeq ?? 0) > 0) {
      setMulliganStep('choosing');
    }
  }, [live.reconnectSeq, mulliganStep, viewer.mulligan_done]);

  useEffect(() => {
    if (!viewer.mulligan_done || mulliganStep !== 'sending') return;
    setMulliganStep('dealing');
  }, [mulliganStep, viewer.mulligan_done]);

  useEffect(() => {
    if (mulliganStep !== 'dealing') return;
    const timer = window.setTimeout(
      () => setMulliganStep('choosing'),
      prefersReducedMotion() ? 0 : MULLIGAN_DEAL_MS,
    );
    return () => window.clearTimeout(timer);
  }, [mulliganStep]);

  useEffect(() => {
    if (!placing) return;
    if (!viewer.hand?.some((c) => `hand-${c.entity_id}` === placing.instanceId)) {
      setPlacing(null);
      return;
    }
    // Refused by the server: the card goes back to the hand
    const timer = window.setTimeout(() => setPlacing(null), 1500);
    return () => window.clearTimeout(timer);
  }, [placing, viewer.hand]);

  const handleReturnToLobby = () => {
    audio.playUiClick();
    client.clearEndedMatch();
    void hydrateSession();
    onReturnToLobby?.();
  };

  const handleToyTriggered = useCallback(
    (event: ToyTriggerEvent) => {
      audio.playToyInteract(event.boardId);
      setToyToast(`${event.toyName} (#${event.triggerCount})`);
      window.setTimeout(() => {
        setToyToast((prev) => (prev === `${event.toyName} (#${event.triggerCount})` ? null : prev));
      }, 1800);
    },
    [audio],
  );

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

  const discoverKey = pendingDiscover ? pendingDiscover.options.join('|') : null;
  useEffect(() => {
    if (discoverKey && !match.ended) {
      audio.playChoiceOpen();
    }
  }, [audio, discoverKey, match.ended]);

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

  // The minion under the dragged card, when dropping there evolves it
  const dragEvolveBase =
    dragState?.mode === 'play' && dragState.handIndex !== undefined
      ? evolveBaseAt(dragState.handIndex, dragState.target)
      : undefined;

  // Clear hover previews whenever dragging, click-targeting, or match end starts
  useEffect(() => {
    if (dragState || isClickTargeting || match.ended) {
      setHoveredHandId(null);
      setHoveredHistoryCard(null);
      setHoveredWeapon(null);
      setHoveredOverlayCard(null);
    }
  }, [dragState, isClickTargeting, match.ended]);

  const isSelectingUntargetedCard =
    selection?.kind === 'card' && validTargets.length === 0;

  const battleInspector = useMemo(() => {
    if (match.ended || dragState || isClickTargeting) return null;

    const CARD_W = 248;
    const CARD_H = 362;
    const TIP_W = 204;
    const GAP = 12;
    const PAD = 14;
    const TOP_PAD = 46;
    const BOTTOM_PAD = 24;
    const estNotesHeight = (count: number) => Math.max(76, count * 92);

    const hasModalOverlay = Boolean(
      isMulliganPhase || mulliganStep === 'dealing' || pendingDiscover || chooseOnePending,
    );

    if (hoveredOverlayCard && hasModalOverlay) {
      const overlayStillOpen =
        (hoveredOverlayCard.key.startsWith('mulligan-') && (isMulliganPhase || mulliganStep === 'dealing')) ||
        (hoveredOverlayCard.key.startsWith('discover-') && Boolean(pendingDiscover)) ||
        (hoveredOverlayCard.key.startsWith('choose-') && Boolean(chooseOnePending));
      if (!overlayStillOpen) return null;
      const notes = buildCardTooltipNotes(hoveredOverlayCard.card);
      if (notes.length === 0) return null;
      const anchor = measureElementInStage(stageRef.current, hoveredOverlayCard.el, {
        cx: STAGE_WIDTH / 2,
        cy: STAGE_HEIGHT / 2,
        halfW: 118,
        halfH: 170,
      });
      const rightCandidate = anchor.cx + anchor.halfW + 14;
      const fitsRight = rightCandidate + TIP_W <= STAGE_WIDTH - PAD;
      const side: 'left' | 'right' = fitsRight ? 'right' : 'left';
      const rawLeft = fitsRight ? rightCandidate : anchor.cx - anchor.halfW - 14 - TIP_W;
      return {
        source: 'overlay' as const,
        side,
        left: clampStage(rawLeft, PAD, STAGE_WIDTH - TIP_W - PAD),
        top: clampStage(
          anchor.cy - anchor.halfH,
          PAD,
          STAGE_HEIGHT - estNotesHeight(notes.length) - PAD,
        ),
        card: null as CardViewData | null,
        playable: false,
        comboActive: false,
        spellDamageBonus: 0,
        evolveReadyCost: undefined as number | undefined,
        notes,
        caption: null as string | null,
      };
    }

    if (hasModalOverlay) return null;

    if (hoveredHandId && selection?.kind !== 'card') {
      const entry = handEntries.find((h) => h.instanceId === hoveredHandId);
      if (entry) {
        const notes = buildCardTooltipNotes(entry.card);
        if (viewerSpellDamage > 0 && isSpellDamageBoostedCard(entry.card)) {
          notes.push({
            id: 'SpellDamageActive',
            title: t('Spell Damage +{0}', viewerSpellDamage),
            description: t(
              'Active Spell Damage +{0} (Board +{1}, Passive +{2})',
              viewerSpellDamageBreakdown.total,
              viewerSpellDamageBreakdown.board,
              viewerSpellDamageBreakdown.passive,
            ),
          });
        }
        const totalW = CARD_W + (notes.length > 0 ? GAP + TIP_W : 0);
        const totalH = Math.max(CARD_H, notes.length > 0 ? estNotesHeight(notes.length) : 0);
        const slotEl =
          stageRef.current?.querySelector<HTMLElement>(
            `[data-testid="hand-slot-${entry.instanceId}"]`,
          ) ?? null;
        const anchor = measureElementInStage(stageRef.current, slotEl, {
          cx: STAGE_WIDTH / 2,
          cy: 670,
          halfW: 56,
          halfH: 82,
        });
        const rawLeft = anchor.cx - CARD_W / 2;
        return {
          source: 'hand' as const,
          side: 'right' as const,
          left: clampStage(rawLeft, PAD, STAGE_WIDTH - totalW - PAD),
          top: Math.max(TOP_PAD, STAGE_HEIGHT - totalH - BOTTOM_PAD),
          card: entry.card,
          playable: Boolean(entry.playable),
          comboActive: Boolean(entry.comboActive),
          spellDamageBonus: entry.spellDamageBonus ?? 0,
          evolveReadyCost: entry.evolveReadyCost,
          notes,
          caption: null as string | null,
        };
      }
    }

    if (hoveredTarget && 'Minion' in hoveredTarget) {
      if (selection?.kind === 'card' && evolveBases.includes(hoveredTarget.Minion)) {
        return null;
      }
      const enemyMinion = opponent.board.find((m) => m.entity_id === hoveredTarget.Minion);
      const friendlyMinion = enemyMinion
        ? null
        : viewer.board.find((m) => m.entity_id === hoveredTarget.Minion);
      const minion = enemyMinion ?? friendlyMinion;
      if (minion) {
        const isWild =
          Boolean(enemyMinion) && (match.state.wild_entity_ids ?? []).includes(minion.entity_id);
        const card = minionToCardViewData(minion);
        const notes = buildMinionTooltipNotes(minion, isWild);
        const totalW = CARD_W + (notes.length > 0 ? GAP + TIP_W : 0);
        const totalH = Math.max(CARD_H, notes.length > 0 ? estNotesHeight(notes.length) : 0);
        const anchor = measureElementInStage(
          stageRef.current,
          minionRefs.current[minion.entity_id] ?? null,
          {
            cx: STAGE_WIDTH / 2,
            cy: enemyMinion ? 282 : 426,
            halfW: 56,
            halfH: 69,
          },
        );
        const rightCandidate = anchor.cx + anchor.halfW + 16;
        const rawLeft =
          rightCandidate + totalW <= STAGE_WIDTH - PAD
            ? rightCandidate
            : anchor.cx - anchor.halfW - 16 - totalW;
        return {
          source: 'board' as const,
          side: 'right' as const,
          left: clampStage(rawLeft, PAD, STAGE_WIDTH - totalW - PAD),
          top: clampStage(
            anchor.cy - totalH / 2,
            TOP_PAD,
            Math.max(TOP_PAD, STAGE_HEIGHT - totalH - BOTTOM_PAD),
          ),
          card,
          playable: false,
          comboActive: false,
          spellDamageBonus: 0,
          evolveReadyCost: undefined as number | undefined,
          notes,
          caption: null as string | null,
        };
      }
    }

    if (hoveredWeapon) {
      const weapon =
        hoveredWeapon.side === 'opponent' ? opponent.hero.weapon : viewer.hero.weapon;
      if (weapon) {
        const card = weaponToCardViewData(weapon);
        const notes = buildCardTooltipNotes(card);
        const totalW = CARD_W + (notes.length > 0 ? GAP + TIP_W : 0);
        const totalH = Math.max(CARD_H, notes.length > 0 ? estNotesHeight(notes.length) : 0);
        const anchor = measureElementInStage(stageRef.current, hoveredWeapon.el, {
          cx: hoveredWeapon.side === 'opponent' ? 515 : 470,
          cy: hoveredWeapon.side === 'opponent' ? 119 : 545,
          halfW: 37,
          halfH: 37,
        });
        const rightCandidate = anchor.cx + anchor.halfW + 16;
        const rawLeft =
          rightCandidate + totalW <= STAGE_WIDTH - PAD
            ? rightCandidate
            : anchor.cx - anchor.halfW - 16 - totalW;
        return {
          source: 'weapon' as const,
          side: 'right' as const,
          left: clampStage(rawLeft, PAD, STAGE_WIDTH - totalW - PAD),
          top: clampStage(
            anchor.cy - totalH / 2,
            TOP_PAD,
            Math.max(TOP_PAD, STAGE_HEIGHT - totalH - BOTTOM_PAD),
          ),
          card,
          playable: false,
          comboActive: false,
          spellDamageBonus: 0,
          evolveReadyCost: undefined as number | undefined,
          notes,
          caption: null as string | null,
        };
      }
    }

    if (hoveredHistoryCard && historyEntries.some((h) => h.id === hoveredHistoryCard.id)) {
      const card = cardIdToViewData(hoveredHistoryCard.cardId);
      const notes = buildCardTooltipNotes(card);
      const totalW = CARD_W + (notes.length > 0 ? GAP + TIP_W : 0);
      const totalH = Math.max(CARD_H, notes.length > 0 ? estNotesHeight(notes.length) : 0);
      const anchor = measureElementInStage(stageRef.current, hoveredHistoryCard.el, {
        cx: 219,
        cy: 300,
        halfW: 20,
        halfH: 20,
      });
      return {
        source: 'history' as const,
        side: 'right' as const,
        left: clampStage(256, PAD, STAGE_WIDTH - totalW - PAD),
        top: clampStage(
          anchor.cy - totalH / 2,
          TOP_PAD,
          Math.max(TOP_PAD, STAGE_HEIGHT - totalH - BOTTOM_PAD),
        ),
        card,
        playable: false,
        comboActive: false,
        spellDamageBonus: 0,
        evolveReadyCost: undefined as number | undefined,
        notes,
        caption: hoveredHistoryCard.detail,
      };
    }

    return null;
  }, [
    chooseOnePending,
    dragState,
    evolveBases,
    handEntries,
    historyEntries,
    hoveredHandId,
    hoveredHistoryCard,
    hoveredOverlayCard,
    hoveredTarget,
    hoveredWeapon,
    isClickTargeting,
    isMulliganPhase,
    match.ended,
    match.state.wild_entity_ids,
    mulliganStep,
    opponent.board,
    opponent.hero.weapon,
    pendingDiscover,
    selection?.kind,
    viewer.board,
    viewer.hero.weapon,
    viewerSpellDamage,
    viewerSpellDamageBreakdown,
  ]);

  const getSelectionOrigin = useCallback(
    (sel: ActiveSelection): ScreenPoint | null => {
      if (sel.kind === 'hero_power') {
        return getElementCenter(heroPowerButtonRef.current);
      }
      if (sel.kind === 'type_guard') {
        return getElementCenter(typeGuardButtonRef.current);
      }
      if (sel.kind === 'attacker') {
        return 'Hero' in sel.attacker
          ? getElementCenter(heroRefs.current[sel.attacker.Hero])
          : getElementCenter(minionRefs.current[sel.attacker.Minion]);
      }
      if (sel.kind === 'card') {
        if (sel.onto !== undefined) {
          return getElementCenter(minionRefs.current[sel.onto]);
        }
        const slotEl = stageRef.current?.querySelector(
          `[data-testid="hand-slot-${sel.instanceId}"]`,
        );
        return getElementCenter(slotEl) ?? getElementCenter(heroRefs.current[viewer.id]);
      }
      return null;
    },
    [viewer.id],
  );

  const heroPowerArrowMode: 'attack' | 'play' = viewerHeroPowerMeta.baseDamage ? 'attack' : 'play';
  const targetingArrow = useMemo(() => {
    const locked = Boolean(hoveredTarget && isTargetValid(hoveredTarget));
    if (dragState) {
      if (dragState.mode === 'hero_power') {
        return {
          origin: dragState.origin,
          target: dragState.target,
          mode: heroPowerArrowMode,
          typeBurstActive:
            typeBurstActive && viewer.hero.type_burst_charges > 0 && viewerHeroPowerCanBurst,
          locked,
        };
      }
      if (dragState.mode === 'type_guard') {
        return {
          origin: dragState.origin,
          target: dragState.target,
          mode: 'play' as const,
          typeBurstActive: false,
          locked,
        };
      }
      if (dragState.mode === 'attack' || validTargets.length > 0) {
        return {
          origin: dragState.origin,
          target: dragState.target,
          mode: dragState.mode,
          typeBurstActive: typeBurstActive && viewer.hero.type_burst_charges > 0,
          locked,
        };
      }
      return null;
    }
    if (selection && validTargets.length > 0) {
      const origin = getSelectionOrigin(selection);
      if (!origin) return null;
      const target = aimPoint ?? origin;
      if (selection.kind === 'hero_power') {
        return {
          origin,
          target,
          mode: heroPowerArrowMode,
          typeBurstActive:
            typeBurstActive && viewer.hero.type_burst_charges > 0 && viewerHeroPowerCanBurst,
          locked,
        };
      }
      if (selection.kind === 'type_guard') {
        return {
          origin,
          target,
          mode: 'play' as const,
          typeBurstActive: false,
          locked,
        };
      }
      if (selection.kind === 'attacker') {
        return {
          origin,
          target,
          mode: 'attack' as const,
          typeBurstActive: typeBurstActive && viewer.hero.type_burst_charges > 0,
          locked,
        };
      }
      if (selection.kind === 'card') {
        return {
          origin,
          target,
          mode: 'play' as const,
          typeBurstActive: typeBurstActive && viewer.hero.type_burst_charges > 0,
          locked,
        };
      }
    }
    return null;
  }, [
    aimPoint,
    dragState,
    getSelectionOrigin,
    heroPowerArrowMode,
    hoveredTarget,
    isTargetValid,
    selection,
    typeBurstActive,
    validTargets.length,
    viewer.hero.type_burst_charges,
    viewerHeroPowerCanBurst,
  ]);

  return (
    <div
      data-testid="active-match-stage"
      data-match-id={match.matchId}
      data-catching-up={isYourTurnShown && !isCurrent ? 'true' : 'false'}
      data-targeting={targetingArrow ? 'true' : 'false'}
      onClick={(e) => {
        if (suppressNextStageClickRef.current) {
          suppressNextStageClickRef.current = false;
          return;
        }
        if (selection !== null && !dragState) {
          if (isClickTargeting && (e.clientX !== 0 || e.clientY !== 0)) {
            const hit = findTargetAtPoint(validTargets, { x: e.clientX, y: e.clientY });
            if (hit && handleTargetClick(hit)) {
              return;
            }
          }
          cancelAllTargeting(true);
        }
      }}
      className="pkst-match-shell fixed inset-0 z-40 overflow-clip text-[#fff1cf]"
    >
      <div
        className="pkst-match-surround"
        style={{ backgroundImage: `url('${getBoardArtUrl(boardThemeId)}')` }}
        aria-hidden="true"
      />
      <div
        ref={stageRef}
        data-testid="match-tabletop-stage"
        className="pkst-match-stage-frame absolute left-1/2 top-1/2 overflow-clip"
        style={{
          width: STAGE_WIDTH,
          height: STAGE_HEIGHT,
          transform: `translate(-50%, -50%) rotate(${rotated ? 90 : 0}deg) scale(${scale})`,
        }}
      >
        {/* Layer 1: Single Shared WebGL2 BattlefieldCanvas (strictly 1 <canvas>, 2D fallback on webglcontextlost) */}
        <BattlefieldCanvas
          themeId={boardThemeId}
          occupants={boardOccupants}
          showPerfHud={showPerfHud}
          hideChrome={!showPerfHud}
          onTogglePerfHud={() => setShowPerfHud((prev) => !prev)}
          onToyTriggered={handleToyTriggered}
          onFxReady={handleFxReady}
          className="h-full w-full"
        />

        {/* Layer 2: Pixel-Exact 16:9 Blizzard Hearthstone Tabletop HUD */}
        <div className="pointer-events-none absolute inset-0 z-20">
          <div className="pointer-events-auto absolute left-4 top-3 z-26 flex w-[210px] flex-col gap-1">
            <span className="pk-title text-[21px] leading-[1.05]">{match.opponentNickname}</span>
            <span data-testid="match-turn-badge" className="text-[15px] font-semibold text-[#e6cf9c] [text-shadow:0_1px_3px_#000]">{t('Turn {0} · {1}', match.state.turn_number, isYourTurnShown ? t('Your Turn') : t('Enemy Turn'))}</span>
            <PassiveStrip passives={opponent.active_passives} testId="opponent-passives-hud" isEnemy />
            {opponentSpellDamage > 0 && (
              <span
                data-testid="opponent-spell-damage-badge"
                title={t(
                  'Active Spell Damage +{0} (Board +{1}, Passive +{2})',
                  opponentSpellDamageBreakdown.total,
                  opponentSpellDamageBreakdown.board,
                  opponentSpellDamageBreakdown.passive,
                )}
                className="inline-flex w-fit items-center gap-1 rounded border border-[#7ad4ff]/75 bg-[#12264a]/90 px-1.5 py-0.5 text-[11px] font-bold leading-none text-[#d4f2ff] shadow-[0_1px_6px_rgba(16,44,96,0.85)]"
              >
                <GameIcon name="spell" className="h-3 w-3 text-[#7ad4ff]" />
                <span>{t('Spell Damage +{0}', opponentSpellDamage)}</span>
              </span>
            )}
            <span data-testid="active-match-id" className="sr-only">
              {match.matchId}
            </span>
          </div>

          <div className="absolute bottom-3 left-4 z-26 flex w-[210px] flex-col gap-1">
            {viewerSpellDamage > 0 && (
              <span
                data-testid="player-spell-damage-badge"
                title={t(
                  'Active Spell Damage +{0} (Board +{1}, Passive +{2})',
                  viewerSpellDamageBreakdown.total,
                  viewerSpellDamageBreakdown.board,
                  viewerSpellDamageBreakdown.passive,
                )}
                className="pointer-events-auto inline-flex w-fit items-center gap-1 rounded border border-[#7ad4ff]/80 bg-[#12264a]/92 px-1.5 py-0.5 text-[11px] font-bold leading-none text-[#d8f3ff] shadow-[0_1px_6px_rgba(16,44,96,0.85)]"
              >
                <GameIcon name="spell" className="h-3 w-3 text-[#7ad4ff]" />
                <span>{t('Spell Damage +{0}', viewerSpellDamage)}</span>
              </span>
            )}
            <PassiveStrip passives={viewer.active_passives} testId="player-passives-hud" />
            <span className="pk-title text-[21px] leading-tight">{t('You')}</span>
            <span className="text-[15px] font-semibold text-[#e6cf9c] [text-shadow:0_1px_3px_#000]">{t('{0} Trainer', t(viewer.hero.class))}</span>
          </div>

          <div
            data-testid="opponent-hand-backs"
            aria-label={t('Opponent holds {0} cards', match.state.opponent_hand_count)}
            className="pointer-events-auto absolute -top-[52px] left-1/2 z-25 flex -translate-x-1/2 items-end"
          >
            {Array.from({ length: Math.min(10, match.state.opponent_hand_count) }).map((_, i, arr) => {
              const offset = i - (arr.length - 1) / 2;
              return (
                <div
                  key={i}
                  data-card-back={opponentCardBack}
                  className="pkst-card-back -ml-5 h-[92px] w-[66px] rounded-[7px] first:ml-0"
                  style={{ transform: `translateY(${-Math.abs(offset) * 3}px) rotate(${-offset * 3.4}deg)` }}
                />
              );
            })}
          </div>

          {/* OPPONENT HERO (Top-Center sculpted cathedral-arch portrait) */}
          <div className="pointer-events-auto absolute left-1/2 top-[52px] z-26 -translate-x-1/2">
            <HeroMedallion
              testId="opponent-hero-medallion"
              hero={opponent.hero}
              label={match.opponentNickname}
              portraitSrc={
                match.mode === 'league'
                  ? getLeagueBossPortrait(match.opponentNickname)
                  : undefined
              }
              isEnemy={true}
              secretCount={match.state.opponent_secret_count}
              targetable={isTargetValid({ Hero: opponent.id })}
              targeted={
                isTargetValid({ Hero: opponent.id }) &&
                targetsEqual(hoveredTarget, { Hero: opponent.id })
              }
              damagePreview={getDamagePreviewForTarget(
                { Hero: opponent.id },
                opponent.hero.primary_type,
              )}
              medallionRef={(el) => {
                heroRefs.current[opponent.id] = el;
              }}
              onMouseEnter={() => {
                if (!targetingArrow) setHoveredTarget({ Hero: opponent.id });
              }}
              onMouseLeave={() => {
                if (!targetingArrow) {
                  setHoveredTarget((prev) =>
                    targetsEqual(prev, { Hero: opponent.id }) ? null : prev,
                  );
                }
              }}
              onClick={(e) => {
                if (handleTargetClick({ Hero: opponent.id })) {
                  e.stopPropagation();
                }
              }}
            />
          </div>

          {opponent.hero.weapon && (
            <div className="pointer-events-auto absolute left-[478px] top-[82px] z-26">
              <WeaponMedal
                weapon={opponent.hero.weapon}
                testId="opponent-weapon-slot"
                onMouseEnter={(e) =>
                  setHoveredWeapon({ side: 'opponent', el: e.currentTarget })
                }
                onMouseLeave={() =>
                  setHoveredWeapon((prev) => (prev?.side === 'opponent' ? null : prev))
                }
              />
            </div>
          )}

          <div
            data-testid="opponent-hero-power"
            data-used={opponent.hero.hero_power_used ? 'true' : 'false'}
            tabIndex={0}
            aria-label={`${opponentHeroPowerMeta.name}: ${opponentHeroPowerMeta.description}`}
            className="group pointer-events-auto absolute left-[728px] top-[80px] z-26 h-[74px] w-[74px]"
          >
            <HeroPowerCoin heroClass={opponent.hero.class} used={opponent.hero.hero_power_used} />
            {!opponent.hero.hero_power_used && (
              <span className="pk-mana-hex absolute -top-3 left-1/2 h-[30px] w-[27px] -translate-x-1/2 text-[17px]">
                {opponentHeroPowerMeta.cost}
              </span>
            )}
            <HeroPowerTip meta={opponentHeroPowerMeta} above={false} />
          </div>

          <div
            data-testid="opponent-mana-deck"
            title={t('Opponent Mana {0}/{1} · Deck {2}', opponent.mana, opponent.max_mana, match.state.opponent_deck_count)}
            className="pkst-mana-tray pointer-events-auto absolute left-[822px] top-[8px] z-26 flex items-center gap-1.5 rounded-full px-3 py-0.5"
          >
            <span className="pkst-mana-gem" data-state="full" aria-hidden="true" />
            <span className="hs-stat-text text-[18px] text-[#d3eeff]">
              {opponent.mana}/{opponent.max_mana}
            </span>
          </div>

          <div
            data-testid="opponent-deck-counter"
            title={t('Opponent Deck: {0} cards remaining', match.state.opponent_deck_count)}
            className="pointer-events-auto absolute left-[1086px] top-[250px] z-24 -translate-x-1/2 -translate-y-1/2"
          >
            <DeckStack count={match.state.opponent_deck_count} cardBack={opponentCardBack} />
          </div>

          {/* OPPONENT PARTNER PEDESTAL (Top-Right corner, diagonally balanced with player partner) */}
          <div className="pointer-events-auto absolute right-[16px] top-[64px] z-26">
            <PartnerPedestal
              ref={(el) => {
                partnerRefs.current[opponent.id] = el;
              }}
              dexId={opponentPartner.dexId}
              shiny={opponentPartner.shiny}
              side="opponent"
              activeEmote={opponentEmotesMuted ? null : partnerEmotesShown[opponent.id]}
              reaction={partnerReaction[opponent.id]}
              muted={opponentEmotesMuted}
              onClick={handleOpponentPartnerClick}
            />
          </div>

          <aside
            data-testid="action-history-bar"
            aria-label={t('Action history')}
            className="pointer-events-auto absolute left-[195px] top-[218px] z-25 flex h-[300px] w-[48px] flex-col items-center gap-[3px]"
          >
            {historyEntries.map((entry) => (
              <div
                key={entry.id}
                data-testid="action-history-item"
                data-tone={entry.tone}
                className="pkst-history-tile group"
                onMouseEnter={(e) => {
                  if (entry.cardId) {
                    setHoveredHistoryCard({
                      id: entry.id,
                      cardId: entry.cardId,
                      detail: entry.detail,
                      el: e.currentTarget,
                    });
                  }
                }}
                onMouseLeave={() => {
                  if (entry.cardId) {
                    setHoveredHistoryCard((prev) => (prev?.id === entry.id ? null : prev));
                  }
                }}
              >
                {entry.artwork && <img src={entry.artwork} alt="" draggable={false} />}
                <GameIcon
                  name={entry.icon}
                  className={entry.artwork ? 'absolute -bottom-0.5 -right-0.5 h-3.5 w-3.5 drop-shadow-[0_0_2px_#000]' : 'h-5 w-5'}
                />
                {!entry.cardId && (
                  <span className="pkst-tip pk-paper left-[48px] top-0">
                    <strong className="block font-[family-name:var(--pk-display)] text-[16px] font-normal">{entry.label}</strong>
                    <span className="text-[15px] font-semibold leading-tight">{entry.detail}</span>
                  </span>
                )}
              </div>
            ))}
          </aside>

          {/* Inverse Room Banner */}
          {inverseRoomTurns > 0 && (
            <div
              role="status"
              data-testid="inverse-room-banner"
              className="pointer-events-none absolute left-1/2 top-[178px] z-29 -translate-x-1/2 rounded-full border-2 border-[#d9a6ff] bg-[#361557]/90 px-4 py-1 font-[family-name:var(--pk-display)] text-[14px] tracking-wide text-[#f6e5ff] shadow-[0_0_16px_rgba(180,96,255,0.75)]"
            >
              {t('Inverse Room active')}
            </div>
          )}

          {/* Opponent Disconnected Banner */}
          {live.opponentDisconnected && (
            <div
              role="status"
              data-testid="match-opponent-disconnected"
              className="pointer-events-auto absolute left-1/2 top-[22%] z-30 -translate-x-1/2 pk-message"
            >{t('{0} disconnected — waiting {1}s for reconnect…', match.opponentNickname, graceSeconds)}</div>
          )}

          {/* OPPONENT 7-SLOT MINION ROW (Open sunlit sandstone battlefield) */}
          <div
            data-testid="opponent-board-row"
            className="pointer-events-auto absolute left-1/2 top-[282px] z-24 flex h-[142px] w-[800px] -translate-x-1/2 -translate-y-1/2 items-center justify-center gap-0.5"
          >
            {opponent.board.slice(0, 7).map((m) => {
              const targetRef: TargetRef = { Minion: m.entity_id };
              const valid = isTargetValid(targetRef);
              const isWild = (match.state.wild_entity_ids ?? []).includes(m.entity_id);
              const token = minionToTokenData(m, true, false, isWild);
              return (
                <div
                  key={m.entity_id}
                  ref={(el) => {
                    minionRefs.current[m.entity_id] = el;
                  }}
                >
                  <MinionToken
                    minion={token}
                    highlighted={valid}
                    targeted={valid && targetsEqual(hoveredTarget, targetRef)}
                    damagePreview={getDamagePreviewForTarget(targetRef, m.pokemon_type)}
                    onMouseEnter={() => {
                      if (!targetingArrow) setHoveredTarget(targetRef);
                    }}
                    onMouseLeave={() => {
                      if (!targetingArrow) {
                        setHoveredTarget((prev) =>
                          targetsEqual(prev, targetRef) ? null : prev,
                        );
                      }
                    }}
                    onClick={(_, e) => {
                      if (handleTargetClick(targetRef)) {
                        e.stopPropagation();
                      }
                    }}
                  />
                </div>
              );
            })}
          </div>

          {live.rope && (
            <TurnRopeBar
              rope={live.rope}
              ended={Boolean(live.ended)}
              audio={audio}
              fxRef={fxRef}
            />
          )}

          {/* PLAYER 7-SLOT MINION ROW & PLAY-CARD DROP ZONE */}
          <div
            ref={boardDropRef}
            data-testid="player-board-row"
            data-drop-active={
              isSelectingUntargetedCard || dragState?.mode === 'play' ? 'true' : 'false'
            }
            onClick={(e) => {
              if (isSelectingUntargetedCard && selection?.kind === 'card') {
                e.stopPropagation();
                dispatchPlayCard(selection.handIndex, null, selection.chooseOneIndex);
              }
            }}
            className={[
              'pkst-drop-zone pointer-events-auto absolute left-1/2 top-[426px] z-24 flex h-[142px] w-[800px] -translate-x-1/2 -translate-y-1/2 items-center justify-center gap-0.5',
              isSelectingUntargetedCard || dragState?.mode === 'play' ? 'cursor-pointer' : '',
            ].join(' ')}
          >
            {viewer.board.slice(0, 7).map((m) => {
              const selfRef: TargetRef = { Minion: m.entity_id };
              const attackable = isYourTurn && canAttackWith(match.validActions, selfRef);
              const validFriendlyTarget = isTargetValid(selfRef);
              const isSelectedAttacker =
                (selection?.kind === 'attacker' && targetsEqual(selection.attacker, selfRef)) ||
                (dragState?.mode === 'attack' && targetsEqual(dragState.attacker, selfRef));
              const token = minionToTokenData(m, false, attackable);
              const evolvePreview =
                selection?.kind === 'card' && evolveBases.includes(m.entity_id)
                  ? computeEvolvePreview(selection.card, m, viewer)
                  : null;
              const evolveCost = evolvePreview?.cost;

              return (
                <div
                  key={m.entity_id}
                  ref={(el) => {
                    minionRefs.current[m.entity_id] = el;
                  }}
                >
                  <MinionToken
                    minion={token}
                    highlighted={isSelectedAttacker || validFriendlyTarget}
                    evolveCost={evolveCost}
                    evolvePreview={evolvePreview}
                    targeted={
                      validFriendlyTarget &&
                      (targetsEqual(hoveredTarget, selfRef) || dragEvolveBase === m.entity_id)
                    }
                    onMouseEnter={() => {
                      if (!targetingArrow) setHoveredTarget(selfRef);
                    }}
                    onMouseLeave={() => {
                      if (!targetingArrow) {
                        setHoveredTarget((prev) =>
                          targetsEqual(prev, selfRef) ? null : prev,
                        );
                      }
                    }}
                    onClick={(eMinion, e) => {
                      if (validFriendlyTarget && selection && selection.kind !== 'attacker') {
                        e.stopPropagation();
                        handleTargetClick(selfRef);
                        return;
                      }
                      if (isSelectingUntargetedCard && selection?.kind === 'card') {
                        e.stopPropagation();
                        dispatchPlayCard(selection.handIndex, null, selection.chooseOneIndex);
                        return;
                      }
                      if (targetsEqual(suppressAttackClickRef.current, selfRef)) {
                        suppressAttackClickRef.current = null;
                        e.stopPropagation();
                        return;
                      }
                      if (isClickTargeting) {
                        e.stopPropagation();
                        cancelAllTargeting(true);
                        return;
                      }
                      if (!attackable) return;
                      e.stopPropagation();
                      const origin = getElementCenter(e.currentTarget);
                      audio.playTargetSelect();
                      setSelection({
                        kind: 'attacker',
                        attacker: selfRef,
                        attackPower: eMinion.attack,
                        pokemonType: eMinion.pokemonType,
                      });
                      setAimPoint(pointFromEvent(e, origin));
                    }}
                    onPointerDown={(eMinion, e) => {
                      suppressAttackClickRef.current = null;
                      if (e.button !== 0 || !attackable) return;
                      if (isClickTargeting) return;
                      if (validFriendlyTarget && selection && selection.kind !== 'attacker') return;
                      const rect = e.currentTarget.getBoundingClientRect();
                      attackDragRef.current = {
                        pointerId: e.pointerId ?? 0,
                        attacker: selfRef,
                        sourceEl: e.currentTarget,
                        attackPower: eMinion.attack,
                        pokemonType: eMinion.pokemonType,
                        origin: {
                          x: rect.left + rect.width / 2,
                          y: rect.top + rect.height / 2,
                        },
                        started: false,
                        startedAt: performance.now(),
                        pointerSamples: 0,
                        pointerType: e.pointerType || 'mouse',
                        isTrusted: e.isTrusted,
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
            onClick={(e) => {
              e.stopPropagation();
              audio.playEndTurn();
              cancelAllTargeting(false);
              setChooseOnePending(null);
              client.sendAction({ EndTurn: { player: match.yourPlayerId } });
            }}
            className="pkst-end-turn-btn pointer-events-auto absolute left-[1040px] top-[357px] z-28 flex h-[78px] w-[142px] -translate-x-1/2 -translate-y-1/2 cursor-pointer items-center justify-center px-2 text-[18px] leading-none"
          >
            {isYourTurnShown ? t('End Turn') : t('Enemy Turn')}
          </button>

          <div
            data-testid="player-deck-counter"
            title={t('Your Deck: {0} cards remaining', viewer.deck_count)}
            className="pointer-events-auto absolute left-[1086px] top-[464px] z-24 -translate-x-1/2 -translate-y-1/2"
          >
            <DeckStack count={viewer.deck_count} fatigue={viewer.fatigue_counter + 1} cardBack={yourCardBack} />
          </div>

          {/* PLAYER HERO (Bottom-Center sculpted cathedral-arch portrait, cleanly below minions & above bottom hand) */}
          <div className="pointer-events-auto absolute left-1/2 top-[492px] z-28 -translate-x-1/2">
            <HeroMedallion
              testId="player-hero-medallion"
              hero={viewer.hero}
              label={t('You')}
              isEnemy={false}
              secretCount={viewer.secret_count}
              targetable={isTargetValid({ Hero: viewer.id })}
              targeted={
                isTargetValid({ Hero: viewer.id }) &&
                targetsEqual(hoveredTarget, { Hero: viewer.id })
              }
              canAttack={viewerHeroCanAttack}
              medallionRef={(el) => {
                heroRefs.current[viewer.id] = el;
              }}
              onMouseEnter={() => {
                if (!targetingArrow) setHoveredTarget({ Hero: viewer.id });
              }}
              onMouseLeave={() => {
                if (!targetingArrow) {
                  setHoveredTarget((prev) =>
                    targetsEqual(prev, { Hero: viewer.id }) ? null : prev,
                  );
                }
              }}
              onPointerDown={(e) => {
                suppressAttackClickRef.current = null;
                if (e.button !== 0 || !viewerHeroCanAttack) return;
                if (isClickTargeting) return;
                const heroRef: TargetRef = { Hero: viewer.id };
                if (isTargetValid(heroRef) && selection && selection.kind !== 'attacker') return;
                const rect = e.currentTarget.getBoundingClientRect();
                attackDragRef.current = {
                  pointerId: e.pointerId ?? 0,
                  attacker: heroRef,
                  sourceEl: e.currentTarget,
                  attackPower: (viewer.hero.weapon?.attack ?? 0) + (viewer.hero.temp_attack ?? 0),
                  pokemonType: viewer.hero.weapon?.pokemon_type ?? viewer.hero.primary_type,
                  origin: {
                    x: rect.left + rect.width / 2,
                    y: rect.top + rect.height / 2,
                  },
                  started: false,
                  startedAt: performance.now(),
                  pointerSamples: 0,
                  pointerType: e.pointerType || 'mouse',
                  isTrusted: e.isTrusted,
                };
              }}
              onClick={(e) => {
                const heroRef: TargetRef = { Hero: viewer.id };
                if (isTargetValid(heroRef) && selection && selection.kind !== 'attacker') {
                  e.stopPropagation();
                  handleTargetClick(heroRef);
                  return;
                }
                if (targetsEqual(suppressAttackClickRef.current, heroRef)) {
                  suppressAttackClickRef.current = null;
                  e.stopPropagation();
                  return;
                }
                if (isClickTargeting) {
                  e.stopPropagation();
                  cancelAllTargeting(true);
                  return;
                }
                if (!viewerHeroCanAttack) return;
                e.stopPropagation();
                const origin = getElementCenter(e.currentTarget);
                audio.playTargetSelect();
                setSelection({
                  kind: 'attacker',
                  attacker: heroRef,
                  attackPower: (viewer.hero.weapon?.attack ?? 0) + (viewer.hero.temp_attack ?? 0),
                  pokemonType: viewer.hero.weapon?.pokemon_type ?? viewer.hero.primary_type,
                });
                setAimPoint(pointFromEvent(e, origin));
              }}
            />
          </div>

          <div className="pointer-events-auto absolute right-[728px] top-[508px] z-29 flex items-center gap-3">
            {viewer.hero.weapon && (
              <WeaponMedal
                weapon={viewer.hero.weapon}
                testId="player-weapon-slot"
                onMouseEnter={(e) =>
                  setHoveredWeapon({ side: 'player', el: e.currentTarget })
                }
                onMouseLeave={() =>
                  setHoveredWeapon((prev) => (prev?.side === 'player' ? null : prev))
                }
              />
            )}

            <TypeBurstGauge
              charges={viewer.hero.type_burst_charges}
              active={typeBurstActive}
              disabled={!isYourTurn}
              onToggle={handleToggleTypeBurst}
              guardActive={selection?.kind === 'type_guard' || dragState?.mode === 'type_guard'}
              canGuard={viewerCanGuard}
              onToggleGuard={handleToggleTypeGuard}
              onGuardPointerDown={handleTypeGuardPointerDown}
              guardButtonRef={typeGuardButtonRef}
            />
          </div>

          {/* PLAYER 3D FLIPPING HERO POWER COIN (Symmetrical RIGHT of Player Hero) */}
          <button
            ref={heroPowerButtonRef}
            type="button"
            data-testid="hero-power-button"
            data-used={viewer.hero.hero_power_used ? 'true' : 'false'}
            data-ready={viewerHeroPowerReady ? 'true' : 'false'}
            disabled={!viewerHeroPowerReady}
            onClick={handleHeroPowerClick}
            onPointerDown={handleHeroPowerPointerDown}
            aria-label={t('{0} ({1} Mana): {2}', viewerHeroPowerMeta.name, viewerHeroPowerMeta.cost, viewerHeroPowerMeta.description)}
            className={[
              'group pointer-events-auto absolute left-[728px] top-[508px] z-29 h-[82px] w-[82px] rounded-full',
              viewerHeroPowerReady
                ? viewerHeroPowerTargeted
                  ? 'cursor-grab touch-none active:cursor-grabbing'
                  : 'cursor-pointer'
                : 'cursor-not-allowed',
            ].join(' ')}
          >
            <HeroPowerCoin
              heroClass={viewer.hero.class}
              used={viewer.hero.hero_power_used}
              ready={viewerHeroPowerReady}
              selected={selection?.kind === 'hero_power' || dragState?.mode === 'hero_power'}
            />
            {!viewer.hero.hero_power_used && (
              <span className="pk-mana-hex absolute -top-3 left-1/2 h-[33px] w-[30px] -translate-x-1/2 text-[19px]">
                {viewerHeroPowerMeta.cost}
              </span>
            )}
            {selection?.kind !== 'hero_power' && dragState?.mode !== 'hero_power' && (
              <HeroPowerTip meta={viewerHeroPowerMeta} above />
            )}
          </button>

          {/* PLAYER FANNED HAND ARC (Bottom-Center — 100% inside 16:9 viewport, ZERO scroll/overlap, zooms cleanly on hover) */}
          <div className="pointer-events-none absolute -bottom-[66px] left-1/2 z-30 -translate-x-1/2">
            <HandArc
              className="origin-bottom scale-[0.74]"
              cards={handEntries}
              selectedInstanceId={selection?.kind === 'card' ? selection.instanceId : null}
              draggingInstanceId={dragState?.instanceId ?? placing?.instanceId ?? null}
              previewedInstanceId={battleInspector?.source === 'hand' ? hoveredHandId : null}
              cardSize="sm"
              disableHover={Boolean(targetingArrow)}
              disableKeywordTooltip
              externalHoverPreview
              onCardHover={(entry) => setHoveredHandId(entry ? entry.instanceId : null)}
              onCardClick={(entry, _gesture, e) => {
                const handIndex = handEntries.findIndex(
                  (h) => h.instanceId === entry.instanceId,
                );
                if (handIndex < 0) return;
                if (isClickTargeting) {
                  e?.stopPropagation();
                  cancelAllTargeting(true);
                  return;
                }
                if (!entry.playable) {
                  if (selection !== null) {
                    e?.stopPropagation();
                    cancelAllTargeting(true);
                  } else if (isYourTurn) {
                    audio.playUiError();
                  }
                  return;
                }
                e?.stopPropagation();
                if (selection?.kind === 'card' && selection.handIndex === handIndex) {
                  if (
                    validTargets.length === 0 &&
                    dispatchPlayCard(handIndex, null, selection.chooseOneIndex)
                  ) {
                    return;
                  }
                  cancelAllTargeting(true);
                  return;
                }
                audio.playCardPickup();
                beginPlayHandIndex(handIndex, entry, false, e);
              }}
              onDragStart={(entry, origin) => {
                if (!entry.playable || isClickTargeting) return false;
                const handIndex = handEntries.findIndex(
                  (h) => h.instanceId === entry.instanceId,
                );
                if (handIndex < 0) return false;
                audio.playCardPickup();
                const outcome = beginPlayHandIndex(handIndex, entry, false);
                if (outcome === 'choose_one' || outcome === 'none') return false;
                handDragActiveRef.current = true;
                setAimPoint(null);
                setDragState({
                  mode: 'play',
                  origin,
                  target: origin,
                  handIndex,
                  instanceId: entry.instanceId,
                  card: entry.card,
                });
                return true;
              }}
              onDragMove={(entry, point) => {
                if (!handDragActiveRef.current) return;
                setDragState((prev) => (prev ? { ...prev, target: point } : null));
                const handIndex = handEntries.findIndex(
                  (h) => h.instanceId === entry.instanceId,
                );
                if (handIndex >= 0 && entry.playable) {
                  const targets = validTargetsFor(match.validActions, {
                    kind: 'play_card',
                    handIndex,
                  });
                  if (targets.length > 0) {
                    const hit = findTargetAtPoint(targets, point);
                    setHoveredTarget((prev) =>
                      hit ? (targetsEqual(prev, hit) ? prev : hit) : prev === null ? prev : null,
                    );
                  }
                }
              }}
              onDragEnd={(entry, point) => {
                const wasDragging = handDragActiveRef.current;
                handDragActiveRef.current = false;
                setDragState(null);
                setHoveredTarget(null);
                if (!wasDragging || chooseOnePending) return;
                suppressNextStageClickRef.current = true;
                const handIndex = handEntries.findIndex(
                  (h) => h.instanceId === entry.instanceId,
                );
                if (handIndex < 0 || !entry.playable) return;

                const base = evolveBaseAt(handIndex, point);
                if (base !== undefined) {
                  beginEvolve(handIndex, entry, base, point);
                  return;
                }

                const targets = validTargetsFor(match.validActions, {
                  kind: 'play_card',
                  handIndex,
                });
                if (targets.length > 0) {
                  const hit = findTargetAtPoint(targets, point);
                  if (hit) {
                    dispatchPlayCard(handIndex, hit, null);
                  } else {
                    setSelection(null);
                    setAimPoint(null);
                  }
                  return;
                }

                const stageEl = stageRef.current;
                const canPlayUntargeted = match.validActions.some(
                  (va) =>
                    'PlayCard' in va.action &&
                    va.action.PlayCard.hand_index === handIndex &&
                    va.action.PlayCard.target === null,
                );
                if (stageEl && canPlayUntargeted) {
                  const sr = stageEl.getBoundingClientRect();
                  const depth = rotated
                    ? (sr.right - point.x) / sr.width
                    : (point.y - sr.top) / sr.height;
                  if (depth <= 0.74) {
                    setPlacing({ card: entry.card, at: point, instanceId: entry.instanceId });
                    beginPlayHandIndex(handIndex, entry, true);
                    return;
                  }
                }
                setSelection(null);
                setAimPoint(null);
              }}
              onDragCancel={() => cancelAllTargeting(true)}
            />
          </div>

          {/* PLAYER PARTNER PEDESTAL & UTILITY HUB (Bottom-Left corner, unobstructed by hand or board) */}
          <div className="pointer-events-auto absolute bottom-[14px] left-[14px] z-29">
            <PartnerPedestal
              ref={(el) => {
                partnerRefs.current[match.yourPlayerId] = el;
              }}
              dexId={yourPartner.dexId}
              shiny={yourPartner.shiny}
              side="player"
              coach={partnerCoachSignal}
              activeEmote={partnerEmotesShown[match.yourPlayerId]}
              reaction={partnerReaction[match.yourPlayerId]}
              menuOpen={partnerMenuOpen}
              onClick={handlePlayerPartnerClick}
            />
          </div>

          <div className="pointer-events-auto">
            <PartnerQuickMenu
              open={partnerMenuOpen && !match.ended}
              activeTab={partnerMenuTab}
              onSelectTab={(tab) => {
                audio.playUiClick();
                setPartnerMenuTab(tab);
              }}
              onClose={() => setPartnerMenuOpen(false)}
              enemyTargets={enemyBoardTargets}
              inverseRoomActive={inverseRoomTurns > 0}
              quests={livePartnerQuests}
              questsLoading={questsLoading}
              emoteCooldownMs={emoteCooldownMs}
              onSendEmote={handleSendPartnerEmote}
            />
          </div>

          <div
            data-testid="mana-crystal-tray"
            className="pkst-mana-tray pointer-events-auto absolute bottom-[10px] right-[12px] z-27 flex items-center gap-2 rounded-full px-3 py-1"
          >
            {viewer.overloaded_mana > 0 && (
              <span data-testid="mana-overloaded-badge" className="pkst-overload">
                <GameIcon name="lock" className="h-3.5 w-3.5" /> {viewer.overloaded_mana} {t('Locked')}
              </span>
            )}
            {viewer.next_turn_overload > 0 && (
              <span data-testid="mana-next-overload-badge" className="pkst-overload">{t('Next: -{0}', viewer.next_turn_overload)}</span>
            )}
            <span data-testid="mana-readout" className="hs-stat-text text-[22px] text-[#d3eeff]">
              {viewer.mana}/{viewer.max_mana}
            </span>
            <div className="flex items-center gap-px" aria-label={t('Mana crystals')}>
              {manaSlots.map((slotState, i) => (
                <span
                  key={i}
                  data-testid={`mana-gem-${i}`}
                  data-state={slotState}
                  className="pkst-mana-gem inline-flex items-center justify-center text-[#fff3cc]"
                >
                  {slotState === 'locked' && <GameIcon name="lock" className="h-2.5 w-2.5" />}
                </span>
              ))}
            </div>
          </div>

          <div className="pointer-events-auto absolute right-3 top-3 z-28 flex items-center gap-2">
            {!match.ended && (
              <button
                type="button"
                data-testid="match-speed-toggle"
                data-speed={battleSpeed}
                title={t('Battle Speed ({0}x)', battleSpeed)}
                aria-label={t('Battle Speed ({0}x)', battleSpeed)}
                onClick={handleCycleBattleSpeed}
                className="pkst-stud !px-2 font-[family-name:var(--pk-display)] text-[14px] leading-none text-[#ffe899]"
              >
                {battleSpeed}×
              </button>
            )}

            <AudioControl variant="match" audio={audio} />

            {!match.ended && (
              <button
                type="button"
                data-testid="match-concede-btn"
                title={t('Concede Match')}
                aria-label={t('Concede')}
                onClick={() => {
                  audio.playUiClick();
                  client.sendAction({ Concede: { player: match.yourPlayerId } });
                }}
                className="pkst-stud"
              >
                <GameIcon name="flag" className="h-5 w-5" />
              </button>
            )}
          </div>

          {/* Contextual Evolution Guidance Strip while holding/selecting an evolution card */}
          {selection?.kind === 'card' &&
            selection.onto === undefined &&
            evolveBases.length > 0 &&
            (() => {
              const baseMinion = viewer.board.find((m) => evolveBases.includes(m.entity_id));
              if (!baseMinion) return null;
              const preview = computeEvolvePreview(selection.card, baseMinion, viewer);
              const canPlayDirectly = match.validActions.some(
                (va) =>
                  'PlayCard' in va.action &&
                  va.action.PlayCard.hand_index === selection.handIndex,
              );
              const { firstCardReduction } = getEvolvePassiveMods(viewer.active_passives);
              const directCost = Math.max(
                0,
                selection.card.cost - (viewer.cards_played_this_turn === 0 ? firstCardReduction : 0),
              );
              const baseName = resolveCardName(baseMinion.card_id);
              return (
                <div
                  data-testid="evolve-hint-bar"
                  className="pkst-evolve-hint-bar pointer-events-none absolute left-1/2 top-[176px] z-35 -translate-x-1/2"
                >
                  <GameIcon name="power" className="h-4 w-4 shrink-0 text-[#9dffce]" />
                  <span>
                    {canPlayDirectly
                      ? t(
                          'Drop on {0} to Evolve ({1} Mana · +{2}/+{3} · Full Heal & Re-attack) — or empty board to Play ({4} Mana)',
                          baseName,
                          preview.cost,
                          preview.bonusAttack,
                          preview.bonusHealth,
                          directCost,
                        )
                      : t(
                          'Click or drop on {0} to Evolve ({1} Mana · +{2}/+{3} · Full Heal & Re-attack)',
                          baseName,
                          preview.cost,
                          preview.bonusAttack,
                          preview.bonusHealth,
                        )}
                  </span>
                </div>
              );
            })()}

          {/* Transient Elemental Impact Callout (compact, non-blocking) */}
          {impactCallout && (
            <div
              data-testid="type-burst-callout"
              data-tone={impactCallout.tone}
              className="pkst-super-effective-callout pointer-events-none absolute left-1/2 top-[250px] z-40 text-center"
            >
              <div className="pkst-callout-word">
                {impactCallout.multiplier ? `${impactCallout.multiplier} ` : ''}
                {impactCallout.headline}
              </div>
              <div className="pk-title text-[20px]">{impactCallout.detail}</div>
            </div>
          )}

          {/* Subtle Corner Toy Toast */}
          {toyToast && (
            <div className="pk-message pointer-events-none absolute left-1/2 top-[346px] z-30 -translate-x-1/2">
              {toyToast}
            </div>
          )}
        </div>

        <div
          ref={fxLayerRef}
          data-opponent-card-back={opponentCardBack}
          className="pointer-events-none absolute inset-0 z-[46]"
          aria-hidden="true"
        />

        {revealed && !match.ended && (
          <div key={revealed.key} className="pkst-reveal" aria-hidden="true">
            {revealed.cardId === HIDDEN_CARD_ID ? (
              <div
                data-card-back={opponentCardBack}
                className="pkst-card-back h-[300px] w-[212px] rounded-[18px]"
              />
            ) : (
              <CardView
                card={cardIdToViewData(revealed.cardId)}
                spellDamageBonus={revealed.spellDamageBonus ?? 0}
                size="lg"
                hoverable={false}
              />
            )}
          </div>
        )}

        {/* OVERLAY 1: Mulligan Overlay */}
        {(isMulliganPhase || mulliganStep === 'dealing') && !match.ended && (
          <div
            data-testid="mulligan-overlay"
            className="pkst-scrim z-30"
          >
              <h2 className="pk-ribbon">
                {mulliganStep === 'dealing'
                  ? t('Your Opening Hand')
                  : viewer.mulligan_done
                    ? t('Waiting for Opponent Mulligan…')
                    : t('Choose Cards to Replace')}
              </h2>
              <div className="flex items-center justify-center gap-8">
                {(viewer.hand ?? []).slice(0, mulliganHandSize.current || undefined).map((cardInst, idx) => {
                  const marked = !viewer.mulligan_done && mulliganReplace.has(idx);
                  const view = cardInstanceToViewData(cardInst);
                  return (
                    <div
                      key={`${cardInst.entity_id}-${idx}`}
                      data-testid={`mulligan-card-${idx}`}
                      data-marked-replace={marked ? 'true' : 'false'}
                      data-leaving={marked && mulliganStep === 'sending' ? 'true' : undefined}
                      className="relative cursor-pointer transition-transform hover:-translate-y-1"
                      onClick={() => {
                        if (viewer.mulligan_done || mulliganStep !== 'choosing') return;
                        audio.playCardFlip();
                        setMulliganReplace((prev) => {
                          const next = new Set(prev);
                          if (next.has(idx)) next.delete(idx);
                          else next.add(idx);
                          return next;
                        });
                      }}
                      onMouseEnter={(e) =>
                        setHoveredOverlayCard({
                          key: `mulligan-${cardInst.entity_id}-${idx}`,
                          card: view,
                          el: e.currentTarget,
                        })
                      }
                      onMouseLeave={() =>
                        setHoveredOverlayCard((prev) =>
                          prev?.key === `mulligan-${cardInst.entity_id}-${idx}` ? null : prev,
                        )
                      }
                    >
                      <CardView card={view} size="lg" hoverable={false} disableKeywordTooltip />
                      {marked && (
                        <div
                          data-testid={`mulligan-replace-badge-${idx}`}
                          className="pkst-replace-mark"
                        >
                          <span>{t('Replace')}</span>
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>

              {!viewer.mulligan_done && mulliganStep === 'choosing' && (
                <p className="text-[17px] font-semibold text-[#f3dcae]">
                  {t('You keep every card if you do not choose within 75 seconds.')}
                </p>
              )}
              {!viewer.mulligan_done && mulliganStep === 'choosing' && (
                <button
                  type="button"
                  data-testid="mulligan-confirm-button"
                  onClick={handleConfirmMulligan}
                  className="pk-btn min-w-[260px] text-[20px]"
                >{t('Confirm Mulligan{0}', mulliganReplace.size > 0 ? t(' (Replace {0})', mulliganReplace.size) : t(' (Keep All)'))}</button>
              )}
          </div>
        )}

        {/* OVERLAY 2: Discover 3-Card Picker */}
        {pendingDiscover && !match.ended && (
          <div
            data-testid="discover-overlay"
            className="pkst-scrim z-30"
          >
              <h2 className="pk-ribbon">{t('Choose One of Three Cards')}</h2>
              <div className="flex items-center justify-center gap-10">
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
                    className="cursor-pointer rounded-2xl transition-transform hover:-translate-y-2"
                    onMouseEnter={(e) =>
                      setHoveredOverlayCard({
                        key: `discover-${cardId}-${idx}`,
                        card: cardIdToViewData(cardId),
                        el: e.currentTarget,
                      })
                    }
                    onMouseLeave={() =>
                      setHoveredOverlayCard((prev) =>
                        prev?.key === `discover-${cardId}-${idx}` ? null : prev,
                      )
                    }
                  >
                    <CardView card={cardIdToViewData(cardId)} size="lg" hoverable={false} disableKeywordTooltip />
                  </div>
                ))}
              </div>
          </div>
        )}

        {/* OVERLAY 3: Choose One Dual Picker */}
        {chooseOnePending && !match.ended && (
          <div
            data-testid="choose-one-overlay"
            className="pkst-scrim z-30"
          >
              <h2 className="pk-ribbon">{t('{0}: Choose One', chooseOnePending.card.name)}</h2>
              <div className="flex items-center justify-center gap-8">
                <div
                  onMouseEnter={(e) =>
                    setHoveredOverlayCard({
                      key: `choose-${chooseOnePending.instanceId}`,
                      card: chooseOnePending.card,
                      el: e.currentTarget,
                    })
                  }
                  onMouseLeave={() =>
                    setHoveredOverlayCard((prev) =>
                      prev?.key === `choose-${chooseOnePending.instanceId}` ? null : prev,
                    )
                  }
                >
                  <CardView
                    card={chooseOnePending.card}
                    spellDamageBonus={viewerSpellDamage}
                    size="lg"
                    hoverable={false}
                    disableKeywordTooltip
                  />
                </div>
                {chooseOnePending.options.map((optText, optIdx) => {
                  const boostedOpt = applySpellDamageToText(
                    optText,
                    viewerSpellDamage,
                    chooseOnePending.card.kind,
                  );
                  return (
                  <button
                    key={optIdx}
                    type="button"
                    data-testid={`choose-one-option-${optIdx}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      audio.playCardFlip();
                      const targets = validTargetsFor(match.validActions, {
                        kind: 'play_card',
                        handIndex: chooseOnePending.handIndex,
                        chooseOneIndex: optIdx,
                      });
                      if (targets.length > 0) {
                        const slotEl = stageRef.current?.querySelector(
                          `[data-testid="hand-slot-${chooseOnePending.instanceId}"]`,
                        );
                        setSelection({
                          kind: 'card',
                          handIndex: chooseOnePending.handIndex,
                          instanceId: chooseOnePending.instanceId,
                          card: chooseOnePending.card,
                          chooseOneIndex: optIdx,
                        });
                        setAimPoint(pointFromEvent(e, getElementCenter(slotEl)));
                        setChooseOnePending(null);
                      } else {
                        dispatchPlayCard(chooseOnePending.handIndex, null, optIdx);
                      }
                    }}
                    className="pk-wood pkst-choice"
                  >
                    {boostedOpt.segments.map((seg, segIdx) =>
                      seg.boosted ? (
                        <em key={segIdx} className="not-italic font-extrabold text-[#9ae0ff]">
                          {seg.text}
                        </em>
                      ) : (
                        <React.Fragment key={segIdx}>{seg.text}</React.Fragment>
                      ),
                    )}
                  </button>
                  );
                })}
              </div>

              <button
                type="button"
                onClick={() => {
                  audio.playUiClick();
                  setChooseOnePending(null);
                }}
                className="pk-btn pk-btn--stone"
              >{t('Cancel')}</button>
          </div>
        )}

        {battleInspector && (
          <div
            data-testid="battle-card-inspector"
            data-source={battleInspector.source}
            data-side={battleInspector.side}
            className="pkst-card-inspector"
            style={{ left: battleInspector.left, top: battleInspector.top }}
          >
            {battleInspector.card && (
              <div className="flex flex-col items-center gap-1.5">
                {battleInspector.caption && (
                  <span className="pk-paper px-2.5 py-1 text-[13px] font-bold leading-tight">
                    {battleInspector.caption}
                  </span>
                )}
                <CardView
                  card={battleInspector.card}
                  testId={`inspector-card-view-${battleInspector.card.cardId}`}
                  playable={battleInspector.playable}
                  comboActive={battleInspector.comboActive}
                  spellDamageBonus={battleInspector.spellDamageBonus}
                  evolveReadyCost={battleInspector.evolveReadyCost}
                  size="xl"
                  hoverable={false}
                  disableKeywordTooltip
                />
              </div>
            )}
            {battleInspector.notes.length > 0 && (
              <div className="pkst-card-inspector__tips">
                {battleInspector.notes.map((note) => (
                  <div
                    key={note.id}
                    role="tooltip"
                    data-testid={`battle-keyword-tooltip-${note.id}`}
                    className="pk-paper pkst-card-inspector__tip"
                  >
                    <strong className="pkst-card-inspector__tip-title">{note.title}</strong>
                    <span className="pkst-card-inspector__tip-desc">{note.description}</span>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        {/* OVERLAY 4: Post-Match Reward Modal */}
        {match.ended && (() => {
          const inlineTowerActive = Boolean(
            endedTowerOutcome && endedTowerOutcome.won && !endedTowerOutcome.run_finished,
          );
          const showInlineEndlessChoice = Boolean(
            inlineTowerActive &&
              endedTowerOutcome?.reached_standard_victory &&
              !inMatchEndlessUnlocked,
          );
          const showInlineTowerDraft = Boolean(
            inlineTowerActive && !showInlineEndlessChoice && inMatchTowerDraft,
          );
          const inlineDeck = inMatchTowerRun?.deck ?? [];
          const inlineShinySet = new Set(inMatchTowerRun?.shiny_indices ?? []);
          const inlineCanTrim = inlineDeck.length > 8;
          const inlineCanForge = inlineDeck.some((_, i) => !inlineShinySet.has(i));
          const inlineSafeCampIdx = Math.min(
            inMatchCampCardIndex,
            Math.max(0, inlineDeck.length - 1),
          );
          const inlineForgeBlocked =
            inMatchCampAction === 'forge' && inlineShinySet.has(inlineSafeCampIdx);
          const inlineHasRelics = (inMatchTowerDraft?.relic_choices.length ?? 0) > 0;
          const inlineRerolls = inMatchTowerRun?.rerolls_remaining ?? 0;

          return (
          <div
            data-testid="post-match-modal"
            className="pkst-scrim z-40 !gap-2"
          >
            <div
              className={`pkst-result ${showInlineTowerDraft ? 'scale-[0.72] -my-6' : ''}`}
              data-won={match.ended.winner === match.yourPlayerId ? 'true' : 'false'}
            >
              <div className="pkst-result__rays" aria-hidden="true" />
              <img src="/ui/crest.webp" alt="" draggable={false} className="pkst-result__crest" />
              <div className="pkst-result__hero">
                <HeroMedallion
                  testId="result-hero"
                  hero={viewer.hero}
                  label={t('Your hero')}
                  isEnemy={false}
                  secretCount={0}
                  targetable={false}
                  targeted={false}
                />
              </div>
              <h2 data-testid="post-match-banner" className="pkst-result__banner">
                {match.ended.winner === match.yourPlayerId
                  ? t('Victory!')
                  : match.ended.winner === null
                    ? t('Draw Match')
                    : t('Defeat')}
              </h2>
              <div className="pointer-events-none absolute -right-[118px] bottom-[8px] z-20">
                <PartnerResultSpotlight
                  dexId={yourPartner.dexId}
                  shiny={yourPartner.shiny}
                  mood={match.ended.winner === match.yourPlayerId ? 'victory' : 'defeat'}
                  caption={
                    match.ended.winner === match.yourPlayerId
                      ? t('We did it!')
                      : t('Next time!')
                  }
                  size={104}
                />
              </div>
            </div>

            {!showInlineTowerDraft && (
              <p className="text-[18px] font-semibold text-[#f3dcae] first-letter:uppercase">{t('{0} · {1} turns played on {2}', t(match.ended.reason === 'normal' ? 'normal##reason' : match.ended.reason).replace(/_/g, ' '), match.ended.turnsPlayed, boardTheme.name)}</p>
            )}

            {match.ended.reward && (
              <div
                data-testid="post-match-reward-summary"
                className={`pk-wood flex flex-col gap-1.5 px-5 py-2.5 ${
                  showInlineTowerDraft ? 'w-[880px]' : 'w-[560px]'
                }`}
              >
                <div className="flex flex-wrap items-center justify-center gap-3">
                  <span className="pk-coin !h-8 !w-8" aria-hidden="true" />
                  <span data-testid="post-match-gold-earned" className="pk-gold-text text-[26px] leading-none">
                    +{match.ended.reward.gold_earned} G
                  </span>
                  {(match.ended.reward.dust_earned ?? 0) > 0 && (
                    <span className="inline-flex items-center gap-1 font-[family-name:var(--pk-display)] text-[22px] text-[#9edfff]">
                      <span className="pk-dust !h-5 !w-5" aria-hidden="true" />
                      +{match.ended.reward.dust_earned}
                    </span>
                  )}
                  <span className="text-[16px] font-semibold text-[#e3c795]">
                    {t('Balance')}{' '}
                    <span data-testid="post-match-gold-balance">{match.ended.reward.new_gold_balance} G</span>
                  </span>
                </div>

                {match.ended.metaOutcome?.kind === 'league' && match.ended.metaOutcome.won && (
                  <div data-testid="post-match-league-outcome" className="pk-paper flex flex-col gap-1 px-3 py-2 text-center text-[15px] font-bold">
                    <span>
                      {match.ended.metaOutcome.hall_of_fame_inducted
                        ? t('Inducted into the Pokemon League Hall of Fame!')
                        : match.ended.metaOutcome.badge_earned
                          ? t('Gym Badge Earned! +{0} Free Class Pack!', match.ended.metaOutcome.class_packs_awarded)
                          : t('League Boss Defeated!')}
                    </span>
                    {match.ended.metaOutcome.elite_unlocked_now && (
                      <span className="text-[#8a5108]">{t('Elite League Unlocked!')}</span>
                    )}
                  </div>
                )}

                {match.ended.metaOutcome?.kind === 'tower' && (
                  <div data-testid="post-match-tower-outcome" className="pk-paper flex flex-col gap-1 px-3 py-1.5 text-center text-[14px] font-bold">
                    {match.ended.metaOutcome.won ? (
                      <>
                        <span>
                          {match.ended.metaOutcome.reached_standard_victory
                            ? t('Floor 7 Conquered! Claim Victory or enter Endless Mode (F8+) right here!')
                            : t('Floor {0} Cleared! Draft below and jump straight to Floor {1}.', match.ended.metaOutcome.floor, match.ended.metaOutcome.floor + 1)}
                        </span>
                        {(match.ended.metaOutcome.candy_awarded?.length ?? 0) > 0 && (
                          <span className="text-[#6d3d0c]">
                            {t(
                              'Starter Candy Earned: +{0} each ({1} Pokémon)',
                              match.ended.metaOutcome.candy_awarded![0].amount,
                              match.ended.metaOutcome.candy_awarded!.length,
                            )}
                          </span>
                        )}
                        {(match.ended.metaOutcome.ribbon_class_packs_awarded ?? 0) > 0 && (
                          <span className="text-[#2c7018]">
                            {t(
                              'New Tower Ribbons! +{0} Free Class Pack Tickets (+{1}G · +{2} Dust)',
                              match.ended.metaOutcome.ribbon_class_packs_awarded ?? 0,
                              match.ended.metaOutcome.ribbon_bonus_gold ?? 0,
                              match.ended.metaOutcome.ribbon_bonus_dust ?? 0,
                            )}
                          </span>
                        )}
                        {match.ended.metaOutcome.bonus_reroll_granted && (
                          <span className="text-[#8a5108]">
                            {t('Shiny Luck Bonus: +1 Free Draft Reroll!')}
                          </span>
                        )}
                      </>
                    ) : (
                      <span>
                        {t('Battle Tower run ended — Bonus +{0}G · +{1} Dust!', match.ended.metaOutcome.run_bonus_gold, match.ended.metaOutcome.run_bonus_dust)}
                      </span>
                    )}
                    {(match.ended.metaOutcome.caught_pokemon?.length ?? 0) > 0 && (
                      <div
                        data-testid="post-match-caught-pokemon"
                        className="mt-0.5 flex flex-wrap items-center justify-center gap-1.5 text-[13px] text-[#2c7018]"
                      >
                        {match.ended.metaOutcome.caught_pokemon!.map((c, idx) => (
                          <span
                            key={`${c.card_id}-${idx}`}
                            className="inline-flex items-center gap-1 rounded bg-[#1d4515]/15 px-2 py-0.5"
                          >
                            {c.shiny && <GameIcon name="star" className="h-3.5 w-3.5 text-[#a16c08]" />}
                            {t(
                              'Caught {0}{1} (+{2} Candy)',
                              getCatalogCard(c.card_id)?.name ?? c.name,
                              c.added_to_collection ? ` · ${t('Saved to Collection')}` : '',
                              c.candy_awarded,
                            )}
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                )}

                {match.ended.metaOutcome?.kind === 'ranked' && (
                  <div data-testid="post-match-ranked-outcome" className="pk-paper flex flex-col gap-1 px-3 py-2 text-center text-[15px] font-bold">
                    <span>
                      {t(match.ended.metaOutcome.tier.name)} · {match.ended.metaOutcome.new_rp} RP (
                      {match.ended.metaOutcome.rp_delta >= 0
                        ? `+${match.ended.metaOutcome.rp_delta}`
                        : match.ended.metaOutcome.rp_delta}
                      )
                    </span>
                    {match.ended.metaOutcome.promoted_tier && (
                      <span className="text-[#2c7018]">
                        {t('Promoted to {0}! (+{1}G · +{2} Dust)', t(match.ended.metaOutcome.promoted_tier.name), match.ended.metaOutcome.promotion_gold, match.ended.metaOutcome.promotion_dust)}
                      </span>
                    )}
                  </div>
                )}

                {match.ended.metaOutcome?.kind === 'arena' && (
                  <div data-testid="post-match-arena-outcome" className="pk-paper flex flex-col gap-1 px-3 py-2 text-center text-[15px] font-bold">
                    <span>
                      {t('Draft Arena Record: {0}W - {1}L', match.ended.metaOutcome.wins, match.ended.metaOutcome.losses)}
                    </span>
                    {match.ended.metaOutcome.run_finished && (
                      <span className="text-[#2c7018]">
                        {t(
                          'Arena Run Complete! Bonus +{0}G · +{1} Dust',
                          match.ended.metaOutcome.bonus_gold,
                          match.ended.metaOutcome.bonus_dust,
                        )}
                        {match.ended.metaOutcome.class_packs_awarded > 0
                          ? ` · ${t('+{0} Class Pack', match.ended.metaOutcome.class_packs_awarded)}`
                          : ''}
                      </span>
                    )}
                  </div>
                )}

                {!showInlineTowerDraft && match.ended.reward.quest_updates.length > 0 && (
                  <ul className="flex flex-col gap-1">
                    {match.ended.reward.quest_updates.map((q) => (
                      <li key={q.id} className="pk-socket flex items-center justify-between gap-3 px-3 py-1 text-[16px] font-semibold">
                        <span className="truncate">{serverText(q.description)}</span>
                        <span className="flex shrink-0 items-center gap-1 font-[family-name:var(--pk-display)] text-[#ffdd72]">
                          {q.progress}/{q.target_count}
                          {q.completed && <GameIcon name="check" className="h-4 w-4 text-[#8ff06a]" />}
                        </span>
                      </li>
                    ))}
                  </ul>
                )}

                {!showInlineTowerDraft &&
                  ((match.ended.reward.newly_completed_weekly?.length ?? 0) > 0 ||
                    (match.ended.reward.newly_completed_story?.length ?? 0) > 0 ||
                    (match.ended.reward.newly_unlocked_achievements?.length ?? 0) > 0) && (
                  <div data-testid="post-match-quest-milestones" className="pk-paper flex flex-col gap-1 px-3 py-2 text-[14px] font-bold">
                    {match.ended.reward.newly_completed_weekly?.map((wq) => (
                      <span key={`w-${wq.id}`} className="flex items-center justify-between gap-2 text-[#5e3107]">
                        <span className="inline-flex items-center gap-1.5">
                          <GameIcon name="chest" className="h-4 w-4 text-[#8a5108]" />
                          {t('Weekly Completed')}: {serverText(wq.description)}
                        </span>
                        <span className="shrink-0 text-[#2c7018]">+{wq.reward_gold}G</span>
                      </span>
                    ))}
                    {match.ended.reward.newly_completed_story?.map((st) => (
                      <span key={`s-${st.id}`} className="flex items-center justify-between gap-2 text-[#5e3107]">
                        <span className="inline-flex items-center gap-1.5">
                          <GameIcon name="compass" className="h-4 w-4 text-[#8a5108]" />
                          {t('Journey Completed')}: {t(st.title)}
                        </span>
                        <span className="shrink-0 text-[#2c7018]">+{st.reward_gold}G</span>
                      </span>
                    ))}
                    {match.ended.reward.newly_unlocked_achievements?.slice(0, 2).map((ach) => (
                      <span key={`a-${ach.id}`} className="flex items-center justify-between gap-2 text-[#5e3107]">
                        <span className="inline-flex items-center gap-1.5">
                          <GameIcon name="trophy" className="h-4 w-4 text-[#8a5108]" />
                          {t('Achievement Unlocked')}: {serverText(ach.title)}
                        </span>
                        <span className="shrink-0 text-[#2c7018]">+{ach.points} {t('pts')}</span>
                      </span>
                    ))}
                  </div>
                )}
              </div>
            )}

            {/* Zero-Friction In-Match Battle Tower Floor 7 Endless Choice */}
            {showInlineEndlessChoice && (
              <div
                data-testid="match-tower-endless-choice"
                className="pk-wood flex w-[620px] flex-col items-center gap-2.5 px-5 py-3 text-center"
              >
                <p className="text-[15px] font-semibold text-[#ffe8b3]">
                  {t('Standard Tower Conquered! Enter Endless Mode (F8+) for infinite scaling or claim your Victory rewards now.')}
                </p>
                {inMatchTowerError && (
                  <p className="text-[13px] font-bold text-[#ff9d8c]">{inMatchTowerError}</p>
                )}
                <div className="flex flex-wrap items-center justify-center gap-3">
                  <button
                    type="button"
                    data-testid="match-tower-enter-endless-button"
                    disabled={inMatchTowerBusy || !auth.sessionToken}
                    onClick={() => void handleInMatchEnterEndless()}
                    className="pk-btn min-w-[210px] text-[17px]"
                  >
                    {inMatchTowerBusy ? t('Loading...') : t('Enter Endless Mode (F8+)')}
                  </button>
                  <button
                    type="button"
                    data-testid="match-tower-claim-victory-button"
                    disabled={inMatchTowerBusy || !auth.sessionToken}
                    onClick={() => void handleInMatchClaimVictory()}
                    className="pk-btn pk-btn--stone min-w-[210px] text-[17px]"
                  >
                    {t('Claim Victory & Finish')}
                  </button>
                </div>
              </div>
            )}

            {/* Zero-Friction In-Match Battle Tower Draft + 1-Click Next Floor */}
            {showInlineTowerDraft && inMatchTowerDraft && (
              <div
                data-testid="match-tower-inline-draft"
                className="pk-wood pk-scroll flex max-h-[345px] w-[880px] flex-col gap-2 overflow-y-auto px-4 py-2.5"
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="pk-title text-[18px]">
                      {t('Floor {0} Cleared — Draft Your Rewards', inMatchTowerDraft.cleared_floor)}
                    </span>
                    {inMatchTowerRun && (
                      <span className="inline-flex items-center gap-1 rounded bg-[#2b1a0d] px-2 py-0.5 font-[family-name:var(--pk-display)] text-[12px] text-[#ffdd72] shadow-[0_0_0_1px_#8c6623]">
                        <GameIcon name="star" className="h-3 w-3" />
                        {t('Luck: {0}', inMatchTowerRun.luck_tier ?? 'D')}
                      </span>
                    )}
                    {inlineDeck.length > 0 && (
                      <span className="text-[13px] font-semibold text-[#dcc299]">
                        {t('Deck: {0} cards', inlineDeck.length)}
                      </span>
                    )}
                  </div>
                  {auth.sessionToken && (
                    <button
                      type="button"
                      data-testid="match-tower-reroll-button"
                      disabled={inMatchTowerBusy || inlineRerolls <= 0}
                      onClick={() => void handleInMatchTowerReroll()}
                      className="pk-btn pk-btn--stone pk-btn--small !min-h-7 text-[12px] disabled:opacity-45"
                    >
                      {t('Reroll ({0})', inlineRerolls)}
                    </button>
                  )}
                </div>

                {inMatchTowerError && (
                  <p className="text-[13px] font-bold text-[#ff9d8c]">{inMatchTowerError}</p>
                )}

                {/* 3 Card Buckets */}
                <div className="grid grid-cols-3 gap-2">
                  {inMatchTowerDraft.card_buckets.map((bucket, idx) => {
                    const tierStyle =
                      BUCKET_TIER_STYLE[bucket.tier ?? 'poke'] ?? BUCKET_TIER_STYLE.poke;
                    const ballIcon = assetManifest.items[tierStyle.itemKey]?.iconUrl;
                    const shinyCard =
                      typeof bucket.shiny_slot === 'number'
                        ? bucket.cards[bucket.shiny_slot]
                        : null;
                    return (
                      <button
                        key={`${bucket.title}-${idx}`}
                        type="button"
                        data-testid={`match-tower-bucket-${idx}`}
                        aria-pressed={inMatchBucket === idx}
                        onClick={() => {
                          audio.playUiSelect();
                          setInMatchBucket(idx);
                        }}
                        className={`pk-note flex flex-col gap-1.5 border-2 px-2.5 py-2 text-left transition-all ${tierStyle.ring} ${
                          inMatchBucket === idx
                            ? 'ring-2 ring-[#f2c14e]'
                            : 'opacity-85 hover:opacity-100'
                        }`}
                      >
                        <div className="flex flex-wrap items-center justify-between gap-1">
                          <span
                            className={`inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[10px] font-bold ${tierStyle.badge}`}
                          >
                            {ballIcon && (
                              <img src={ballIcon} alt="" className="h-3.5 w-3.5 object-contain" />
                            )}
                            {t(tierStyle.label)}
                          </span>
                          {bucket.upgraded_by_luck && (
                            <span className="inline-flex items-center gap-0.5 text-[10px] font-bold text-[#ffdd72]">
                              <GameIcon name="star" className="h-3 w-3" />
                              {t('Luck Upgrade!')}
                            </span>
                          )}
                        </div>
                        <span className="font-[family-name:var(--pk-display)] text-[14px] text-[#fff1cf]">
                          {t(bucket.title)}
                        </span>
                        <CardRowList cardIds={bucket.cards} />
                        {shinyCard && (
                          <span className="inline-flex items-center gap-1 text-[11px] font-bold text-[#ffdd72]">
                            <GameIcon name="star" className="h-3 w-3" />
                            {t(
                              'Includes Shiny +1/+1: {0}',
                              getCatalogCard(shinyCard)?.name ?? shinyCard,
                            )}
                          </span>
                        )}
                      </button>
                    );
                  })}
                </div>

                {/* Held-Item Relic Choices */}
                {inlineHasRelics && (
                  <div className="flex flex-col gap-1">
                    <div className="flex items-center gap-2">
                      <span className="pk-title text-[14px]">{t('2. Choose a Held-Item Relic')}</span>
                      {inMatchTowerDraft.relic_upgraded_by_luck && (
                        <span className="inline-flex items-center gap-0.5 rounded bg-[#4a320b] px-1.5 py-0.5 text-[11px] font-bold text-[#ffdd72]">
                          <GameIcon name="star" className="h-3 w-3" />
                          {t('Luck Upgrade!')}
                        </span>
                      )}
                    </div>
                    <div className="grid grid-cols-3 gap-2">
                      {inMatchTowerDraft.relic_choices.map((relic, idx) => {
                        const itemIcon = assetManifest.items[relic.item_key]?.iconUrl;
                        const tierStyle =
                          BUCKET_TIER_STYLE[relic.tier ?? 'great'] ?? BUCKET_TIER_STYLE.great;
                        const tierBallIcon = assetManifest.items[tierStyle.itemKey]?.iconUrl;
                        return (
                          <button
                            key={relic.id}
                            type="button"
                            data-testid={`match-tower-relic-${idx}`}
                            aria-pressed={inMatchRelic === idx}
                            onClick={() => {
                              audio.playUiSelect();
                              setInMatchRelic(idx);
                            }}
                            className={`pk-note flex flex-col gap-1 border-2 px-2.5 py-1.5 text-left transition-all ${tierStyle.ring} ${
                              inMatchRelic === idx
                                ? 'ring-2 ring-[#f2c14e]'
                                : 'opacity-85 hover:opacity-100'
                            }`}
                          >
                            <span
                              className={`inline-flex w-fit items-center gap-1 rounded px-1.5 py-0.5 text-[10px] font-bold ${tierStyle.badge}`}
                            >
                              {tierBallIcon && (
                                <img
                                  src={tierBallIcon}
                                  alt=""
                                  className="h-3 w-3 object-contain"
                                />
                              )}
                              {t(tierStyle.label)}
                            </span>
                            <div className="flex items-start gap-2">
                              {itemIcon && (
                                <img
                                  src={itemIcon}
                                  alt=""
                                  className="h-7 w-7 shrink-0 object-contain"
                                />
                              )}
                              <div className="min-w-0">
                                <div className="font-[family-name:var(--pk-display)] text-[14px] text-[#fff1cf]">
                                  {t(relic.name)}
                                </div>
                                <p className="text-[11px] font-semibold leading-snug text-[#dcc299]">
                                  {t(relic.description)}
                                </p>
                              </div>
                            </div>
                          </button>
                        );
                      })}
                    </div>
                  </div>
                )}

                {/* Compact Optional Campfire Node */}
                {inlineDeck.length > 0 && (
                  <div className="pk-socket flex flex-col gap-1.5 px-2.5 py-1.5">
                    <div className="flex flex-wrap items-center justify-between gap-1.5">
                      <span className="pk-title text-[13px]">{t('Campfire Node (Optional)')}</span>
                      <div className="flex flex-wrap gap-1">
                        <button
                          type="button"
                          aria-pressed={inMatchCampAction === 'none'}
                          onClick={() => setInMatchCampAction('none')}
                          className="pk-tab !min-h-6 !px-2 !py-0 text-[11px]"
                        >
                          {t('Skip')}
                        </button>
                        <button
                          type="button"
                          aria-pressed={inMatchCampAction === 'trim'}
                          disabled={!inlineCanTrim}
                          onClick={() => setInMatchCampAction('trim')}
                          className="pk-tab !min-h-6 !px-2 !py-0 text-[11px] disabled:opacity-45"
                        >
                          {t('Trim 1 Card')}
                        </button>
                        <button
                          type="button"
                          aria-pressed={inMatchCampAction === 'forge'}
                          disabled={!inlineCanForge}
                          onClick={() => {
                            setInMatchCampAction('forge');
                            const firstNonShiny = inlineDeck.findIndex(
                              (_, i) => !inlineShinySet.has(i),
                            );
                            if (firstNonShiny >= 0) setInMatchCampCardIndex(firstNonShiny);
                          }}
                          className="pk-tab !min-h-6 !px-2 !py-0 text-[11px] disabled:opacity-45"
                        >
                          {t('Shiny Forge (+1/+1)')}
                        </button>
                      </div>
                    </div>
                    {inMatchCampAction !== 'none' && (
                      <div className="flex flex-wrap gap-1">
                        {inlineDeck.map((cid, idx) => {
                          const card = getCatalogCard(cid);
                          const isShiny = inlineShinySet.has(idx);
                          const disabled = inMatchCampAction === 'forge' && isShiny;
                          const selected = inlineSafeCampIdx === idx && !disabled;
                          return (
                            <button
                              key={`${cid}-${idx}`}
                              type="button"
                              disabled={disabled}
                              aria-pressed={selected}
                              onClick={() => setInMatchCampCardIndex(idx)}
                              className={`pk-chip !py-0.5 text-[11px] ${
                                selected
                                  ? 'pk-chip--on'
                                  : isShiny
                                    ? '!text-[#ffe899]'
                                    : ''
                              } disabled:opacity-45`}
                            >
                              {isShiny ? '[★] ' : ''}
                              {card?.name ?? cid}
                            </button>
                          );
                        })}
                      </div>
                    )}
                  </div>
                )}
              </div>
            )}

            <div className="flex flex-wrap items-center justify-center gap-3">
              {showInlineTowerDraft && endedTowerOutcome && auth.sessionToken && (
                <button
                  type="button"
                  data-testid="match-tower-next-floor-button"
                  disabled={inMatchTowerBusy || inlineForgeBlocked}
                  onClick={() => void handleInMatchConfirmNextFloor()}
                  className="pk-btn min-w-[260px] text-[19px]"
                >
                  {inMatchTowerBusy
                    ? t('Starting next floor...')
                    : t('Confirm & Battle Floor {0}', endedTowerOutcome.floor + 1)}
                </button>
              )}
              {onOpenQuests &&
                ((match.ended.reward?.claimable_quests_count ?? 0) > 0 ||
                  (match.ended.reward?.newly_completed_weekly?.length ?? 0) > 0 ||
                  (match.ended.reward?.newly_completed_story?.length ?? 0) > 0) && (
                  <button
                    type="button"
                    data-testid="post-match-open-quests"
                    onClick={() => {
                      audio.playUiSelect();
                      client.clearEndedMatch();
                      void hydrateSession();
                      const targetTab: QuestSubTab =
                        (match.ended?.reward?.newly_completed_story?.length ?? 0) > 0
                          ? 'story'
                          : (match.ended?.reward?.newly_completed_weekly?.length ?? 0) > 0
                            ? 'weekly'
                            : 'achievements';
                      onOpenQuests(targetTab);
                    }}
                    className="pk-btn pk-btn--stone min-w-[200px] text-[18px]"
                  >
                    <GameIcon name="scroll" className="h-4 w-4" />
                    <span>{t('Claim in Quests')}</span>
                  </button>
                )}
              <button
                type="button"
                data-testid="post-match-return-lobby"
                onClick={handleReturnToLobby}
                className={
                  showInlineTowerDraft
                    ? 'pk-btn pk-btn--stone min-w-[180px] text-[17px]'
                    : 'pk-btn min-w-[240px] text-[20px]'
                }
              >{t('Return to Lobby')}</button>
            </div>
          </div>
          );
        })()}
      </div>

      {/* Curved SVG Targeting Arrow */}
      {dragState?.mode === 'play' && dragState.card && validTargets.length === 0 && dragEvolveBase === undefined && (
        <DraggedCard
          card={dragState.card}
          at={dragState.target}
          scale={scale}
          rotated={rotated}
          spellDamageBonus={viewerSpellDamage}
        />
      )}
      {placing && !dragState && (
        <DraggedCard
          cardRef={placingRef}
          card={placing.card}
          at={placing.at}
          scale={scale}
          rotated={rotated}
          spellDamageBonus={viewerSpellDamage}
        />
      )}
      {targetingArrow && (
        <TargetingArrow
          origin={targetingArrow.origin}
          target={targetingArrow.target}
          mode={targetingArrow.mode}
          typeBurstActive={targetingArrow.typeBurstActive}
          locked={targetingArrow.locked}
          damagePreview={hoveredDamagePreview}
        />
      )}
    </div>
  );
};
