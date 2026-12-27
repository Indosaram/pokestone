import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { BattlefieldCanvas } from '../boards/BattlefieldCanvas';
import type { SlotOccupant, ToyTriggerEvent } from '../boards/boardManager';
import { BOARD_THEMES, getBoardTheme, type BoardThemeId } from '../boards/boardThemes';
import { HandArc, type HandCardEntry, type ScreenPoint } from '../components/HandArc';
import { MinionToken, type MinionTokenData } from '../components/MinionToken';
import { PackOpener } from '../components/PackOpener';
import { TargetingArrow } from '../components/TargetingArrow';
import { TypeBurstGauge } from '../components/TypeBurstGauge';
import {
  calculateTypeDamage,
  type TypeDamagePreview,
} from '../components/typeEffectiveness';

const INITIAL_HAND: HandCardEntry[] = [
  {
    instanceId: 'mockup-hand-1',
    playable: true,
    card: {
      cardId: 'fire_charmander',
      name: 'Charmander',
      dexId: 4,
      heroClass: 'Fire',
      pokemonType: 'Fire',
      kind: 'Minion',
      rarity: 'Common',
      finish: 'normal',
      cost: 1,
      attack: 2,
      health: 2,
      keywords: ['Battlecry'],
      text: 'Battlecry: Deal 1 Fire damage to a random enemy.',
    },
  },
  {
    instanceId: 'mockup-hand-2',
    playable: true,
    card: {
      cardId: 'esper_alakazam',
      name: 'Alakazam',
      dexId: 65,
      heroClass: 'Esper',
      pokemonType: 'Psychic',
      kind: 'Minion',
      rarity: 'Rare',
      finish: 'normal',
      cost: 4,
      attack: 3,
      health: 4,
      keywords: ['SpellDamage'],
      spellDamage: 1,
      text: 'Spell Damage +1. Draw a card at the end of your turn.',
    },
  },
  {
    instanceId: 'mockup-hand-3',
    playable: true,
    comboActive: true,
    card: {
      cardId: 'dark_greninja',
      name: 'Greninja',
      dexId: 658,
      heroClass: 'DarkPoison',
      pokemonType: 'Dark',
      kind: 'Minion',
      rarity: 'Epic',
      finish: 'normal',
      cost: 3,
      attack: 3,
      health: 3,
      keywords: ['Combo', 'Stealth'],
      text: 'Stealth. Combo: Deal 2 damage to an enemy minion.',
    },
  },
  {
    instanceId: 'mockup-hand-4',
    playable: true,
    card: {
      cardId: 'fire_charizard_shiny',
      name: 'Charizard',
      dexId: 6,
      heroClass: 'Fire',
      pokemonType: 'Fire',
      kind: 'Minion',
      rarity: 'Legendary',
      finish: 'golden',
      cost: 6,
      attack: 6,
      health: 6,
      keywords: ['Charge', 'Battlecry'],
      text: 'Charge. Battlecry: Scorch an enemy for 4 Fire damage.',
    },
  },
  {
    instanceId: 'mockup-hand-5',
    playable: true,
    card: {
      cardId: 'esper_mewtwo_shiny',
      name: 'Mewtwo',
      dexId: 150,
      heroClass: 'Esper',
      pokemonType: 'Psychic',
      kind: 'Minion',
      rarity: 'Legendary',
      finish: 'golden',
      cost: 9,
      attack: 8,
      health: 8,
      keywords: ['SpellDamage', 'Battlecry'],
      spellDamage: 2,
      text: 'Spell Damage +2. Battlecry: Discover a Psychic spell.',
    },
  },
];

const INITIAL_ENEMY_MINIONS: MinionTokenData[] = [
  {
    entityId: 'enemy-venusaur',
    cardId: 'grass_venusaur',
    name: 'Venusaur',
    dexId: 3,
    pokemonType: 'Grass',
    finish: 'normal',
    attack: 5,
    health: 7,
    maxHealth: 7,
    keywords: ['Taunt'],
    taunt: true,
    isEnemy: true,
  },
  {
    entityId: 'enemy-blastoise',
    cardId: 'water_blastoise',
    name: 'Blastoise',
    dexId: 9,
    pokemonType: 'Water',
    finish: 'normal',
    attack: 4,
    health: 6,
    maxHealth: 6,
    keywords: ['DivineShield'],
    divineShield: true,
    isEnemy: true,
  },
  {
    entityId: 'enemy-garchomp',
    cardId: 'ground_garchomp',
    name: 'Garchomp',
    dexId: 445,
    pokemonType: 'Ground',
    finish: 'golden',
    attack: 6,
    health: 5,
    maxHealth: 5,
    keywords: ['Windfury'],
    windfury: true,
    isEnemy: true,
  },
];

const INITIAL_FRIENDLY_MINIONS: MinionTokenData[] = [
  {
    entityId: 'ally-charizard',
    cardId: 'fire_charizard',
    name: 'Charizard',
    dexId: 6,
    pokemonType: 'Fire',
    finish: 'golden',
    attack: 6,
    health: 6,
    maxHealth: 6,
    keywords: ['Charge'],
    canAttack: true,
  },
  {
    entityId: 'ally-pikachu',
    cardId: 'electric_pikachu',
    name: 'Pikachu',
    dexId: 25,
    pokemonType: 'Electric',
    finish: 'normal',
    attack: 3,
    health: 3,
    maxHealth: 3,
    keywords: ['Rush'],
    canAttack: true,
  },
];

const STRESS_14_ENEMY_MINIONS: MinionTokenData[] = [
  ...INITIAL_ENEMY_MINIONS,
  {
    entityId: 'enemy-gengar',
    cardId: 'ghost_gengar',
    name: 'Gengar',
    dexId: 94,
    pokemonType: 'Ghost',
    finish: 'normal',
    attack: 5,
    health: 4,
    maxHealth: 4,
    keywords: ['Stealth'],
    stealth: true,
    isEnemy: true,
  },
  {
    entityId: 'enemy-machamp',
    cardId: 'fighting_machamp',
    name: 'Machamp',
    dexId: 68,
    pokemonType: 'Fighting',
    finish: 'normal',
    attack: 6,
    health: 6,
    maxHealth: 6,
    keywords: ['Taunt'],
    taunt: true,
    isEnemy: true,
  },
  {
    entityId: 'enemy-dragonite',
    cardId: 'dragon_dragonite',
    name: 'Dragonite',
    dexId: 149,
    pokemonType: 'Dragon',
    finish: 'golden',
    attack: 7,
    health: 7,
    maxHealth: 7,
    keywords: ['DivineShield'],
    divineShield: true,
    isEnemy: true,
  },
  {
    entityId: 'enemy-lapras',
    cardId: 'water_lapras',
    name: 'Lapras',
    dexId: 131,
    pokemonType: 'Ice',
    finish: 'normal',
    attack: 4,
    health: 8,
    maxHealth: 8,
    keywords: ['Taunt'],
    taunt: true,
    isEnemy: true,
  },
];

const STRESS_14_FRIENDLY_MINIONS: MinionTokenData[] = [
  ...INITIAL_FRIENDLY_MINIONS,
  {
    entityId: 'ally-alakazam',
    cardId: 'esper_alakazam',
    name: 'Alakazam',
    dexId: 65,
    pokemonType: 'Psychic',
    finish: 'normal',
    attack: 3,
    health: 4,
    maxHealth: 4,
    keywords: ['SpellDamage'],
    canAttack: true,
  },
  {
    entityId: 'ally-arcanine',
    cardId: 'fire_arcanine',
    name: 'Arcanine',
    dexId: 59,
    pokemonType: 'Fire',
    finish: 'normal',
    attack: 5,
    health: 5,
    maxHealth: 5,
    keywords: ['Rush'],
    canAttack: true,
  },
  {
    entityId: 'ally-snorlax',
    cardId: 'normal_snorlax',
    name: 'Snorlax',
    dexId: 143,
    pokemonType: 'Normal',
    finish: 'normal',
    attack: 4,
    health: 9,
    maxHealth: 9,
    keywords: ['Taunt'],
    taunt: true,
    canAttack: true,
  },
  {
    entityId: 'ally-gardevoir',
    cardId: 'fairy_gardevoir',
    name: 'Gardevoir',
    dexId: 282,
    pokemonType: 'Fairy',
    finish: 'golden',
    attack: 4,
    health: 5,
    maxHealth: 5,
    keywords: ['Lifesteal'],
    canAttack: true,
  },
  {
    entityId: 'ally-lucario',
    cardId: 'fighting_lucario',
    name: 'Lucario',
    dexId: 448,
    pokemonType: 'Fighting',
    finish: 'normal',
    attack: 4,
    health: 4,
    maxHealth: 4,
    keywords: ['Windfury'],
    windfury: true,
    canAttack: true,
  },
];

interface ActiveDragState {
  mode: 'play' | 'attack';
  origin: ScreenPoint;
  target: ScreenPoint;
  handEntry?: HandCardEntry;
  attacker?: MinionTokenData;
}

export const MockupPage: React.FC = () => {
  const initialQueryFlags = useMemo(() => {
    if (typeof window === 'undefined') {
      return { board: BOARD_THEMES[0].id, stress14: false, perfHud: false };
    }
    const params = new URLSearchParams(window.location.search);
    const param = params.get('board') as BoardThemeId | null;
    const board =
      param && BOARD_THEMES.some((t) => t.id === param) ? param : BOARD_THEMES[0].id;
    const stress14 = params.get('stress') === '14' || params.get('minions') === '14';
    const perfHud = stress14 || params.get('perf') === '1';
    return { board, stress14, perfHud };
  }, []);

  const [themeId, setThemeId] = useState<BoardThemeId>(initialQueryFlags.board);
  const [showPerfHud, setShowPerfHud] = useState<boolean>(initialQueryFlags.perfHud);
  const [mana, setMana] = useState<number>(10);
  const [hand, setHand] = useState<HandCardEntry[]>(INITIAL_HAND);
  const [friendlyMinions, setFriendlyMinions] = useState<MinionTokenData[]>(() =>
    initialQueryFlags.stress14 ? STRESS_14_FRIENDLY_MINIONS : INITIAL_FRIENDLY_MINIONS,
  );
  const [enemyMinions, setEnemyMinions] = useState<MinionTokenData[]>(() =>
    initialQueryFlags.stress14 ? STRESS_14_ENEMY_MINIONS : INITIAL_ENEMY_MINIONS,
  );
  const [selectedHandId, setSelectedHandId] = useState<string | null>(null);
  const [selectedAttackerId, setSelectedAttackerId] = useState<string>('ally-charizard');
  const [hoveredEnemyId, setHoveredEnemyId] = useState<string | null>(null);
  const [charges, setCharges] = useState<number>(2);
  const [typeBurstActive, setTypeBurstActive] = useState<boolean>(false);
  const [packModalOpen, setPackModalOpen] = useState<boolean>(false);
  const [packsOpenedCount, setPacksOpenedCount] = useState<number>(0);
  const [statusMessage, setStatusMessage] = useState<string>(
    'Drag a card onto the 3D arena, arm Type Burst for x2/x0.5/x0 previews, or open a 5-card pack.',
  );
  const [dragState, setDragState] = useState<ActiveDragState | null>(null);

  const stageRef = useRef<HTMLDivElement | null>(null);
  const dropZoneRef = useRef<HTMLDivElement | null>(null);
  const allyRefs = useRef<Record<string, HTMLDivElement | null>>({});
  const enemyRefs = useRef<Record<string, HTMLDivElement | null>>({});
  const attackDragRef = useRef<{
    attacker: MinionTokenData;
    origin: ScreenPoint;
    started: boolean;
  } | null>(null);

  const activeTheme = getBoardTheme(themeId);

  const activeAttacker = useMemo(
    () =>
      friendlyMinions.find((m) => m.entityId === selectedAttackerId) ??
      friendlyMinions[0] ??
      null,
    [friendlyMinions, selectedAttackerId],
  );

  // Sync 2D board minions into the single shared WebGL2 BattlefieldCanvas occupants
  const boardOccupants = useMemo<SlotOccupant[]>(() => {
    const occupants: SlotOccupant[] = [
      { slotId: 'opponent-hero', dexId: 150, name: 'Mewtwo', finish: 'normal' },
      { slotId: 'player-hero', dexId: 6, name: 'Charizard', finish: 'golden' },
    ];
    enemyMinions.slice(0, 7).forEach((m, idx) => {
      occupants.push({
        slotId: `opponent-${idx}` as SlotOccupant['slotId'],
        dexId: m.dexId,
        name: m.name,
        finish: m.finish,
      });
    });
    friendlyMinions.slice(0, 7).forEach((m, idx) => {
      occupants.push({
        slotId: `player-${idx}` as SlotOccupant['slotId'],
        dexId: m.dexId,
        name: m.name,
        finish: m.finish,
      });
    });
    return occupants;
  }, [enemyMinions, friendlyMinions]);

  const handWithPlayability = useMemo<HandCardEntry[]>(
    () =>
      hand.map((entry) => ({
        ...entry,
        playable: entry.card.cost <= mana && friendlyMinions.length < 7,
      })),
    [friendlyMinions.length, hand, mana],
  );

  const playCardToBoard = useCallback(
    (entry: HandCardEntry) => {
      if (friendlyMinions.length >= 7) {
        setStatusMessage('Board is full (7 minions max).');
        return false;
      }
      if (entry.card.cost > mana) {
        setStatusMessage(`Not enough mana for ${entry.card.name} (needs ${entry.card.cost}).`);
        return false;
      }
      const newMinion: MinionTokenData = {
        entityId: `played-${entry.instanceId}-${Date.now()}`,
        cardId: entry.card.cardId,
        name: entry.card.name,
        dexId: entry.card.dexId,
        pokemonType: entry.card.pokemonType,
        finish: entry.card.finish,
        attack: entry.card.attack ?? 2,
        health: entry.card.health ?? 2,
        maxHealth: entry.card.health ?? 2,
        keywords: entry.card.keywords,
        taunt: entry.card.keywords?.includes('Taunt'),
        divineShield: entry.card.keywords?.includes('DivineShield'),
        stealth: entry.card.keywords?.includes('Stealth'),
        canAttack: true,
      };
      setHand((prev) => prev.filter((item) => item.instanceId !== entry.instanceId));
      setFriendlyMinions((prev) => [...prev, newMinion]);
      setMana((prev) => Math.max(0, prev - entry.card.cost));
      setSelectedHandId(null);
      setSelectedAttackerId(newMinion.entityId);
      setStatusMessage(
        `Summoned ${entry.card.finish === 'golden' ? '★ Shiny ' : ''}${entry.card.name} (${entry.card.pokemonType}) onto ${activeTheme.name}!`,
      );
      return true;
    },
    [activeTheme.name, friendlyMinions.length, mana],
  );

  const getPreviewForEnemy = useCallback(
    (enemy: MinionTokenData): TypeDamagePreview | null => {
      if (!typeBurstActive || charges <= 0) {
        return null;
      }
      const striker = dragState?.attacker ?? activeAttacker;
      if (!striker) return null;
      return calculateTypeDamage(striker.attack, striker.pokemonType, enemy.pokemonType, 0);
    },
    [activeAttacker, charges, dragState?.attacker, typeBurstActive],
  );

  const resolveAttackOnEnemy = useCallback(
    (attacker: MinionTokenData, enemy: MinionTokenData) => {
      const useBurst = typeBurstActive && charges > 0;
      const preview = useBurst
        ? calculateTypeDamage(attacker.attack, attacker.pokemonType, enemy.pokemonType, 0)
        : null;
      const finalDamage = preview ? preview.finalDamage : attacker.attack;

      if (useBurst) {
        setCharges((prev) => Math.max(0, prev - 1));
        setTypeBurstActive(false);
      }

      setEnemyMinions((prev) =>
        prev
          .map((m) => {
            if (m.entityId !== enemy.entityId) return m;
            if (preview?.effectiveness === 'Immune') {
              return m;
            }
            if (m.divineShield && finalDamage > 0) {
              return { ...m, divineShield: false };
            }
            return { ...m, health: Math.max(0, m.health - finalDamage) };
          })
          .filter((m) => m.health > 0),
      );

      if (preview) {
        setStatusMessage(
          `Type Burst (${preview.multiplierLabel} ${preview.label}): ${attacker.name} hit ${enemy.name} for ${finalDamage} DMG!`,
        );
      } else {
        setStatusMessage(`${attacker.name} struck ${enemy.name} for ${finalDamage} DMG.`);
      }
    },
    [charges, typeBurstActive],
  );

  // Global pointer tracking for drag-to-attack from friendly MinionTokens
  useEffect(() => {
    const handlePointerMove = (e: PointerEvent) => {
      const current = attackDragRef.current;
      if (!current) return;
      const point = { x: e.clientX, y: e.clientY };
      if (!current.started && Math.hypot(point.x - current.origin.x, point.y - current.origin.y) >= 8) {
        current.started = true;
      }
      if (current.started) {
        setDragState({
          mode: 'attack',
          origin: current.origin,
          target: point,
          attacker: current.attacker,
        });
      }
    };

    const handlePointerUp = (e: PointerEvent) => {
      const current = attackDragRef.current;
      if (!current) return;
      attackDragRef.current = null;
      if (current.started) {
        const hitEnemy = enemyMinions.find((enemy) => {
          const el = enemyRefs.current[enemy.entityId];
          if (!el) return false;
          const r = el.getBoundingClientRect();
          return (
            e.clientX >= r.left &&
            e.clientX <= r.right &&
            e.clientY >= r.top &&
            e.clientY <= r.bottom
          );
        });
        if (hitEnemy) {
          resolveAttackOnEnemy(current.attacker, hitEnemy);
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
  }, [enemyMinions, resolveAttackOnEnemy]);

  const handleToggleTypeBurst = () => {
    if (charges <= 0) return;
    setTypeBurstActive((prev) => {
      const next = !prev;
      setStatusMessage(
        next
          ? `Type Burst ARMED (${charges}/2 charges). Hover or strike an enemy minion for live x2 / x0.5 / x0 preview.`
          : 'Type Burst disarmed.',
      );
      return next;
    });
  };

  const handleResetDemo = () => {
    setMana(10);
    setHand(INITIAL_HAND);
    setFriendlyMinions(INITIAL_FRIENDLY_MINIONS);
    setEnemyMinions(INITIAL_ENEMY_MINIONS);
    setSelectedHandId(null);
    setSelectedAttackerId('ally-charizard');
    setCharges(2);
    setTypeBurstActive(false);
    setStatusMessage('Mockup arena reset to full 10 Mana and 2 Type Burst charges.');
  };

  const handleToyTriggered = useCallback((event: ToyTriggerEvent) => {
    setStatusMessage(`Corner Toy: ${event.toyName} triggered (#${event.triggerCount})`);
  }, []);

  const hoveredEnemy = useMemo(
    () => enemyMinions.find((m) => m.entityId === hoveredEnemyId) ?? null,
    [enemyMinions, hoveredEnemyId],
  );
  const hoveredPreview = hoveredEnemy ? getPreviewForEnemy(hoveredEnemy) : null;

  // Hover targeting arrow when Type Burst is armed and hovering an enemy
  const hoverArrowCoords = useMemo(() => {
    if (!hoveredEnemy || !typeBurstActive || charges <= 0 || dragState || !activeAttacker) {
      return null;
    }
    const fromEl = allyRefs.current[activeAttacker.entityId];
    const toEl = enemyRefs.current[hoveredEnemy.entityId];
    if (!fromEl || !toEl) return null;
    const fromRect = fromEl.getBoundingClientRect();
    const toRect = toEl.getBoundingClientRect();
    return {
      origin: {
        x: fromRect.left + fromRect.width / 2,
        y: fromRect.top + fromRect.height / 2,
      },
      target: {
        x: toRect.left + toRect.width / 2,
        y: toRect.top + toRect.height / 2,
      },
    };
  }, [activeAttacker, charges, dragState, hoveredEnemy, typeBurstActive]);

  const isDraggingPlayCard = dragState?.mode === 'play' && Boolean(dragState.handEntry);

  return (
    <main
      data-testid="mockup-page"
      className="hs-tavern-table min-h-screen w-full px-3 py-1.5 flex flex-col items-center justify-center text-[#f7ebd4]"
    >
      <div className="w-full max-w-[1152px] flex flex-col gap-1.5">
        {/* Compact Carved-Wood Tabletop Command Bar */}
        <header
          className="flex flex-wrap items-center justify-between gap-2 rounded-xl border-2 px-3 py-1.5 shadow-lg"
          style={{
            background: 'linear-gradient(180deg, #4b3320 0%, #332114 100%)',
            borderColor: '#c9a055',
          }}
        >
          <div className="flex items-center gap-2.5">
            <span
              data-testid="non-commercial-badge"
              className="rounded-full border border-[#deb662] bg-[#593c23] px-2.5 py-0.5 text-[10px] font-bold uppercase tracking-wider text-[#fff2cc]"
            >
              Non-Commercial Fan-Game
            </span>
            <div className="flex items-baseline gap-2">
              <h1 className="font-serif text-sm font-extrabold tracking-wide text-[#fff4d4]">
                Pokestone
              </h1>
              <span className="text-[11px] text-[#e5cfa8]/80">
                {activeTheme.name} · {activeTheme.trainerName}
              </span>
            </div>
          </div>

          {/* 9-Board Switcher Pills */}
          <nav
            aria-label="Battlefield themes"
            className="flex flex-wrap items-center gap-1"
          >
            {BOARD_THEMES.map((board) => {
              const selected = board.id === themeId;
              return (
                <button
                  key={board.id}
                  type="button"
                  data-testid={`board-tab-${board.id}`}
                  aria-pressed={selected}
                  onClick={() => {
                    setThemeId(board.id);
                    setStatusMessage(`Switched battlefield to ${board.name} (${board.region}).`);
                  }}
                  className="rounded-md border px-2 py-0.5 text-[11px] font-semibold transition hover:brightness-110"
                  style={{
                    backgroundColor: selected ? board.palette.inlayAccent : '#402c1d',
                    borderColor: selected ? '#f5d47a' : '#80603e',
                    color: selected ? '#fff9eb' : '#e6d5b8',
                  }}
                >
                  {board.index}. {board.name.split(' ')[0]}
                </button>
              );
            })}
          </nav>

          {/* Right Actions: Demo 5-Card Pack Opener & Reset */}
          <div className="flex items-center gap-2">
            <button
              type="button"
              data-testid="open-pack-modal-btn"
              onClick={() => setPackModalOpen(true)}
              className="rounded-lg border-2 border-[#f5d47a] bg-gradient-to-b from-[#b87b1e] to-[#7c4a0d] px-3 py-1 font-serif text-xs font-extrabold text-[#fff8e2] shadow transition hover:brightness-110"
            >
              Open 5-Card Pack{packsOpenedCount > 0 ? ` (${packsOpenedCount})` : ''}
            </button>
            <button
              type="button"
              data-testid="reset-mockup-btn"
              onClick={handleResetDemo}
              className="rounded-lg border border-[#b89252] bg-[#4a3320] px-2.5 py-1 text-xs font-semibold text-[#f3e3c3] transition hover:brightness-110"
            >
              Reset
            </button>
          </div>
        </header>

        {/* Strict 16:9 Horizontal Hearthstone Tabletop Arena */}
        <div
          ref={stageRef}
          data-testid="mockup-tabletop-stage"
          className="relative aspect-video w-full overflow-hidden rounded-2xl shadow-2xl"
        >
          {/* Layer 1: Single Shared WebGL2 BattlefieldCanvas (strictly 1 <canvas>) */}
          <BattlefieldCanvas
            themeId={themeId}
            occupants={boardOccupants}
            showPerfHud={showPerfHud}
            onTogglePerfHud={() => setShowPerfHud((prev) => !prev)}
            onToyTriggered={handleToyTriggered}
            className="h-full w-full"
          />

          {/* Layer 2: Tactile 2D Hearthstone Minions, Controls & HandArc Overlay */}
          <div className="pointer-events-none absolute inset-0 z-10 flex flex-col justify-between">
            {/* Upper Arena: Opponent Minions */}
            <div className="mt-4 flex items-center justify-center">
              <div
                data-testid="enemy-board-row"
                className="pointer-events-auto flex scale-[0.88] origin-top items-center justify-center gap-5 rounded-2xl border border-[#c9a055]/45 bg-[#2a1b10]/35 px-5 py-1 backdrop-blur-[1px]"
              >
                {enemyMinions.length === 0 ? (
                  <span className="px-4 py-6 font-serif text-xs text-[#f5e3be]">
                    Opponent board cleared — click Reset to respawn enemies.
                  </span>
                ) : (
                  enemyMinions.map((enemy) => (
                    <div
                      key={enemy.entityId}
                      ref={(el) => {
                        enemyRefs.current[enemy.entityId] = el;
                      }}
                    >
                      <MinionToken
                        minion={enemy}
                        damagePreview={getPreviewForEnemy(enemy)}
                        highlighted={typeBurstActive && charges > 0}
                        targeted={hoveredEnemyId === enemy.entityId}
                        onMouseEnter={() => setHoveredEnemyId(enemy.entityId)}
                        onMouseLeave={() =>
                          setHoveredEnemyId((prev) =>
                            prev === enemy.entityId ? null : prev,
                          )
                        }
                        onClick={() => {
                          if (activeAttacker) {
                            resolveAttackOnEnemy(activeAttacker, enemy);
                          }
                        }}
                      />
                    </div>
                  ))
                )}
              </div>
            </div>

            {/* Middle Arena: Friendly Minion Row & Play-Card Drop Zone */}
            <div className="-mt-3 flex items-center justify-center">
              <div
                ref={dropZoneRef}
                data-testid="board-drop-zone"
                data-drop-active={isDraggingPlayCard || selectedHandId ? 'true' : 'false'}
                onClick={() => {
                  if (!selectedHandId) return;
                  const chosen = handWithPlayability.find(
                    (entry) => entry.instanceId === selectedHandId,
                  );
                  if (chosen) {
                    playCardToBoard(chosen);
                  }
                }}
                className={[
                  'pointer-events-auto flex min-h-[144px] min-w-[400px] scale-[0.88] origin-center items-center justify-center gap-4 rounded-2xl border-2 px-5 py-1 transition-all duration-150',
                  isDraggingPlayCard || selectedHandId
                    ? 'border-[#8ce99a] bg-[#2f4a22]/45 shadow-[0_0_24px_rgba(116,207,78,0.45)]'
                    : 'border-[#c9a055]/50 bg-[#2a1b10]/30',
                ].join(' ')}
              >
                {friendlyMinions.map((ally) => {
                  const isSelectedAttacker = activeAttacker?.entityId === ally.entityId;
                  return (
                    <div
                      key={ally.entityId}
                      ref={(el) => {
                        allyRefs.current[ally.entityId] = el;
                      }}
                    >
                      <MinionToken
                        minion={ally}
                        highlighted={isSelectedAttacker}
                        onClick={() => {
                          setSelectedAttackerId(ally.entityId);
                          setStatusMessage(
                            `Selected ${ally.name} (${ally.pokemonType}, ${ally.attack} ATK) as striker.`,
                          );
                        }}
                        onPointerDown={(minion, e) => {
                          if (e.button !== 0 || !minion.canAttack) return;
                          const rect = e.currentTarget.getBoundingClientRect();
                          setSelectedAttackerId(minion.entityId);
                          attackDragRef.current = {
                            attacker: minion,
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
            </div>

            {/* Bottom Edge: Player HandArc (Normal + Golden Shiny Cards) */}
            <div className="pointer-events-auto flex justify-center pb-0.5">
              <HandArc
                className="scale-[0.84] origin-bottom !pt-2 !pb-1"
                cards={handWithPlayability}
                selectedInstanceId={selectedHandId}
                draggingInstanceId={dragState?.handEntry?.instanceId ?? null}
                cardSize="sm"
                onCardClick={(entry) => {
                  setSelectedHandId((prev) =>
                    prev === entry.instanceId ? null : entry.instanceId,
                  );
                  setStatusMessage(
                    `Selected ${entry.card.name} (${entry.card.cost} Mana). Drag or click the arena to summon.`,
                  );
                }}
                onDragStart={(entry, origin) => {
                  setSelectedHandId(entry.instanceId);
                  setDragState({
                    mode: 'play',
                    origin,
                    target: origin,
                    handEntry: entry,
                  });
                }}
                onDragMove={(entry, point) => {
                  setDragState((prev) =>
                    prev
                      ? { ...prev, target: point }
                      : { mode: 'play', origin: point, target: point, handEntry: entry },
                  );
                }}
                onDragEnd={(entry, point) => {
                  setDragState(null);
                  const dropEl = dropZoneRef.current;
                  const stageEl = stageRef.current;
                  const inDropZone =
                    dropEl &&
                    (() => {
                      const r = dropEl.getBoundingClientRect();
                      return (
                        point.x >= r.left - 36 &&
                        point.x <= r.right + 36 &&
                        point.y >= r.top - 48 &&
                        point.y <= r.bottom + 48
                      );
                    })();
                  const inUpperStage =
                    stageEl &&
                    (() => {
                      const sr = stageEl.getBoundingClientRect();
                      return (
                        point.x >= sr.left &&
                        point.x <= sr.right &&
                        point.y >= sr.top &&
                        point.y <= sr.top + sr.height * 0.74
                      );
                    })();
                  if (inDropZone || inUpperStage) {
                    playCardToBoard(entry);
                  }
                }}
              />
            </div>

            {/* Right-Side Tactile Control Dock: TypeBurstGauge + Mana Tray */}
            <aside className="pointer-events-auto absolute right-3.5 top-1/2 z-20 flex -translate-y-1/2 flex-col items-end gap-2">
              <TypeBurstGauge
                charges={charges}
                active={typeBurstActive}
                onToggle={handleToggleTypeBurst}
              />

              {/* Carved Mana Crystal Plaque */}
              <div
                data-testid="mana-tray"
                className="flex items-center gap-2 rounded-xl border-2 border-[#c9a055] bg-[#362313]/92 px-3 py-1.5 shadow-lg"
              >
                <span className="font-serif text-[11px] font-bold uppercase tracking-wider text-[#f3dfb6]">
                  Mana
                </span>
                <span className="rounded bg-[#1a3e6e] px-2 py-0.5 font-mono text-xs font-extrabold text-[#e7f5ff] border border-[#74c0fc]/70">
                  {mana} / 10
                </span>
              </div>
            </aside>

            {/* Left-Side Tactile Parchment Status Ribbon */}
            <aside
              data-testid="mockup-status-bar"
              className="pointer-events-auto absolute left-3.5 top-1/2 z-20 max-w-[205px] -translate-y-1/2 rounded-xl border-2 border-[#c9a055] bg-[#f4e6ca]/94 px-3 py-2 text-[#2f1e10] shadow-lg"
            >
              <div className="font-serif text-[10px] font-extrabold uppercase tracking-wider text-[#7a4b15]">
                Tabletop Log
              </div>
              <p className="mt-0.5 text-[11px] leading-snug font-medium">
                {statusMessage}
              </p>
            </aside>
          </div>
        </div>
      </div>

      {/* Curved SVG Targeting Arrow (Drag-to-Play, Drag-to-Attack, or Type Burst Hover) */}
      {dragState && (
        <TargetingArrow
          origin={dragState.origin}
          target={dragState.target}
          mode={dragState.mode}
          typeBurstActive={typeBurstActive && charges > 0}
          damagePreview={hoveredPreview}
        />
      )}
      {!dragState && hoverArrowCoords && (
        <TargetingArrow
          origin={hoverArrowCoords.origin}
          target={hoverArrowCoords.target}
          mode="attack"
          typeBurstActive={typeBurstActive && charges > 0}
          damagePreview={hoveredPreview}
        />
      )}

      {/* Hearthstone 5-Card Gacha Pack Opener Modal Overlay */}
      {packModalOpen && (
        <div
          data-testid="pack-opener-modal"
          role="dialog"
          aria-modal="true"
          aria-label="PokeStone 5-Card Gacha Pack Opener"
          className="fixed inset-0 z-50 flex items-center justify-center bg-[#180e07]/82 p-4 backdrop-blur-xs"
        >
          <div className="relative w-full max-w-[1060px]">
            <button
              type="button"
              data-testid="close-pack-modal-btn"
              onClick={() => setPackModalOpen(false)}
              aria-label="Close Pack Opener"
              className="absolute -right-2 -top-3 z-30 flex h-8 w-8 items-center justify-center rounded-full border-2 border-[#f2cf78] bg-[#4a2b14] font-serif text-sm font-bold text-[#fff4d4] shadow-lg transition hover:brightness-115"
            >
              ✕
            </button>
            <PackOpener
              demoMode
              packTitle="Wave 1 Demo Booster Pack"
              onDone={(revealed) => {
                setPacksOpenedCount((prev) => prev + 1);
                setPackModalOpen(false);
                const shinyCount = revealed.filter((c) => c.finish === 'golden').length;
                setStatusMessage(
                  `Demo pack opened! Revealed ${revealed.length} cards (${shinyCount} ★ Shiny).`,
                );
              }}
            />
          </div>
        </div>
      )}
    </main>
  );
};

export default MockupPage;
