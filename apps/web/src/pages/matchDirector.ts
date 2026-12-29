import { getAssetsByDexId, getTokenById, moveArtwork, type PokemonType } from '../assets/manifest';
import type { MatchAudioEngine } from '../audio/matchAudio';
import {
  abilityPulse,
  celebrate,
  death,
  evolve,
  evolveCharge,
  heal,
  heroExplosion,
  impact,
  legendaryEntrance,
  projectile,
  shieldBreak,
  slash,
  spellPowerCast,
  spellPowerImpact,
  spellPowerLink,
  spellPowerPulse,
  spellPowerSummon,
  statusPulse,
  summon,
  superEffective,
  type FxPoint,
} from '../fx/effects';
import {
  computeTotalSpellDamage,
  isSpellDamageBoostedCard,
} from '../components/spellDamage';
import type { FxEngine } from '../fx/fxEngine';
import { getCatalogCard, type CatalogCard } from '../state/collectionApi';
import type { ActiveMatchState, GameEvent, PlayerId, TargetRef } from '../state/matchClient';
import type { MatchDirector } from './useMatchPlayback';
import { t } from '../i18n';

export interface MatchSceneRefs {
  fx: () => FxEngine | null;
  /** Unscaled 1280x720 table. */
  stage: () => HTMLElement | null;
  /** Empty element on the table that short-lived nodes are added to. */
  layer: () => HTMLElement | null;
  minion: (entityId: number) => HTMLElement | null;
  hero: (player: PlayerId) => HTMLElement | null;
  partner?: (player: PlayerId) => HTMLElement | null;
  onPartnerReact?: (player: PlayerId, kind: 'cheer' | 'flinch') => void;
  handCard: (entityId: number) => HTMLElement | null;
  /** The card just dropped on the table, still waiting for the server. */
  placedCard: () => HTMLElement | null;
  /** Shows a card the opponent has just played (or a triggered secret), with active Spell Damage bonus. */
  reveal: (cardId: string, spellDamageBonus?: number) => void;
  /** Sound for a Legendary minion's entrance. */
  fanfare: () => void;
  /** Audio engine for animation-synced combat & board SFX. */
  audio?: () => MatchAudioEngine | null;
}

interface DamageEvent {
  source: TargetRef | null;
  target: TargetRef;
  amount: number;
  effectiveness?: string | null;
}

const PLAYER_DECK: FxPoint = { x: 1086, y: 464 };
const ENEMY_DECK: FxPoint = { x: 1086, y: 250 };
const HAND_SCALE = 0.74;
const LUNGE_MS = 300;
const FLIGHT_MS = 380;
const REVEAL_MS = 620;
const LEGEND_MS = 1500;
const EVOLVE_MORPH_MS = 560;
const LAND_MS = 640;
/** Share of LAND_MS at which a minion hits the table. */
const LAND_HIT = 0.82;
const REVEALED_CARD: FxPoint = { x: 130, y: 330 };
export const MULLIGAN_DEAL_MS = 1700;

function pick<T>(events: readonly GameEvent[], name: string): T[] {
  return events.filter((ev) => name in ev).map((ev) => (ev as Record<string, unknown>)[name] as T);
}

function playersOf(match: ActiveMatchState) {
  return match.state.players;
}

function spellDamageSourcesOf(match: ActiveMatchState, playerId: PlayerId) {
  const player = playersOf(match).find((p) => p.id === playerId);
  if (!player) return { total: 0, minions: [] as Array<{ entity_id: number; spell_damage: number }> };
  const minions = player.board
    .filter((m) => !m.silenced && (m.spell_damage ?? 0) > 0)
    .map((m) => ({ entity_id: m.entity_id, spell_damage: m.spell_damage }));
  return { total: computeTotalSpellDamage(player), minions };
}

function minionSpellDamageOf(match: ActiveMatchState, entityId: number): number {
  for (const player of playersOf(match)) {
    const minion = player.board.find((m) => m.entity_id === entityId);
    if (minion) return minion.silenced ? 0 : Math.max(0, minion.spell_damage ?? 0);
  }
  return 0;
}

function typeOf(match: ActiveMatchState, ref: TargetRef | null): PokemonType | null {
  if (!ref) return null;
  for (const player of playersOf(match)) {
    if ('Hero' in ref) {
      if (player.id === ref.Hero) return player.hero.primary_type;
    } else {
      const minion = player.board.find((m) => m.entity_id === ref.Minion);
      if (minion) return minion.pokemon_type;
    }
  }
  return null;
}

/** Turns server events into movement and effects on the table. */
export class TableDirector implements MatchDirector {
  private timers = new Set<number>();
  /** Where the card being played leaves from. */
  private entry: FxPoint | null = null;
  private spots = new Map<number, FxPoint>();
  private ghosts = new Map<number, HTMLElement>();
  private handledAudioEvents = new WeakSet<readonly GameEvent[]>();
  private morphAudioEntityId: number | null = null;
  private activeMorphEl: HTMLElement | null = null;
  private pendingMorphTimer: number | null = null;
  private heroAnimations: Animation[] = [];

  constructor(private readonly refs: MatchSceneRefs) {}

  wasAudioHandled(events: readonly GameEvent[]): boolean {
    return this.handledAudioEvents.has(events);
  }

  private pulsePartner(player: PlayerId, kind: 'cheer' | 'flinch', type: PokemonType): void {
    this.refs.onPartnerReact?.(player, kind);
    const el = this.refs.partner?.(player);
    const fx = this.refs.fx();
    if (kind === 'cheer' && el && fx) {
      abilityPulse(fx, this.spot(el), type);
    }
  }

  private sound(): MatchAudioEngine | null {
    return this.refs.audio?.() ?? null;
  }

  before = (prev: ActiveMatchState, next: ActiveMatchState): number => {
    this.clearEvolveMorph();
    this.capture(prev);

    if (next.ended && !prev.ended) {
      const winner = next.ended.winner;
      if (winner === null) return 0;
      const loser = playersOf(prev).find((p) => p.id !== winner);
      const el = loser && this.refs.hero(loser.id);
      const fx = this.refs.fx();
      if (!loser || !el) return 0;
      const at = this.spot(el);
      if (fx) heroExplosion(fx, at, loser.hero.primary_type);
      this.sound()?.playHeroExplosion();
      const anim = el.animate(
        [
          { transform: 'none', filter: 'none' },
          { transform: 'translate(-6px, 3px) rotate(-3deg)', offset: 0.12 },
          { transform: 'translate(7px, -4px) rotate(3deg)', offset: 0.24 },
          { transform: 'translate(-8px, -3px) rotate(-4deg)', filter: 'brightness(1.8)', offset: 0.36 },
          { transform: 'scale(1.18)', filter: 'brightness(4)', opacity: 1, offset: 0.46 },
          { transform: 'scale(1.5)', filter: 'brightness(5)', opacity: 0, offset: 0.52 },
          { transform: 'scale(1.5)', opacity: 0 },
        ],
        { duration: 1350, fill: 'forwards' },
      );
      if (anim) this.heroAnimations.push(anim);
      this.later(620, () => this.shake(16, 620));
      return 1450;
    }

    const events = this.freshEvents(prev, next);
    if (events.length === 0) return 0;

    for (const { entity_id } of pick<{ entity_id: number }>(events, 'MinionDied')) {
      const node = this.refs.minion(entity_id);
      if (node) this.ghosts.set(entity_id, node.cloneNode(true) as HTMLElement);
    }

    const attack = pick<{ attacker: TargetRef; defender: TargetRef }>(events, 'AttackDeclared')[0];
    const secret = pick<{ owner?: PlayerId; card_id: string }>(events, 'SecretTriggered')[0];
    const wasCountered = pick<{ card_id: string }>(events, 'SpellCountered').length > 0;
    const allDamageHits = pick<DamageEvent>(events, 'DamageDealt').filter(
      (d) => d.amount > 0 || d.effectiveness,
    );
    const poppedShieldTargets: Array<{ target: TargetRef }> = pick<{ entity_id: number }>(
      events,
      'DivineShieldPopped',
    ).map(({ entity_id }) => ({ target: { Minion: entity_id } }));
    const secretCardMeta = secret ? getCatalogCard(secret.card_id) : undefined;
    const secretSpellBonus =
      secret?.owner && secretCardMeta && isSpellDamageBoostedCard(secretCardMeta)
        ? spellDamageSourcesOf(prev, secret.owner).total
        : 0;
    const triggerSecretSpellResonance = (waitMs: number) => {
      if (!secret?.owner || secretSpellBonus <= 0) return;
      const secretHasDamage =
        allDamageHits.some(
          (d) => d.source && 'Hero' in d.source && d.source.Hero === secret.owner,
        ) || poppedShieldTargets.length > 0;
      if (!secretHasDamage) return;
      const sd = spellDamageSourcesOf(prev, secret.owner);
      const ownerEl = this.refs.hero(secret.owner);
      const origin = ownerEl ? this.spot(ownerEl) : null;
      const secretType =
        secretCardMeta?.pokemonType ??
        playersOf(prev).find((p) => p.id === secret.owner)?.hero.primary_type ??
        'Normal';
      this.later(waitMs, () => {
        const fx = this.refs.fx();
        if (!fx) return;
        this.pulseSpellDamageMinions(fx, sd.minions, origin);
        if (origin) spellPowerCast(fx, origin, secretType, sd.total);
      });
    };

    if (attack) {
      if (secret) {
        this.refs.reveal(secret.card_id, secretSpellBonus);
        this.sound()?.playSecretTrigger();
        triggerSecretSpellResonance(120);
        this.later(REVEAL_MS, () => {
          this.sound()?.playAttackLunge();
          this.lunge(attack.attacker, attack.defender);
        });
        return REVEAL_MS + LUNGE_MS;
      }
      this.sound()?.playAttackLunge();
      return this.lunge(attack.attacker, attack.defender);
    }

    const played = pick<{ player: PlayerId; card_id: string }>(events, 'CardPlayed')[0];
    const evolved = pick<{
      player?: PlayerId;
      entity_id: number;
      from_card_id: string;
      card_id: string;
    }>(events, 'MinionEvolved')[0];
    const power = pick<{ player: PlayerId }>(events, 'HeroPowerUsed')[0];
    this.entry = played ? this.entryPoint(prev, played.player, played.card_id) : null;
    this.morphAudioEntityId = null;
    let hold = 0;
    const entering = played ? getCatalogCard(played.card_id) : undefined;
    if (!evolved && entering?.kind === 'Minion' && entering.rarity === 'Legendary') {
      if (played) this.pulsePartner(played.player, 'cheer', entering.pokemonType);
      return this.announceLegendary(entering);
    }
    if (played && played.player !== prev.yourPlayerId) {
      const revealBonus =
        entering && isSpellDamageBoostedCard(entering)
          ? spellDamageSourcesOf(prev, played.player).total
          : 0;
      this.refs.reveal(played.card_id, revealBonus);
      this.sound()?.playCardFlip();
      hold = REVEAL_MS;
    } else if (played && !evolved && (!entering || entering.kind === 'Minion')) {
      this.sound()?.playCardPlay();
    }
    if (secret) {
      this.refs.reveal(secret.card_id, secretSpellBonus);
      this.sound()?.playSecretTrigger();
      triggerSecretSpellResonance(120);
      hold = REVEAL_MS;
    }

    const card = played ? getCatalogCard(played.card_id) : undefined;
    const caster = played?.player ?? power?.player;
    if (caster && (power || (card && card.kind !== 'Minion'))) {
      const casterEl = this.refs.hero(caster);
      const casterType = playersOf(prev).find((p) => p.id === caster)?.hero.primary_type ?? 'Normal';
      const type = card?.pokemonType ?? casterType;
      if (casterEl) {
        const origin = this.spot(casterEl);
        const from = power ? { x: origin.x + 128, y: origin.y } : origin;
        const targets: Array<{ target: TargetRef }> = [
          ...allDamageHits,
          ...pick<DamageEvent>(events, 'HealingApplied'),
          ...(!wasCountered ? poppedShieldTargets : []),
        ];
        const isBoostedSpell =
          !power &&
          !wasCountered &&
          Boolean(card && card.kind === 'Spell' && isSpellDamageBoostedCard(card));
        const sd = isBoostedSpell
          ? spellDamageSourcesOf(prev, caster)
          : { total: 0, minions: [] as Array<{ entity_id: number; spell_damage: number }> };
        this.later(hold, () => {
          if (power) {
            this.sound()?.playHeroPower();
          } else {
            this.sound()?.playSpellCast(type, sd.total);
          }
          const fx = this.refs.fx();
          if (!fx) return;
          if (sd.total > 0) {
            this.pulseSpellDamageMinions(fx, sd.minions, from);
            spellPowerCast(fx, from, type, sd.total);
          } else {
            fx.emit({ shape: 'rune', ...from, life: 0.7, size: 90, endSize: 210, spin: 2, color: '#ffe3a0' });
          }
          for (const hit of targets) {
            const to = this.whereIs(hit.target);
            if (to && Math.hypot(to.x - from.x, to.y - from.y) > 40) {
              projectile(fx, from, to, type, FLIGHT_MS / 1000, sd.total > 0);
            }
          }
        });
        hold += targets.length > 0 ? FLIGHT_MS : 200;
      }
    }

    if (evolved) {
      const beforeMinion = playersOf(prev)
        .flatMap((p) => p.board)
        .find((m) => m.entity_id === evolved.entity_id);
      const afterMinion = playersOf(next)
        .flatMap((p) => p.board)
        .find((m) => m.entity_id === evolved.entity_id);
      const evType =
        afterMinion?.pokemon_type ??
        beforeMinion?.pokemon_type ??
        getCatalogCard(evolved.card_id)?.pokemonType ??
        'Normal';
      const runMorph = () => {
        this.pendingMorphTimer = null;
        this.beginEvolveMorph(
          evolved.entity_id,
          evolved.from_card_id,
          evolved.card_id,
          evType,
          beforeMinion?.finish === 'Golden',
          afterMinion?.finish === 'Golden',
        );
      };
      if (hold <= 0) {
        runMorph();
      } else {
        const timer = window.setTimeout(() => {
          this.timers.delete(timer);
          runMorph();
        }, hold);
        this.timers.add(timer);
        this.pendingMorphTimer = timer;
      }
      hold += EVOLVE_MORPH_MS;
    }
    return hold;
  };

  after = (prev: ActiveMatchState, next: ActiveMatchState): number => {
    this.clearEvolveMorph();
    const mulliganed = (match: ActiveMatchState) =>
      playersOf(match).find((p) => p.id === match.yourPlayerId)?.mulligan_done;
    if (!next.ended && mulliganed(next) && !mulliganed(prev)) {
      // The new opening hand is dealt first; the first turn waits for it.
      this.later(MULLIGAN_DEAL_MS, () => this.play(prev, next));
      return MULLIGAN_DEAL_MS + 900;
    }
    return this.play(prev, next);
  };

  private entryPoint(match: ActiveMatchState, player: PlayerId, cardId: string): FxPoint | null {
    if (player !== match.yourPlayerId) return REVEALED_CARD;
    const hand = playersOf(match).find((p) => p.id === player)?.hand ?? [];
    const inHand = hand.find((c) => c.card_id === cardId);
    const el = this.refs.placedCard() ?? (inHand ? this.refs.handCard(inHand.entity_id) : null);
    return el ? this.spot(el) : null;
  }

  private play(prev: ActiveMatchState, next: ActiveMatchState): number {
    if (next.ended && !prev.ended) {
      const fx = this.refs.fx();
      if (fx && next.ended.winner === next.yourPlayerId) this.later(350, () => celebrate(fx));
      return 0;
    }
    this.slideMinions(next);
    this.dealCards(prev, next);

    const events = this.freshEvents(prev, next);
    if (events.length === 0) return 0;
    this.handledAudioEvents.add(events);
    const fx = this.refs.fx();
    const audio = this.sound();
    const attack = pick<{ attacker: TargetRef; defender: TargetRef }>(events, 'AttackDeclared')[0];
    const played = pick<{ player: PlayerId; card_id: string; entity_id: number }>(events, 'CardPlayed')[0];
    const card = played ? getCatalogCard(played.card_id) : undefined;
    const summons = pick<{ entity_id: number; card_id: string }>(events, 'MinionSummoned');
    const battlecry = Boolean(played && card?.kind === 'Minion');
    let rest = 0;

    summons.forEach(({ entity_id, card_id }, i) => {
      this.land(next, entity_id, card_id, i * 130, card_id === played?.card_id && i === 0 ? this.entry : null);
      rest = Math.max(rest, LAND_MS + i * 130);
    });

    const evolved = pick<{
      entity_id: number;
      player?: PlayerId;
      from_card_id: string;
      card_id: string;
    }>(events, 'MinionEvolved')[0];
    if (evolved) {
      this.evolve(prev, next, evolved);
      const evOwner =
        evolved.player ??
        playersOf(next).find((p) => p.board.some((m) => m.entity_id === evolved.entity_id))?.id ??
        next.state.active_player;
      const evType = typeOf(next, { Minion: evolved.entity_id }) ?? 'Normal';
      this.pulsePartner(evOwner, 'cheer', evType);
      rest = Math.max(rest, 980);
    }

    const abilityTriggers = pick<{ entity_id: number }>(events, 'AbilityTriggered');
    abilityTriggers.forEach(({ entity_id }, i) => {
      const el = this.refs.minion(entity_id);
      if (!el) return;
      const wait = rest + i * 110;
      const type = typeOf(next, { Minion: entity_id }) ?? 'Normal';
      el.animate(
        [{ transform: 'none' }, { transform: 'scale(1.14)', filter: 'brightness(1.5)' }, { transform: 'none' }],
        { duration: 380, delay: wait, easing: 'ease-out' },
      );
      this.later(wait, () => {
        if (i === 0) audio?.playAbilityTrigger();
        if (fx) abilityPulse(fx, this.spot(el), type);
      });
      rest = Math.max(rest, wait + 120);
    });

    const guardActivated = pick<{ player: PlayerId }>(events, 'TypeGuardActivated');
    if (guardActivated.length > 0) audio?.playTypeGuardActivate();

    const typeChanged = pick<{ from: string; to: string }>(events, 'TypeChanged');
    if (typeChanged.length > 0) audio?.playTypeChange();

    const inverseRoom = pick<{ player: PlayerId; turns: number }>(events, 'InverseRoomActivated');
    if (inverseRoom.length > 0) audio?.playInverseRoom();

    const statusLabel = (st: string): string => {
      switch (st) {
        case 'Burn':
          return t('BURNED!');
        case 'Toxic':
          return t('TOXIC!');
        case 'Paralyze':
          return t('PARALYZED!');
        case 'Sleep':
          return t('ASLEEP!');
        case 'Confuse':
          return t('CONFUSED!');
        default:
          return t(st);
      }
    };

    for (const s of pick<{ target: TargetRef; status: 'Burn' | 'Toxic' | 'Paralyze' | 'Sleep' | 'Freeze' | 'Confuse' }>(events, 'StatusApplied')) {
      const at = this.whereIs(s.target);
      if (!at) continue;
      if (fx) statusPulse(fx, at, s.status);
      if (s.status !== 'Freeze') {
        this.number({ x: at.x, y: at.y - 34 }, statusLabel(s.status), 'damage');
      }
      rest = Math.max(rest, 360);
    }

    for (const s of pick<{ target: TargetRef; status: 'Burn' | 'Toxic' | 'Paralyze' | 'Sleep' | 'Freeze' | 'Confuse'; damage: number; attack_prevented: boolean }>(events, 'StatusTriggered')) {
      const at = this.whereIs(s.target);
      if (!at) continue;
      if (fx) statusPulse(fx, at, s.status);
      if (s.attack_prevented) {
        this.flinch(s.target);
        this.number({ x: at.x, y: at.y - 36 }, statusLabel(s.status), 'damage');
        rest = Math.max(rest, 480);
      } else {
        rest = Math.max(rest, 360);
      }
    }

    for (const s of pick<{ target: TargetRef; status: 'Burn' | 'Toxic' | 'Paralyze' | 'Sleep' | 'Freeze' | 'Confuse' }>(events, 'StatusCleared')) {
      const at = this.whereIs(s.target);
      if (!at) continue;
      if (s.status === 'Sleep') {
        this.number({ x: at.x, y: at.y - 34 }, t('WOKE UP!'), 'heal');
      } else if (s.status === 'Confuse') {
        this.number({ x: at.x, y: at.y - 34 }, t('SNAPPED OUT!'), 'heal');
      }
    }

    for (const s of pick<{ target: TargetRef; status: string; pokemon_type: string }>(events, 'StatusImmune')) {
      const at = this.whereIs(s.target);
      if (!at) continue;
      audio?.playImmune();
      this.number({ x: at.x, y: at.y - 34 }, t('IMMUNE!'), 'heal');
      rest = Math.max(rest, 360);
    }

    const burst = pick<{ effectiveness: string }>(events, 'TypeBurstActivated')[0];
    const guardTriggered = pick<{ effectiveness: string; burst_canceled?: boolean }>(events, 'TypeGuardTriggered')[0];
    const triggeredSecret = pick<{ owner?: PlayerId; card_id: string }>(events, 'SecretTriggered')[0];
    const spellType = card?.pokemonType ?? null;
    const hits = pick<DamageEvent>(events, 'DamageDealt').filter((d) => d.amount > 0);
    const maxHitAmount = hits.reduce((m, h) => Math.max(m, h.amount), 0);
    const castSpellBonus =
      played && card?.kind === 'Spell' && isSpellDamageBoostedCard(card)
        ? spellDamageSourcesOf(prev, played.player).total
        : 0;
    const secretSpellBonus = triggeredSecret?.owner
      ? spellDamageSourcesOf(prev, triggeredSecret.owner).total
      : 0;
    let playedImpactSound = false;
    if (hits.length === 0 && (burst?.effectiveness === 'Immune' || guardTriggered?.effectiveness === 'Immune')) {
      if (guardTriggered) audio?.playTypeGuardBlock();
      audio?.playImmune();
      playedImpactSound = true;
    } else if (hits.length === 0 && guardTriggered) {
      audio?.playTypeGuardBlock();
      playedImpactSound = true;
    }
    for (const hit of hits) {
      const at = this.whereIs(hit.target);
      if (!at) continue;
      const type = typeOf(prev, hit.source) ?? typeOf(next, hit.source) ?? spellType ?? 'Normal';
      const wait = battlecry ? 360 + FLIGHT_MS : 0;
      const origin = battlecry && played ? this.refs.minion(evolved?.entity_id ?? played.entity_id) : null;
      if (origin && fx) {
        this.later(330, () => projectile(fx, this.spot(origin), at, type, FLIGHT_MS / 1000));
      }
      const isHeroSourcedFrom = (pid: PlayerId) =>
        Boolean(hit.source && 'Hero' in hit.source && hit.source.Hero === pid);
      const hitSpellBonus =
        castSpellBonus > 0 && played && isHeroSourcedFrom(played.player)
          ? castSpellBonus
          : secretSpellBonus > 0 && triggeredSecret?.owner && isHeroSourcedFrom(triggeredSecret.owner)
            ? secretSpellBonus
            : 0;
      const shouldPlayAudio = !playedImpactSound;
      if (shouldPlayAudio) playedImpactSound = true;
      this.later(wait, () => {
        const power = 0.75 + Math.min(1.5, hit.amount * 0.14) + Math.min(0.65, hitSpellBonus * 0.22);
        const isSuper =
          hit.effectiveness === 'SuperEffective' ||
          (burst?.effectiveness === 'SuperEffective' && hit === hits[0]);
        const isResist =
          hit.effectiveness === 'NotVeryEffective' ||
          (burst?.effectiveness === 'NotVeryEffective' && hit === hits[0]);
        if (shouldPlayAudio) {
          if (guardTriggered) audio?.playTypeGuardBlock();
          else if (isSuper) audio?.playSuperEffective();
          else if (isResist) audio?.playNotVeryEffective();
          else audio?.playAttackHit(maxHitAmount);
        }
        if (fx) {
          if (isSuper) {
            superEffective(fx, at, type);
            const src = hit.source;
            const attackerOwner =
              src && 'Hero' in src
                ? src.Hero
                : src && 'Minion' in src
                  ? (playersOf(prev).find((p) => p.board.some((m) => m.entity_id === src.Minion))
                      ?.id ?? prev.state.active_player)
                  : prev.state.active_player;
            this.pulsePartner(attackerOwner, 'cheer', type);
          } else {
            impact(fx, at, type, power);
          }
          if (hitSpellBonus > 0) {
            spellPowerImpact(fx, at, hitSpellBonus);
          }
          if (attack && hit === hits[0]) {
            const from = this.whereIs(attack.attacker) ?? at;
            slash(fx, at, Math.atan2(at.y - from.y, at.x - from.x), type, power);
          }
        }
        if ('Hero' in hit.target && hit.amount >= 3) {
          this.pulsePartner(hit.target.Hero, 'flinch', type);
        }
        this.number(at, `-${hit.amount}`, 'damage');
        this.flinch(hit.target);
        if (hit.amount >= 3) this.shake(Math.min(13, 2 + hit.amount), 320);
      });
      rest = Math.max(rest, wait + 460);
    }

    let playedHealSound = false;
    for (const h of pick<DamageEvent>(events, 'HealingApplied')) {
      const at = this.whereIs(h.target);
      if (!at || h.amount <= 0) continue;
      if (!playedHealSound) {
        audio?.playHeal();
        playedHealSound = true;
      }
      if (fx) heal(fx, at);
      this.number(at, `+${h.amount}`, 'heal');
      rest = Math.max(rest, 420);
    }

    const poppedShields = pick<{ entity_id: number }>(events, 'DivineShieldPopped');
    if (poppedShields.length > 0) audio?.playShieldBreak();
    for (const { entity_id } of poppedShields) {
      const at = this.whereIs({ Minion: entity_id });
      if (at && fx) shieldBreak(fx, at);
      rest = Math.max(rest, 380);
    }

    const fatigues = pick<{ player: PlayerId; amount: number }>(events, 'FatigueDamage');
    const burned = pick<{ card_id: string }>(events, 'CardBurned');
    if (fatigues.length > 0) audio?.playFatigue();
    if (burned.length > 0) audio?.playCardBurn();
    for (const { player, amount } of fatigues) {
      const at = this.whereIs({ Hero: player });
      if (!at) continue;
      if (fx) impact(fx, at, 'Dark', 1.2);
      this.number(at, `-${amount}`, 'damage');
      rest = Math.max(rest, 460);
    }

    const weaponsEquipped = pick<{ player: PlayerId }>(events, 'WeaponEquipped');
    if (weaponsEquipped.length > 0) audio?.playWeaponEquip();
    for (const { player } of weaponsEquipped) {
      const at = this.whereIs({ Hero: player });
      if (at && fx) summon(fx, { x: at.x - 150, y: at.y }, 'Steel', 0.7);
    }

    if (pick<{ entity_id: number }>(events, 'WeaponDestroyed').length > 0) {
      audio?.playWeaponBreak();
    }

    const deaths = pick<{ entity_id: number }>(events, 'MinionDied');
    const deathWait = battlecry ? 360 + FLIGHT_MS + 160 : 190;
    deaths.forEach(({ entity_id }, idx) => {
      this.shatter(prev, entity_id, deathWait, idx === 0);
      rest = Math.max(rest, (battlecry ? 740 : 190) + 330);
    });

    if (pick<{ entity_id: number }>(events, 'DeathrattleTriggered').length > 0) {
      this.later(deathWait + 90, () => audio?.playDeathrattle());
    }

    const turn = pick<{ player: PlayerId }>(events, 'TurnStarted')[0];
    if (turn) {
      if (turn.player === next.yourPlayerId) {
        audio?.playTurnStart();
        this.announceTurn();
      }
      rest = Math.max(rest, 260);
    }
    return rest;
  }

  dispose(): void {
    this.clearEvolveMorph();
    this.morphAudioEntityId = null;
    for (const anim of this.heroAnimations) {
      try {
        anim.cancel();
      } catch {
        // Ignore already-finished animations.
      }
    }
    this.heroAnimations = [];
    for (const timer of this.timers) window.clearTimeout(timer);
    this.timers.clear();
    this.ghosts.clear();
    this.refs.layer()?.replaceChildren();
  }

  private clearEvolveMorph(): void {
    if (this.pendingMorphTimer !== null) {
      window.clearTimeout(this.pendingMorphTimer);
      this.timers.delete(this.pendingMorphTimer);
      this.pendingMorphTimer = null;
    }
    if (this.activeMorphEl) {
      this.activeMorphEl.remove();
      this.activeMorphEl = null;
    }
  }

  /** Screen point to table pixels, whatever the table's scale and rotation. */
  toStage(point: FxPoint): FxPoint {
    const stage = this.refs.stage();
    if (!stage) return point;
    const r = stage.getBoundingClientRect();
    const turned = r.height > r.width;
    return turned
      ? { x: ((point.y - r.top) / r.height) * 1280, y: ((r.right - point.x) / r.width) * 720 }
      : { x: ((point.x - r.left) / r.width) * 1280, y: ((point.y - r.top) / r.height) * 720 };
  }

  private spot(el: Element): FxPoint {
    const r = el.getBoundingClientRect();
    return this.toStage({ x: r.left + r.width / 2, y: r.top + r.height / 2 });
  }

  private freshEvents(prev: ActiveMatchState, next: ActiveMatchState): GameEvent[] {
    return next.lastEvents === prev.lastEvents ? [] : next.lastEvents;
  }

  private later(ms: number, run: () => void): void {
    if (ms <= 0) {
      run();
      return;
    }
    const timer = window.setTimeout(() => {
      this.timers.delete(timer);
      run();
    }, ms);
    this.timers.add(timer);
  }

  private capture(match: ActiveMatchState): void {
    this.spots.clear();
    for (const player of playersOf(match)) {
      for (const minion of player.board) {
        const el = this.refs.minion(minion.entity_id);
        if (el) this.spots.set(minion.entity_id, this.spot(el));
      }
    }
  }

  private element(ref: TargetRef): HTMLElement | null {
    return 'Hero' in ref ? this.refs.hero(ref.Hero) : this.refs.minion(ref.Minion);
  }

  private whereIs(ref: TargetRef): FxPoint | null {
    if ('Minion' in ref) {
      const known = this.spots.get(ref.Minion);
      if (known) return known;
    }
    const el = this.element(ref);
    return el ? this.spot(el) : null;
  }

  private lunge(attacker: TargetRef, defender: TargetRef): number {
    const el = this.element(attacker);
    const from = this.whereIs(attacker);
    const to = this.whereIs(defender);
    if (!el || !from || !to) return 0;
    const dx = to.x - from.x;
    const dy = to.y - from.y;
    const length = Math.max(1, Math.hypot(dx, dy));
    const reach = Math.max(0.35, (length - 78) / length);
    const back = 26 / length;
    const lean = Math.max(-14, Math.min(14, dx * 0.05));
    el.style.zIndex = '40';
    el.style.position = 'relative';
    const row = el.parentElement;
    if (row) row.style.zIndex = '32';
    const run = el.animate(
      [
        { transform: 'none', easing: 'cubic-bezier(0.2, 0.8, 0.3, 1)' },
        { transform: `translate(${-dx * back}px, ${-dy * back}px) scale(1.2) rotate(${-lean * 0.6}deg)`, offset: 0.24, easing: 'cubic-bezier(0.7, 0, 0.95, 0.5)' },
        { transform: `translate(${dx * reach}px, ${dy * reach}px) scale(1.14) rotate(${lean}deg)`, offset: 0.44, easing: 'ease-out' },
        { transform: `translate(${dx * reach * 0.86}px, ${dy * reach * 0.86}px) scale(1.08)`, offset: 0.54, easing: 'cubic-bezier(0.3, 0, 0.2, 1)' },
        { transform: 'none' },
      ],
      { duration: LUNGE_MS / 0.44 },
    );
    run.onfinish = () => {
      el.style.zIndex = '';
      el.style.position = '';
      if (row) row.style.zIndex = '';
    };
    return LUNGE_MS;
  }

  /** The minion glides from its card to its place, hangs for a moment and drops. */
  private land(
    match: ActiveMatchState,
    entityId: number,
    cardId: string,
    wait: number,
    from: FxPoint | null,
  ): void {
    const el = this.refs.minion(entityId);
    if (!el) return;
    const card = getCatalogCard(cardId);
    const type = typeOf(match, { Minion: entityId }) ?? 'Normal';
    const heavy = card?.rarity === 'Legendary' ? 1.9 : (card?.cost ?? 1) >= 6 ? 1.45 : 1;
    const to = this.spot(el);
    const dx = from ? from.x - to.x : 0;
    const dy = from ? from.y - to.y : -46;
    const lift = 30 + heavy * 12;
    const lean = Math.max(-9, Math.min(9, dx * 0.03));
    el.animate(
      [
        { transform: `translate(${dx}px, ${dy}px) scale(1.28) rotate(${lean}deg)`, opacity: from ? 1 : 0, easing: 'cubic-bezier(0.25, 0.7, 0.3, 1)' },
        { transform: `translate(0, ${-lift}px) scale(1.3)`, opacity: 1, offset: 0.56, easing: 'ease-in-out' },
        { transform: `translate(0, ${-lift - 5}px) scale(1.32)`, offset: 0.66, easing: 'cubic-bezier(0.6, 0, 1, 0.7)' },
        { transform: 'translate(0, 2px) scale(1.03, 0.97)', offset: LAND_HIT, easing: 'ease-out' },
        { transform: 'none' },
      ],
      { duration: LAND_MS, delay: wait, fill: 'backwards' },
    );
    this.later(wait + LAND_MS * LAND_HIT, () => {
      this.sound()?.playSummonThud();
      const fx = this.refs.fx();
      if (fx) {
        summon(fx, to, type, heavy);
        const sd = minionSpellDamageOf(match, entityId);
        if (sd > 0) spellPowerSummon(fx, to, sd);
      }
      this.shake(1 + heavy * 2, 200);
    });
  }

  private pulseSpellDamageMinions(
    fx: FxEngine,
    minions: ReadonlyArray<{ entity_id: number; spell_damage: number }>,
    to: FxPoint | null,
  ): void {
    for (const m of minions) {
      const el = this.refs.minion(m.entity_id);
      if (!el) continue;
      const from = this.spot(el);
      el.animate(
        [
          { transform: 'none', filter: 'none' },
          { transform: 'scale(1.13) translateY(-5px)', filter: 'brightness(1.45) drop-shadow(0 0 12px rgba(122,212,255,0.9))' },
          { transform: 'none', filter: 'none' },
        ],
        { duration: 420, easing: 'ease-out' },
      );
      spellPowerPulse(fx, from, m.spell_damage);
      if (to) spellPowerLink(fx, from, to, 0.34);
    }
  }

  private beginEvolveMorph(
    entityId: number,
    fromCardId: string,
    toCardId: string,
    type: PokemonType,
    fromGolden: boolean,
    toGolden: boolean,
  ): void {
    const el = this.refs.minion(entityId);
    const at = el ? this.spot(el) : this.spots.get(entityId);
    if (!at) return;
    this.morphAudioEntityId = entityId;
    this.sound()?.playEvolve();

    const fx = this.refs.fx();
    if (fx) evolveCharge(fx, at, type, EVOLVE_MORPH_MS / 1000);

    if (el) {
      el.animate(
        [
          { transform: 'scale(1)', filter: 'brightness(1)', opacity: 1 },
          { transform: 'scale(1.12) translateY(-6px)', filter: 'brightness(6) saturate(0)', opacity: 0.45, offset: 0.35 },
          { transform: 'scale(1.22) translateY(-10px)', filter: 'brightness(8) saturate(0)', opacity: 0.15 },
        ],
        { duration: EVOLVE_MORPH_MS, easing: 'ease-in' },
      );
    }

    const layer = this.refs.layer();
    const fromDexId = getCatalogCard(fromCardId)?.dexId ?? getTokenById(fromCardId)?.dexId;
    const toDexId = getCatalogCard(toCardId)?.dexId ?? getTokenById(toCardId)?.dexId;
    if (!layer || fromDexId === undefined || toDexId === undefined) return;

    const fromAssets = getAssetsByDexId(fromDexId);
    const toAssets = getAssetsByDexId(toDexId);
    const morph = document.createElement('div');
    morph.className = 'pkst-evolve-morph';
    morph.style.left = `${at.x}px`;
    morph.style.top = `${at.y}px`;

    const aura = document.createElement('div');
    aura.className = 'pkst-evolve-morph__aura';

    const fromImg = document.createElement('img');
    fromImg.className = 'pkst-evolve-morph__art';
    fromImg.src = fromGolden ? fromAssets.officialArtworkShiny : fromAssets.officialArtworkRegular;
    fromImg.alt = '';

    const toImg = document.createElement('img');
    toImg.className = 'pkst-evolve-morph__art';
    toImg.src = toGolden ? toAssets.officialArtworkShiny : toAssets.officialArtworkRegular;
    toImg.alt = '';

    morph.append(aura, fromImg, toImg);
    layer.append(morph);
    this.activeMorphEl?.remove();
    this.activeMorphEl = morph;

    const removeMorph = () => {
      morph.remove();
      if (this.activeMorphEl === morph) this.activeMorphEl = null;
    };
    const morphAnim = morph.animate(
      [
        { transform: 'translate(-50%, -50%) scale(0.92)' },
        { transform: 'translate(-50%, -58%) scale(1.14)', offset: 0.55 },
        { transform: 'translate(-50%, -62%) scale(1.32)' },
      ],
      { duration: EVOLVE_MORPH_MS, easing: 'cubic-bezier(0.3, 0, 0.7, 1)', fill: 'forwards' },
    );
    fromImg.animate(
      [
        { opacity: 0.95, transform: 'scale(1)' },
        { opacity: 0, transform: 'scale(1.06)', offset: 0.24 },
        { opacity: 0.9, transform: 'scale(0.98)', offset: 0.44 },
        { opacity: 0, transform: 'scale(1.08)', offset: 0.62 },
        { opacity: 0.85, transform: 'scale(1)', offset: 0.78 },
        { opacity: 0, transform: 'scale(1.12)' },
      ],
      { duration: EVOLVE_MORPH_MS, fill: 'forwards' },
    );
    toImg.animate(
      [
        { opacity: 0, transform: 'scale(0.86)' },
        { opacity: 0.92, transform: 'scale(1.02)', offset: 0.24 },
        { opacity: 0, transform: 'scale(0.92)', offset: 0.44 },
        { opacity: 0.96, transform: 'scale(1.06)', offset: 0.62 },
        { opacity: 0.1, transform: 'scale(0.98)', offset: 0.78 },
        { opacity: 1, transform: 'scale(1.14)' },
      ],
      { duration: EVOLVE_MORPH_MS, fill: 'forwards' },
    );
    morphAnim.onfinish = removeMorph;
    this.later(EVOLVE_MORPH_MS + 90, removeMorph);
  }

  private evolve(
    prev: ActiveMatchState,
    next: ActiveMatchState,
    ev: { entity_id: number; player?: PlayerId; from_card_id: string; card_id: string },
  ): void {
    const entityId = ev.entity_id;
    const el = this.refs.minion(entityId);
    if (!el) return;
    if (this.morphAudioEntityId !== entityId) {
      this.sound()?.playEvolve();
    }
    this.morphAudioEntityId = null;

    el.animate(
      [
        { transform: 'scale(1.36) translateY(-16px)', filter: 'brightness(6) saturate(0)', easing: 'cubic-bezier(0.7, 0, 1, 0.55)' },
        { transform: 'scale(1.14, 0.86) translateY(3px)', filter: 'brightness(2.2) saturate(0.75)', offset: 0.46, easing: 'ease-out' },
        { transform: 'scale(0.97, 1.04)', filter: 'brightness(1.25)', offset: 0.74 },
        { transform: 'none', filter: 'none' },
      ],
      { duration: 760 },
    );
    const at = this.spot(el);
    const fx = this.refs.fx();
    if (fx) {
      evolve(fx, at, typeOf(next, { Minion: entityId }) ?? 'Normal');
      const sd = minionSpellDamageOf(next, entityId);
      if (sd > 0) this.later(380, () => spellPowerSummon(fx, at, sd));
    }
    this.later(340, () => this.shake(8, 280));
    this.evolvePopups(at, prev, next, ev);
  }

  private evolvePopups(
    at: FxPoint,
    prev: ActiveMatchState,
    next: ActiveMatchState,
    ev: { entity_id: number; player?: PlayerId },
  ): void {
    const layer = this.refs.layer();
    if (!layer) return;

    const beforeMinion = playersOf(prev)
      .flatMap((p) => p.board)
      .find((m) => m.entity_id === ev.entity_id);
    const ownerState = playersOf(next).find(
      (p) =>
        (ev.player && p.id === ev.player) ||
        p.board.some((m) => m.entity_id === ev.entity_id),
    );
    const passives = ownerState?.active_passives ?? [];
    let bonusAtk = 1;
    let bonusHp = 1;
    let hasMegaRing = false;
    for (const p of passives) {
      if (p.kind === 'evolve_bonus') {
        bonusAtk += p.bonus_attack ?? 0;
        bonusHp += p.bonus_health ?? 0;
      } else if (p.kind === 'evolve_grants_rush_and_draw') {
        hasMegaRing = true;
      }
    }

    const lines: Array<{ text: string; tone: 'stat' | 'heal' | 'ready' }> = [
      { text: `+${bonusAtk}/+${bonusHp} ${t('Evolve')}`, tone: 'stat' },
    ];
    if (beforeMinion && beforeMinion.health < beforeMinion.max_health) {
      lines.push({ text: t('Full Heal!'), tone: 'heal' });
    }
    if (beforeMinion?.frozen) {
      lines.push({ text: t('Unfrozen!'), tone: 'ready' });
    } else if (beforeMinion?.status || (beforeMinion?.confused_turns ?? 0) > 0) {
      lines.push({ text: t('Cures Status'), tone: 'ready' });
    }
    if (beforeMinion && !beforeMinion.summoning_sick && beforeMinion.attacks_this_turn > 0) {
      lines.push({ text: t('Attack Ready!'), tone: 'ready' });
    }
    if (hasMegaRing) {
      lines.push({ text: t('Rush + Draw!'), tone: 'ready' });
    }

    lines.forEach((line, idx) => {
      this.later(120 + idx * 170, () => {
        const pop = document.createElement('div');
        pop.className = 'pkst-evolve-pop';
        pop.dataset.tone = line.tone;
        pop.textContent = line.text;
        pop.style.left = `${at.x}px`;
        pop.style.top = `${at.y - 54 - idx * 28}px`;
        layer.append(pop);
        pop.animate(
          [
            { transform: 'translate(-50%, 8px) scale(0.65)', opacity: 0, easing: 'cubic-bezier(0.2, 1.5, 0.4, 1)' },
            { transform: 'translate(-50%, -4px) scale(1.08)', opacity: 1, offset: 0.18 },
            { transform: 'translate(-50%, -8px) scale(1)', opacity: 1, offset: 0.72 },
            { transform: 'translate(-50%, -34px) scale(0.92)', opacity: 0 },
          ],
          { duration: 1250 },
        ).onfinish = () => pop.remove();
      });
    });
  }

  /** The table goes dark and the Pokemon fills the screen before it lands. */
  private announceLegendary(card: CatalogCard): number {
    const layer = this.refs.layer();
    if (!layer) return 0;
    const legend = document.createElement('div');
    legend.className = 'pkst-legend';
    const art = document.createElement('img');
    art.src =
      card.kind === 'Minion'
        ? getAssetsByDexId(card.dexId).officialArtworkRegular
        : moveArtwork(card.cardId);
    art.alt = '';
    const name = document.createElement('strong');
    name.textContent = card.name;
    legend.append(art, name);
    layer.append(legend);

    const duration = LEGEND_MS;
    legend.animate(
      [{ opacity: 0 }, { opacity: 1, offset: 0.12 }, { opacity: 1, offset: 0.92 }, { opacity: 0 }],
      { duration, fill: 'forwards' },
    ).onfinish = () => legend.remove();
    art.animate(
      [
        { transform: 'translateY(60px) scale(0.5)', filter: 'brightness(0)', opacity: 0, easing: 'cubic-bezier(0.1, 0.9, 0.2, 1)' },
        { transform: 'translateY(0) scale(1.06)', filter: 'brightness(0)', opacity: 1, offset: 0.22 },
        { transform: 'scale(1.1)', filter: 'brightness(2.6)', offset: 0.32, easing: 'ease-out' },
        { transform: 'scale(1.14)', filter: 'brightness(1)', offset: 0.44 },
        { transform: 'scale(1.2)', filter: 'brightness(1)', offset: 0.8, easing: 'ease-in' },
        { transform: 'scale(0.4)', filter: 'brightness(3)' },
      ],
      { duration, fill: 'forwards' },
    );
    name.animate(
      [
        { transform: 'scale(2.6)', opacity: 0 },
        { transform: 'scale(2.6)', opacity: 0, offset: 0.3, easing: 'cubic-bezier(0.6, 0, 0.9, 0.4)' },
        { transform: 'scale(0.95)', opacity: 1, offset: 0.42 },
        { transform: 'none', opacity: 1 },
      ],
      { duration, fill: 'forwards' },
    );
    const fx = this.refs.fx();
    if (fx) legendaryEntrance(fx, { x: 640, y: 320 }, card.pokemonType, LEGEND_MS / 1000);
    this.refs.fanfare();
    this.later(duration * 0.32, () => this.shake(9, 420));
    return LEGEND_MS;
  }

  private slideMinions(next: ActiveMatchState): void {
    for (const player of playersOf(next)) {
      for (const { entity_id } of player.board) {
        const el = this.refs.minion(entity_id);
        const old = this.spots.get(entity_id);
        if (!el || !old || (typeof el.getAnimations === 'function' && el.getAnimations().length > 0)) continue;
        const now = this.spot(el);
        if (Math.abs(now.x - old.x) < 2) continue;
        el.animate([{ translate: `${old.x - now.x}px 0` }, { translate: '0 0' }], {
          duration: 280,
          easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
        });
      }
    }
  }

  private dealCards(prev: ActiveMatchState, next: ActiveMatchState): void {
    const mine = next.yourPlayerId;
    const hand = playersOf(next).find((p) => p.id === mine)?.hand ?? [];
    const had = new Set((playersOf(prev).find((p) => p.id === mine)?.hand ?? []).map((c) => c.entity_id));
    const newlyDrawn = hand.filter((c) => !had.has(c.entity_id));
    newlyDrawn.forEach((c, i) => {
      const el = this.refs.handCard(c.entity_id);
      if (!el) return;
      if (i < 3) {
        this.later(i * 140, () => this.sound()?.playCardDraw());
      }
      const at = this.spot(el);
      const dx = (PLAYER_DECK.x - at.x) / HAND_SCALE;
      const dy = (PLAYER_DECK.y - at.y) / HAND_SCALE;
      el.animate(
        [
          { translate: `${dx}px ${dy}px`, scale: '0.42', rotate: '72deg', opacity: 0, easing: 'cubic-bezier(0.2, 0.7, 0.3, 1)' },
          { translate: `${dx * 0.62}px ${dy * 0.5 - 210}px`, scale: '1.32', rotate: '6deg', opacity: 1, offset: 0.48, easing: 'cubic-bezier(0.5, 0, 0.3, 1)' },
          { translate: '0 0', scale: '1', rotate: '0deg', opacity: 1 },
        ],
        { duration: 720, delay: i * 140, fill: 'backwards' },
      );
    });

    const layer = this.refs.layer();
    const drawn = next.state.opponent_hand_count - prev.state.opponent_hand_count;
    for (let i = 0; layer && i < Math.min(3, drawn); i += 1) {
      if (newlyDrawn.length === 0 && i === 0) {
        this.sound()?.playCardDraw();
      }
      const back = document.createElement('div');
      back.className = 'pkst-card-back pkst-flying-back';
      back.dataset.cardBack = layer.dataset.opponentCardBack || 'classic';
      layer.append(back);
      back.animate(
        [
          { transform: `translate(${ENEMY_DECK.x}px, ${ENEMY_DECK.y}px) scale(0.7) rotate(-90deg)`, opacity: 0 },
          { transform: 'translate(880px, 130px) scale(1.12) rotate(-24deg)', opacity: 1, offset: 0.55 },
          { transform: 'translate(660px, -10px) scale(1) rotate(180deg)', opacity: 1 },
        ],
        { duration: 520, delay: i * 120, easing: 'ease-in-out', fill: 'backwards' },
      ).onfinish = () => back.remove();
    }
  }

  private flinch(ref: TargetRef): void {
    this.element(ref)?.animate(
      [
        { translate: '0 0', filter: 'brightness(2.6)' },
        { translate: '-8px 3px', filter: 'brightness(1.7)', offset: 0.18 },
        { translate: '7px -3px', offset: 0.36 },
        { translate: '-5px 1px', offset: 0.56 },
        { translate: '3px 0', offset: 0.76 },
        { translate: '0 0', filter: 'none' },
      ],
      { duration: 340 },
    );
  }

  private shatter(prev: ActiveMatchState, entityId: number, wait: number, playAudio = true): void {
    const layer = this.refs.layer();
    const at = this.spots.get(entityId);
    const ghost = this.ghosts.get(entityId);
    this.ghosts.delete(entityId);
    if (!layer || !at || !ghost) {
      if (playAudio) this.later(wait, () => this.sound()?.playMinionDeath());
      return;
    }
    ghost.removeAttribute('style');
    ghost.className = 'pkst-ghost';
    ghost.style.left = `${at.x}px`;
    ghost.style.top = `${at.y}px`;
    for (const node of ghost.querySelectorAll('[data-testid]')) node.removeAttribute('data-testid');
    layer.append(ghost);
    ghost.animate(
      [
        { transform: 'translate(-50%, -50%)', filter: 'brightness(1.4)' },
        { transform: 'translate(calc(-50% - 5px), -50%) rotate(-4deg)', offset: 0.18 },
        { transform: 'translate(calc(-50% + 6px), -50%) rotate(5deg)', filter: 'brightness(1.8) saturate(0.6)', offset: 0.36 },
        { transform: 'translate(-50%, -50%) scale(1.12)', filter: 'brightness(3) saturate(0.2)', opacity: 1, offset: 0.55 },
        { transform: 'translate(-50%, -46%) scale(0.72)', filter: 'brightness(0.4) grayscale(1)', opacity: 0 },
      ],
      { duration: wait + 260, fill: 'forwards' },
    ).onfinish = () => ghost.remove();
    const type = typeOf(prev, { Minion: entityId }) ?? 'Normal';
    this.later(wait, () => {
      if (playAudio) this.sound()?.playMinionDeath();
      const fx = this.refs.fx();
      if (fx) death(fx, at, type);
    });
  }

  private number(at: FxPoint, text: string, kind: 'damage' | 'heal'): void {
    const layer = this.refs.layer();
    if (!layer) return;
    const node = document.createElement('div');
    node.className = 'pkst-splat';
    node.dataset.kind = kind;
    node.textContent = text;
    node.style.left = `${at.x}px`;
    node.style.top = `${at.y}px`;
    layer.append(node);
    node.animate(
      [
        { transform: 'translate(-50%, -50%) scale(0.3) rotate(-16deg)', opacity: 0, easing: 'cubic-bezier(0.2, 1.6, 0.4, 1)' },
        { transform: 'translate(-50%, -50%) scale(1.22) rotate(4deg)', opacity: 1, offset: 0.13 },
        { transform: 'translate(-50%, -50%) scale(1)', opacity: 1, offset: 0.24 },
        { transform: 'translate(-50%, -52%) scale(1)', opacity: 1, offset: 0.78 },
        { transform: 'translate(-50%, -82%) scale(0.86)', opacity: 0 },
      ],
      { duration: 1150 },
    ).onfinish = () => node.remove();
  }

  private announceTurn(): void {
    const layer = this.refs.layer();
    if (!layer) return;
    const banner = document.createElement('div');
    banner.className = 'pkst-turn-banner';
    banner.textContent = t('Your Turn');
    layer.append(banner);
    banner.animate(
      [
        { transform: 'translate(-50%, -50%) scale(2.4)', opacity: 0, easing: 'cubic-bezier(0.6, 0, 0.9, 0.4)' },
        { transform: 'translate(-50%, -50%) scale(0.94)', opacity: 1, offset: 0.17 },
        { transform: 'translate(-50%, -50%) scale(1)', opacity: 1, offset: 0.24 },
        { transform: 'translate(-50%, -50%) scale(1.03)', opacity: 1, offset: 0.8 },
        { transform: 'translate(-50%, -50%) scale(1.25)', opacity: 0 },
      ],
      { duration: 1450 },
    ).onfinish = () => banner.remove();
    this.later(240, () => {
      const fx = this.refs.fx();
      if (!fx) return;
      const at = { x: 640, y: 352 };
      fx.emit({ shape: 'rays', ...at, life: 1.1, size: 520, endSize: 1050, spin: 0.4, color: '#fff0b8', endColor: '#ffb52e', alpha: 0.75 });
      fx.emit({ shape: 'ring', ...at, life: 0.6, size: 120, endSize: 980, stretch: 0.5, color: '#ffe08a' });
      for (let i = 0; i < 36; i += 1) {
        fx.emit({ shape: 'star', x: 640 + (Math.random() - 0.5) * 520, y: 352 + (Math.random() - 0.5) * 110, vy: -20 - Math.random() * 70, delay: Math.random() * 0.5, life: 0.5 + Math.random() * 0.7, size: 12 + Math.random() * 26, endSize: 3, color: '#fffbe0', endColor: '#ffbd3a' });
      }
      this.shake(4, 200);
    });
  }

  private shake(strength: number, ms: number): void {
    const stage = this.refs.stage();
    if (!stage) return;
    const steps = 7;
    stage.animate(
      Array.from({ length: steps + 1 }, (_, i) => {
        const left = 1 - i / steps;
        const a = i * 2.4 + Math.random();
        return { translate: i === steps ? '0 0' : `${Math.cos(a) * strength * left}px ${Math.sin(a * 1.3) * strength * left}px` };
      }),
      { duration: ms },
    );
  }
}
