import React, { useMemo, useRef, useState } from 'react';
import { HandArc, type HandCardEntry, type ScreenPoint } from './HandArc';
import { MinionToken, type MinionTokenData } from './MinionToken';
import { TargetingArrow } from './TargetingArrow';
import { TypeBurstGauge } from './TypeBurstGauge';
import { calculateTypeDamage, type TypeDamagePreview } from './typeEffectiveness';
import type { CardViewData } from './CardView';

const SHOWCASE_HAND: HandCardEntry[] = [
  {
    instanceId: 'hand-1',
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
      health: 1,
      keywords: ['Battlecry'],
      text: 'Battlecry: Deal 1 Fire damage to a random enemy.',
    },
  },
  {
    instanceId: 'hand-2',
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
    instanceId: 'hand-3',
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
    instanceId: 'hand-4',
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
    instanceId: 'hand-5',
    playable: false,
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

const ENEMY_MINIONS: MinionTokenData[] = [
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

const FRIENDLY_MINIONS: MinionTokenData[] = [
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

export const CardsShowcase: React.FC = () => {
  const [charges, setCharges] = useState<number>(2);
  const [typeBurstActive, setTypeBurstActive] = useState<boolean>(false);
  const [selectedAttackerId, setSelectedAttackerId] = useState<string>('ally-charizard');
  const [hoveredEnemyId, setHoveredEnemyId] = useState<string | null>(null);
  const [selectedHandId, setSelectedHandId] = useState<string | null>(null);
  const [statusNote, setStatusNote] = useState<string>(
    'Arm Type Burst (2 charges) and hover an enemy minion to preview x2 / x0.5 / x0 multipliers.',
  );

  const [dragState, setDragState] = useState<{
    mode: 'attack' | 'play';
    origin: ScreenPoint;
    target: ScreenPoint;
    draggingHandId?: string;
    attackerCard?: CardViewData;
  } | null>(null);

  const attackerRefs = useRef<Record<string, HTMLDivElement | null>>({});
  const enemyRefs = useRef<Record<string, HTMLDivElement | null>>({});

  const activeAttacker = useMemo(
    () =>
      FRIENDLY_MINIONS.find((m) => m.entityId === selectedAttackerId) ??
      FRIENDLY_MINIONS[0],
    [selectedAttackerId],
  );

  const getPreviewForEnemy = (enemy: MinionTokenData): TypeDamagePreview | null => {
    if (!typeBurstActive || charges <= 0) {
      return null;
    }
    const baseAttack = dragState?.attackerCard?.attack ?? activeAttacker.attack;
    const attackType =
      dragState?.attackerCard?.pokemonType ?? activeAttacker.pokemonType;
    return calculateTypeDamage(baseAttack, attackType, enemy.pokemonType, 0);
  };

  const hoveredEnemy = useMemo(
    () => ENEMY_MINIONS.find((m) => m.entityId === hoveredEnemyId) ?? null,
    [hoveredEnemyId],
  );

  const hoveredPreview = hoveredEnemy ? getPreviewForEnemy(hoveredEnemy) : null;

  const hoverArrowCoords = useMemo(() => {
    if (!hoveredEnemy || !typeBurstActive || charges <= 0 || dragState) {
      return null;
    }
    const fromEl = attackerRefs.current[activeAttacker.entityId];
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
  }, [activeAttacker.entityId, charges, dragState, hoveredEnemy, typeBurstActive]);

  const handleToggleTypeBurst = () => {
    if (charges <= 0) return;
    setTypeBurstActive((prev) => {
      const next = !prev;
      setStatusNote(
        next
          ? `Type Burst ARMED (${charges}/2 charges). Hover or click an enemy to preview & strike!`
          : 'Type Burst disarmed. Neutral Hearthstone combat rules active.',
      );
      return next;
    });
  };

  const handleStrikeEnemy = (enemy: MinionTokenData) => {
    if (typeBurstActive && charges > 0) {
      const preview = calculateTypeDamage(
        activeAttacker.attack,
        activeAttacker.pokemonType,
        enemy.pokemonType,
      );
      const nextCharges = Math.max(0, charges - 1);
      setCharges(nextCharges);
      setTypeBurstActive(false);
      setStatusNote(
        `${activeAttacker.name} (${activeAttacker.pokemonType}) struck ${enemy.name} (${enemy.pokemonType}) for ${preview.finalDamage} DMG (${preview.multiplierLabel} ${preview.label}). Charges left: ${nextCharges}/2.`,
      );
    } else {
      setStatusNote(
        `${activeAttacker.name} struck ${enemy.name} for ${activeAttacker.attack} neutral damage.`,
      );
    }
  };

  const handleMinionPointerDown = (
    minion: MinionTokenData,
    e: React.PointerEvent<HTMLDivElement>,
  ) => {
    setSelectedAttackerId(minion.entityId);
    const rect = e.currentTarget.getBoundingClientRect();
    const origin = {
      x: rect.left + rect.width / 2,
      y: rect.top + rect.height / 2,
    };
    setDragState({
      mode: 'attack',
      origin,
      target: { x: e.clientX, y: e.clientY },
    });

    const onMove = (ev: PointerEvent) => {
      setDragState((prev) =>
        prev ? { ...prev, target: { x: ev.clientX, y: ev.clientY } } : null,
      );
    };
    const onUp = () => {
      setDragState(null);
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  };

  return (
    <div
      data-testid="cards-showcase"
      className="hs-tavern-table relative flex h-screen w-screen flex-col justify-between overflow-hidden px-5 py-2.5 text-[#f9ebd0]"
    >
      {/* Top Carved Bronze Header Bar */}
      <header className="mx-auto flex w-full max-w-6xl items-center justify-between rounded-xl border-2 border-[#b88f4a] bg-[#2e1b0d]/90 px-4 py-1.5 shadow-[0_6px_16px_rgba(14,7,2,0.65)]">
        <div className="flex items-center gap-3">
          <span className="rounded-md border border-[#e6be6c] bg-[#6e3b14] px-2.5 py-0.5 font-serif text-xs font-bold uppercase tracking-wider text-[#fff2c2]">
            Pokestone · Tavern Card Anatomy
          </span>
          <h1 className="font-serif text-base font-bold tracking-wide text-[#fff7e2]">
            Normal &amp; Golden (Shiny) Cards · Sculpted Tokens · 2-Charge Type Burst
          </h1>
        </div>
        <div className="flex items-center gap-2 text-xs">
          <span
            data-testid="showcase-status"
            className="max-w-md truncate font-serif text-[#ead6b0]"
          >
            {statusNote}
          </span>
          <button
            type="button"
            data-testid="reset-charges-btn"
            onClick={() => {
              setCharges(2);
              setTypeBurstActive(false);
              setStatusNote('Type Burst charges restored to 2/2.');
            }}
            className="rounded border border-[#c7a158] bg-[#4f3117] px-2.5 py-1 font-serif text-[11px] font-bold text-[#fcebc8] hover:bg-[#664020]"
          >
            Reset Charges
          </button>
        </div>
      </header>

      {/* Center 16:9 Hearthstone Sculpted Board Felt */}
      <main className="mx-auto my-1.5 flex w-full max-w-6xl flex-1 items-center justify-between gap-4">
        <div className="hs-board-felt relative flex h-full w-full flex-col justify-between rounded-[24px] border-[4px] border-[#8c6430] px-8 py-2.5">
          {/* Enemy Minion Row */}
          <section
            aria-label="Enemy Battlefield"
            className="flex items-center justify-center gap-7 pt-5"
          >
            {ENEMY_MINIONS.map((enemy) => {
              const isHovered = hoveredEnemyId === enemy.entityId;
              const preview = isHovered ? getPreviewForEnemy(enemy) : null;
              return (
                <div
                  key={enemy.entityId}
                  ref={(el) => {
                    enemyRefs.current[enemy.entityId] = el;
                  }}
                >
                  <MinionToken
                    minion={enemy}
                    damagePreview={preview}
                    targeted={isHovered && Boolean(preview)}
                    onMouseEnter={() => setHoveredEnemyId(enemy.entityId)}
                    onMouseLeave={() =>
                      setHoveredEnemyId((prev) =>
                        prev === enemy.entityId ? null : prev,
                      )
                    }
                    onClick={() => handleStrikeEnemy(enemy)}
                  />
                </div>
              );
            })}
          </section>

          {/* Carved Board Midline Divider */}
          <div className="mx-auto flex w-4/5 items-center gap-3 opacity-70">
            <div className="h-[2px] flex-1 bg-gradient-to-r from-transparent via-[#6e4c23] to-transparent" />
            <span className="font-serif text-[11px] font-bold uppercase tracking-[0.2em] text-[#593a17]">
              Active Striker: {activeAttacker.name} ({activeAttacker.pokemonType} ·{' '}
              {activeAttacker.attack} ATK)
            </span>
            <div className="h-[2px] flex-1 bg-gradient-to-r from-transparent via-[#6e4c23] to-transparent" />
          </div>

          {/* Friendly Minion Row + Right Rail Type Burst Gauge */}
          <section
            aria-label="Friendly Battlefield"
            className="relative flex items-center justify-center gap-8 pb-1"
          >
            {FRIENDLY_MINIONS.map((ally) => (
              <div
                key={ally.entityId}
                ref={(el) => {
                  attackerRefs.current[ally.entityId] = el;
                }}
              >
                <MinionToken
                  minion={ally}
                  highlighted={selectedAttackerId === ally.entityId}
                  onClick={() => {
                    setSelectedAttackerId(ally.entityId);
                    setStatusNote(
                      `Selected ${ally.name} (${ally.pokemonType}, ${ally.attack} ATK) as active striker.`,
                    );
                  }}
                  onPointerDown={handleMinionPointerDown}
                />
              </div>
            ))}

            {/* 2-Charge Type Effectiveness Gauge */}
            <div className="absolute right-0 top-1/2 -translate-y-1/2 flex flex-col items-end gap-2">
              <TypeBurstGauge
                charges={charges}
                active={typeBurstActive}
                onToggle={handleToggleTypeBurst}
              />
              <button
                type="button"
                data-testid="consume-charge-btn"
                disabled={charges <= 0}
                onClick={() => {
                  if (charges <= 0) return;
                  const next = Math.max(0, charges - 1);
                  setCharges(next);
                  if (next === 0) {
                    setTypeBurstActive(false);
                  }
                  setStatusNote(`Consumed 1 Type Burst charge (${next}/2 remaining).`);
                }}
                className="rounded-md border border-[#b58c49] bg-[#4a2d15] px-2.5 py-1 font-serif text-[11px] font-bold text-[#f7e3bd] shadow hover:bg-[#5e3a1b] disabled:cursor-not-allowed disabled:opacity-45"
              >
                Spend 1 Charge (Test)
              </button>
            </div>
          </section>
        </div>
      </main>

      {/* Bottom Fanned Hearthstone Hand Arc */}
      <footer className="mx-auto w-full max-w-6xl pb-2">
        <HandArc
          cards={SHOWCASE_HAND}
          cardSize="sm"
          className="!pt-3 !pb-3"
          selectedInstanceId={selectedHandId}
          draggingInstanceId={dragState?.draggingHandId ?? null}
          onCardClick={(entry) => {
            setSelectedHandId((prev) =>
              prev === entry.instanceId ? null : entry.instanceId,
            );
          }}
          onDragStart={(entry, origin) => {
            setDragState({
              mode: 'play',
              origin,
              target: origin,
              draggingHandId: entry.instanceId,
              attackerCard: entry.card,
            });
          }}
          onDragMove={(_, point) => {
            setDragState((prev) => (prev ? { ...prev, target: point } : null));
          }}
          onDragEnd={(entry) => {
            setDragState(null);
            setStatusNote(`Released ${entry.card.name} (${entry.card.finish}) onto board.`);
          }}
        />
      </footer>

      {/* Live Curved SVG Targeting Arrow */}
      {dragState && (
        <TargetingArrow
          origin={dragState.origin}
          target={dragState.target}
          mode={dragState.mode}
          typeBurstActive={typeBurstActive}
          damagePreview={hoveredPreview}
        />
      )}
      {!dragState && hoverArrowCoords && (
        <TargetingArrow
          origin={hoverArrowCoords.origin}
          target={hoverArrowCoords.target}
          mode="attack"
          typeBurstActive={typeBurstActive}
          damagePreview={hoveredPreview}
        />
      )}
    </div>
  );
};
