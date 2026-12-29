import React, { useEffect, useMemo, useRef, useState } from 'react';
import { matchAudio, type MatchAudioEngine } from '../audio/matchAudio';
import { CardView, type CardViewData } from './CardView';
import { GameIcon } from './GameIcon';
import { PartnerResultSpotlight } from './PartnerCompanion';
import { cardReveal, charge, packBurst, type FxPoint } from '../fx/effects';
import type { FxEngine } from '../fx/fxEngine';
import { FxSurface } from '../fx/FxSurface';
import type { Rarity } from '../assets/manifest';
import './packOpener.css';
import { t } from '../i18n';

export type PackStage = 'sealed' | 'bursting' | 'revealing';

export interface PulledCardMeta {
  card_id: string;
  is_duplicate_refund: boolean;
  refunded_gold: number;
}

export interface PackOpenerProps {
  /**
   * Optional externally supplied cards (5 for a single pack, or `packCount * 5` for mass opening).
   * When omitted, PackOpener generates a local demo 5-card pack without mutating any DB.
   */
  cards?: CardViewData[];
  /** Number of packs bundled into this opening (> 1 activates Hearthstone-style mass pack opening). */
  packCount?: number;
  /** Optional per-card server metadata parallel to `cards` (used for grouping & duplicate refund badges). */
  pulledMeta?: ReadonlyArray<PulledCardMeta>;
  /** Total duplicate auto-refund gold across this opening (shown in mass summary). */
  goldRefunded?: number;
  /** Total Pocket Dust earned across this opening (shown in mass summary). */
  dustEarned?: number;
  packTitle?: string;
  packArtUrl?: string;
  demoMode?: boolean;
  doneLabel?: string;
  /** Optional burst animation duration in ms (defaults to 1100ms). */
  burstDurationMs?: number;
  /** Optional Partner Pokemon shown reacting beside the pack pedestal. */
  partner?: { dexId: number; shiny?: boolean } | null;
  onDone?: (revealedCards: CardViewData[]) => void;
  onOpenAnother?: () => void;
  audio?: MatchAudioEngine;
  className?: string;
}

const DEMO_PACK_POOLS: CardViewData[][] = [
  [
    {
      cardId: 'demo_pack_pikachu',
      name: 'Pikachu',
      dexId: 25,
      heroClass: 'Electric',
      pokemonType: 'Electric',
      kind: 'Minion',
      rarity: 'Common',
      finish: 'normal',
      cost: 2,
      attack: 3,
      health: 2,
      keywords: ['Rush'],
      text: 'Rush. Battlecry: Deal 1 Electric damage to an enemy minion.',
    },
    {
      cardId: 'demo_pack_bulbasaur',
      name: 'Bulbasaur',
      dexId: 1,
      heroClass: 'Grass',
      pokemonType: 'Grass',
      kind: 'Minion',
      rarity: 'Common',
      finish: 'normal',
      cost: 2,
      attack: 2,
      health: 3,
      keywords: ['Taunt'],
      text: 'Taunt. Restore 2 Health to your Hero.',
    },
    {
      cardId: 'demo_pack_alakazam',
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
      text: 'Spell Damage +1. Battlecry: Draw a card.',
    },
    {
      cardId: 'demo_pack_gengar',
      name: 'Gengar',
      dexId: 94,
      heroClass: 'Ghost',
      pokemonType: 'Ghost',
      kind: 'Minion',
      rarity: 'Epic',
      finish: 'golden',
      cost: 5,
      attack: 5,
      health: 4,
      keywords: ['Stealth', 'Deathrattle'],
      text: 'Stealth. Deathrattle: Deal 2 Ghost damage to all enemies.',
    },
    {
      cardId: 'demo_pack_charizard_shiny',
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
  ],
  [
    {
      cardId: 'demo_pack_squirtle',
      name: 'Squirtle',
      dexId: 7,
      heroClass: 'Water',
      pokemonType: 'Water',
      kind: 'Minion',
      rarity: 'Common',
      finish: 'normal',
      cost: 1,
      attack: 1,
      health: 3,
      keywords: ['Taunt'],
      text: 'Taunt. Gains +1 Attack while you control a Water Totem.',
    },
    {
      cardId: 'demo_pack_eevee',
      name: 'Eevee',
      dexId: 133,
      heroClass: 'Neutral',
      pokemonType: 'Normal',
      kind: 'Minion',
      rarity: 'Common',
      finish: 'normal',
      cost: 2,
      attack: 2,
      health: 2,
      keywords: ['Discover'],
      text: 'Battlecry: Discover an Elemental Evolution spell.',
    },
    {
      cardId: 'demo_pack_sylveon',
      name: 'Sylveon',
      dexId: 700,
      heroClass: 'Fairy',
      pokemonType: 'Fairy',
      kind: 'Minion',
      rarity: 'Rare',
      finish: 'golden',
      cost: 4,
      attack: 3,
      health: 5,
      keywords: ['Lifesteal'],
      text: 'Lifesteal. Battlecry: Restore 3 Health to a friendly character.',
    },
    {
      cardId: 'demo_pack_metagross',
      name: 'Metagross',
      dexId: 376,
      heroClass: 'SteelRock',
      pokemonType: 'Steel',
      kind: 'Minion',
      rarity: 'Epic',
      finish: 'normal',
      cost: 6,
      attack: 5,
      health: 7,
      keywords: ['Taunt', 'DivineShield'],
      text: 'Taunt, Divine Shield. Gain 3 Armor when played.',
    },
    {
      cardId: 'demo_pack_mewtwo_shiny',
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
  ],
];

export function generateDemoPack(packIndex = 0): CardViewData[] {
  const pool = DEMO_PACK_POOLS[Math.abs(packIndex) % DEMO_PACK_POOLS.length];
  return pool.map((card, i) => ({
    ...card,
    cardId: `${card.cardId}_p${packIndex}_s${i}`,
  }));
}

const RARITY_GLOW: Record<Rarity, { light: string; badge: string }> = {
  Common: { light: '#f5ecd8', badge: '#6f6252' },
  Rare: { light: '#5bb4ff', badge: '#1b62ab' },
  Epic: { light: '#b08cff', badge: '#6536b8' },
  Legendary: { light: '#ffc233', badge: '#b8690a' },
};

const RARITY_RANK: Record<Rarity, number> = {
  Legendary: 4,
  Epic: 3,
  Rare: 2,
  Common: 1,
};

const RARITY_ORDER: readonly Rarity[] = ['Legendary', 'Epic', 'Rare', 'Common'];

type MassCardFilter = 'all' | Rarity | 'golden';

interface GroupedMassCard {
  key: string;
  baseCardId: string;
  card: CardViewData;
  count: number;
  keptCount: number;
  refundedCount: number;
  refundedGold: number;
}

function highlightExcitementScore(card: CardViewData): number {
  const isGolden = card.finish === 'golden';
  switch (card.rarity) {
    case 'Legendary':
      return isGolden ? 80 : 70;
    case 'Epic':
      return isGolden ? 60 : 50;
    case 'Rare':
      return isGolden ? 40 : 25;
    case 'Common':
      return isGolden ? 30 : 10;
  }
}

export const PackOpener: React.FC<PackOpenerProps> = ({
  cards,
  packCount = 1,
  pulledMeta,
  goldRefunded,
  dustEarned = 0,
  packTitle = t('Core Set Booster Pack'),
  packArtUrl = '/scenes/pack.webp',
  demoMode = false,
  doneLabel = t('Done'),
  burstDurationMs = 1100,
  partner = null,
  onDone,
  onOpenAnother,
  audio = matchAudio,
  className = '',
}) => {
  const [packCycle, setPackCycle] = useState(0);
  const [stage, setStage] = useState<PackStage>('sealed');
  const [revealedIndices, setRevealedIndices] = useState<number[]>([]);
  const [massFilter, setMassFilter] = useState<MassCardFilter>('all');
  const [isDraggingPack, setIsDraggingPack] = useState(false);
  const [isOverPedestal, setIsOverPedestal] = useState(false);
  const [inspected, setInspected] = useState<CardViewData | null>(null);
  const burstTimerRef = useRef<number | null>(null);
  const revealFanfareTimerRef = useRef<number | null>(null);
  const rootRef = useRef<HTMLElement | null>(null);
  const fxRef = useRef<FxEngine | null>(null);

  const isMassOpen = packCount > 1;

  const activeCards = useMemo<CardViewData[]>(() => {
    if (cards && cards.length > 0) {
      return isMassOpen ? cards : cards.slice(0, 5);
    }
    return generateDemoPack(packCycle);
  }, [cards, isMassOpen, packCycle]);

  const massSummary = useMemo(() => {
    const byRarity: Record<Rarity, number> = {
      Legendary: 0,
      Epic: 0,
      Rare: 0,
      Common: 0,
    };
    let goldenCount = 0;
    let derivedRefundGold = 0;
    let bestRarity: Rarity = 'Common';
    let bestGolden = false;
    const groupedMap = new Map<string, GroupedMassCard>();

    for (let idx = 0; idx < activeCards.length; idx += 1) {
      const card = activeCards[idx];
      byRarity[card.rarity] += 1;
      const isGolden = card.finish === 'golden';
      if (isGolden) goldenCount += 1;

      if (
        RARITY_RANK[card.rarity] > RARITY_RANK[bestRarity] ||
        (card.rarity === bestRarity && isGolden && !bestGolden)
      ) {
        bestRarity = card.rarity;
        bestGolden = isGolden;
      }

      const meta = pulledMeta?.[idx];
      const baseCardId = meta?.card_id ?? card.cardId.replace(/_slot_\d+$/, '');
      const isRefund = meta?.is_duplicate_refund ?? false;
      const refundGold = meta?.refunded_gold ?? 0;
      derivedRefundGold += refundGold;

      const key = `${baseCardId}::${card.finish}`;
      const existing = groupedMap.get(key);
      if (existing) {
        existing.count += 1;
        if (isRefund) {
          existing.refundedCount += 1;
          existing.refundedGold += refundGold;
        } else {
          existing.keptCount += 1;
        }
      } else {
        groupedMap.set(key, {
          key,
          baseCardId,
          card,
          count: 1,
          keptCount: isRefund ? 0 : 1,
          refundedCount: isRefund ? 1 : 0,
          refundedGold: refundGold,
        });
      }
    }

    const groupedCards = Array.from(groupedMap.values()).sort((a, b) => {
      const rarityDiff = RARITY_RANK[b.card.rarity] - RARITY_RANK[a.card.rarity];
      if (rarityDiff !== 0) return rarityDiff;
      const goldenDiff = (b.card.finish === 'golden' ? 1 : 0) - (a.card.finish === 'golden' ? 1 : 0);
      if (goldenDiff !== 0) return goldenDiff;
      if (b.card.cost !== a.card.cost) return b.card.cost - a.card.cost;
      return a.card.name.localeCompare(b.card.name);
    });

    const highlightPool = [...groupedCards].sort((a, b) => {
      const scoreDiff = highlightExcitementScore(b.card) - highlightExcitementScore(a.card);
      if (scoreDiff !== 0) return scoreDiff;
      return b.card.cost - a.card.cost;
    });

    const premiumHighlights = highlightPool.filter(
      (entry) => highlightExcitementScore(entry.card) >= 30,
    );
    const highlights = (
      premiumHighlights.length >= 5
        ? premiumHighlights.slice(0, 5)
        : [
            ...premiumHighlights,
            ...highlightPool
              .filter(
                (entry) =>
                  highlightExcitementScore(entry.card) >= 25 &&
                  !premiumHighlights.includes(entry),
              )
              .slice(0, 5 - premiumHighlights.length),
          ]
    ).slice(0, 5);

    return {
      byRarity,
      goldenCount,
      totalRefundGold: goldRefunded ?? derivedRefundGold,
      bestRarity,
      bestGolden,
      groupedCards,
      highlights: highlights.length > 0 ? highlights : highlightPool.slice(0, 5),
    };
  }, [activeCards, pulledMeta, goldRefunded]);

  const filteredMassCards = useMemo(() => {
    if (massFilter === 'all') return massSummary.groupedCards;
    if (massFilter === 'golden') {
      return massSummary.groupedCards.filter((entry) => entry.card.finish === 'golden');
    }
    return massSummary.groupedCards.filter((entry) => entry.card.rarity === massFilter);
  }, [massFilter, massSummary.groupedCards]);

  // The shop may be scrolled down to the buy button when the opening replaces it.
  useEffect(() => {
    rootRef.current?.scrollIntoView({ block: 'start' });
  }, []);

  const flipTimersRef = useRef<number[]>([]);
  const revealedSetRef = useRef<Set<number>>(new Set());
  const [isRevealingAll, setIsRevealingAll] = useState(false);

  const clearFlipTimers = () => {
    for (const id of flipTimersRef.current) {
      window.clearTimeout(id);
    }
    flipTimersRef.current = [];
  };

  useEffect(() => {
    return () => {
      if (burstTimerRef.current !== null) {
        window.clearTimeout(burstTimerRef.current);
      }
      if (revealFanfareTimerRef.current !== null) {
        window.clearTimeout(revealFanfareTimerRef.current);
      }
      clearFlipTimers();
    };
  }, []);

  // Reset reveal state when external cards prop changes
  useEffect(() => {
    if (cards && cards.length > 0) {
      clearFlipTimers();
      revealedSetRef.current.clear();
      setIsRevealingAll(false);
      setStage('sealed');
      setRevealedIndices([]);
      setMassFilter('all');
      setInspected(null);
    }
  }, [cards]);

  const pointOf = (el: Element | null | undefined): FxPoint | null => {
    const root = rootRef.current?.getBoundingClientRect();
    if (!root || !el) return null;
    const r = el.getBoundingClientRect();
    return { x: r.left + r.width / 2 - root.left, y: r.top + r.height / 2 - root.top };
  };

  const playMassBurstCelebration = (altar: FxPoint | null) => {
    if (!isMassOpen) return;
    if (altar && fxRef.current) {
      if (massSummary.bestRarity === 'Legendary' || massSummary.bestGolden) {
        cardReveal(fxRef.current, altar, massSummary.bestRarity, massSummary.bestGolden);
      }
    }
    if (massSummary.bestRarity !== 'Common' || massSummary.bestGolden) {
      if (burstDurationMs <= 0) {
        audio.playPackReveal(massSummary.bestRarity, massSummary.bestGolden);
      } else {
        revealFanfareTimerRef.current = window.setTimeout(() => {
          audio.playPackReveal(massSummary.bestRarity, massSummary.bestGolden);
          revealFanfareTimerRef.current = null;
        }, 160);
      }
    }
  };

  const triggerOpenPack = () => {
    if (stage !== 'sealed') return;
    setIsDraggingPack(false);
    setIsOverPedestal(false);
    const altar = pointOf(rootRef.current?.querySelector('[data-testid="pack-pedestal"]'));
    if (altar && fxRef.current) charge(fxRef.current, altar, burstDurationMs / 1000);
    setStage('bursting');
    if (burstTimerRef.current !== null) {
      window.clearTimeout(burstTimerRef.current);
    }
    if (revealFanfareTimerRef.current !== null) {
      window.clearTimeout(revealFanfareTimerRef.current);
      revealFanfareTimerRef.current = null;
    }
    if (burstDurationMs <= 0) {
      audio.playPackBurst();
      playMassBurstCelebration(altar);
      setStage('revealing');
      return;
    }
    audio.playPackCharge(burstDurationMs / 1000);
    burstTimerRef.current = window.setTimeout(() => {
      audio.playPackBurst();
      setStage('revealing');
      burstTimerRef.current = null;
      if (altar && fxRef.current) packBurst(fxRef.current, altar);
      playMassBurstCelebration(altar);
      rootRef.current?.animate(
        [12, -10, 8, -5, 3, 0].map((x, i) => ({ transform: `translate(${x}px, ${i % 2 ? x / 2 : -x / 2}px)` })),
        { duration: 380 },
      );
    }, burstDurationMs);
  };

  const handleFlipCard = (index: number) => {
    if (stage !== 'revealing' || revealedSetRef.current.has(index)) return;
    const card = activeCards[index];
    if (!card) return;
    revealedSetRef.current.add(index);
    const at = pointOf(rootRef.current?.querySelector(`[data-testid="pack-card-back-${index}"]`));
    audio.playPackReveal(card.rarity, card.finish === 'golden');
    if (at && fxRef.current) cardReveal(fxRef.current, at, card.rarity, card.finish === 'golden');
    setRevealedIndices((prev) => (prev.includes(index) ? prev : [...prev, index]));
  };

  const handleFlipAll = () => {
    if (isRevealingAll) return;
    const hidden = activeCards
      .map((_, index) => index)
      .filter((i) => !revealedSetRef.current.has(i));
    if (hidden.length === 0) return;
    setIsRevealingAll(true);
    hidden.forEach((index, order) => {
      const id = window.setTimeout(() => handleFlipCard(index), order * 130);
      flipTimersRef.current.push(id);
    });
  };

  const allRevealed =
    stage === 'revealing' &&
    activeCards.length > 0 &&
    (isMassOpen || revealedIndices.length === activeCards.length);

  const handleDoneClick = () => {
    if (!allRevealed) return;
    audio.playPackClaim();
    onDone?.(activeCards);
  };

  const handleResetDemoPack = () => {
    audio.playPackGrab();
    clearFlipTimers();
    revealedSetRef.current.clear();
    setIsRevealingAll(false);
    if (burstTimerRef.current !== null) {
      window.clearTimeout(burstTimerRef.current);
      burstTimerRef.current = null;
    }
    if (revealFanfareTimerRef.current !== null) {
      window.clearTimeout(revealFanfareTimerRef.current);
      revealFanfareTimerRef.current = null;
    }
    setRevealedIndices([]);
    setStage('sealed');
    if (onOpenAnother) {
      onOpenAnother();
    } else {
      setPackCycle((prev) => prev + 1);
    }
  };

  const stackBackLayers = isMassOpen ? Math.min(3, packCount - 1) : 0;

  return (
    <section
      ref={rootRef}
      data-testid="pack-opener"
      data-stage={stage}
      data-mass={isMassOpen ? 'true' : 'false'}
      data-pack-count={packCount}
      data-revealed-count={isMassOpen ? (stage === 'revealing' ? activeCards.length : 0) : revealedIndices.length}
      className={['pk-pack-chamber relative flex w-full flex-col items-center overflow-hidden px-4 py-5', className]
        .filter(Boolean)
        .join(' ')}
    >
      <header className="relative z-10 flex shrink-0 flex-wrap items-center justify-center gap-x-12 gap-y-2">
        <h2 className="pk-ribbon">
          {isMassOpen ? `${packTitle} ×${packCount}` : packTitle}
        </h2>
        <span data-testid="pack-reveal-counter" className="pk-gold-text text-[22px]">
          {isMassOpen
            ? t('{0} Packs · {1} Cards', packCount, activeCards.length)
            : `${revealedIndices.length} / ${activeCards.length}`}
        </span>
        {demoMode && (
          <span data-testid="pack-demo-badge" className="text-[17px] font-semibold text-[#ffe6b4]">{t('Demo pack')}</span>
        )}
      </header>

      <div className="relative flex min-h-[320px] w-full flex-1 flex-col items-center justify-center py-3">
        {partner && (
          <div className="pointer-events-none absolute bottom-2 left-3 z-20 hidden sm:block">
            {(() => {
              const revealedCards = isMassOpen
                ? activeCards
                : revealedIndices.map((idx) => activeCards[idx]).filter(Boolean);
              const hasTopPull = revealedCards.some(
                (c) => c.rarity === 'Legendary' || c.finish === 'golden',
              );
              const hasEpic = revealedCards.some((c) => c.rarity === 'Epic');
              const mood =
                stage === 'bursting'
                  ? 'excited'
                  : stage === 'revealing' && hasTopPull
                    ? 'victory'
                    : stage === 'revealing' && hasEpic
                      ? 'excited'
                      : 'curious';
              const caption =
                stage === 'sealed'
                  ? t('What is inside?')
                  : stage === 'bursting'
                    ? t('Here it comes!')
                    : hasTopPull
                      ? t('Whoa! Amazing pull!')
                      : hasEpic
                        ? t('Awesome find!')
                        : t('Flip the cards!');
              return (
                <PartnerResultSpotlight
                  dexId={partner.dexId}
                  shiny={Boolean(partner.shiny)}
                  mood={mood}
                  caption={caption}
                  size={84}
                  testId="pack-partner-companion"
                />
              );
            })()}
          </div>
        )}
        {(stage === 'sealed' || stage === 'bursting') && (
          <div
            data-testid={stage === 'bursting' ? 'pack-burst-vfx' : undefined}
            className="pk-opening flex w-full max-w-3xl flex-col items-center justify-around gap-8 sm:flex-row"
            data-bursting={stage === 'bursting' ? 'true' : 'false'}
            style={{ '--burst-ms': `${burstDurationMs}ms` } as React.CSSProperties}
          >
            <button
              type="button"
              data-testid="sealed-pack"
              disabled={stage === 'bursting'}
              draggable
              onDragStart={(e) => {
                audio.playPackGrab();
                setIsDraggingPack(true);
                e.dataTransfer?.setData('text/plain', 'pokestone-booster-pack');
              }}
              onDragEnd={() => {
                setIsDraggingPack(false);
                setIsOverPedestal(false);
              }}
              onClick={triggerOpenPack}
              aria-label={
                isMassOpen
                  ? t('Open {0} sealed Pokestone booster packs', packCount)
                  : t('Open sealed Pokestone booster pack')
              }
              className={`pk-sealed-pack relative z-10 cursor-grab active:cursor-grabbing ${isDraggingPack ? 'opacity-60' : ''}`}
            >
              {isMassOpen ? (
                <span className="pk-pack-stack" data-testid="mass-pack-stack">
                  {Array.from({ length: stackBackLayers }, (_, idx) => (
                    <img
                      key={idx}
                      src={packArtUrl}
                      alt=""
                      aria-hidden="true"
                      draggable={false}
                      className={`pk-pack-stack__layer pk-pack-stack__layer--${stackBackLayers - idx} h-[min(43vh,400px)]`}
                    />
                  ))}
                  <img
                    src={packArtUrl}
                    alt=""
                    draggable={false}
                    className="pk-pack-stack__front h-[min(43vh,400px)]"
                  />
                  <span data-testid="mass-pack-count-badge" className="pk-pack-stack__count">
                    ×{packCount}
                  </span>
                </span>
              ) : (
                <img src={packArtUrl} alt="" draggable={false} className="h-[min(43vh,400px)]" />
              )}
            </button>

            <div
              data-testid="pack-pedestal"
              data-over={isOverPedestal ? 'true' : 'false'}
              role="button"
              tabIndex={0}
              aria-label={t('Pack opening altar')}
              onClick={triggerOpenPack}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  triggerOpenPack();
                }
              }}
              onDragOver={(e) => {
                e.preventDefault();
                setIsOverPedestal(true);
              }}
              onDragLeave={() => setIsOverPedestal(false)}
              onDrop={(e) => {
                e.preventDefault();
                triggerOpenPack();
              }}
              className="pk-altar"
            >
              <span className="pk-title relative text-[25px] leading-tight">
                {stage === 'bursting'
                  ? ''
                  : isOverPedestal
                    ? t('Release!')
                    : isMassOpen
                      ? t('Drop {0} packs here', packCount)
                      : t('Drop the pack here')}
              </span>
            </div>
          </div>
        )}

        {stage === 'revealing' && !isMassOpen && (
          <div
            data-testid="pack-cards-grid"
            className="grid w-full max-w-[1120px] grid-cols-3 place-items-center gap-x-2 gap-y-5 lg:grid-cols-5"
          >
            {activeCards.map((card, idx) => {
              const isRevealed = revealedIndices.includes(idx);
              const glow = RARITY_GLOW[card.rarity];
              const isGolden = card.finish === 'golden';
              const showSparkle =
                isRevealed && (isGolden || card.rarity === 'Legendary' || card.rarity === 'Epic');

              return (
                <div
                  key={card.cardId}
                  data-testid={`pack-slot-${idx}`}
                  data-revealed={isRevealed ? 'true' : 'false'}
                  data-rarity={card.rarity}
                  data-finish={card.finish}
                  className="pk-pack-slot relative flex flex-col items-center gap-4"
                  style={{ '--slot': idx } as React.CSSProperties}
                >
                  {isRevealed && (
                    <div
                      data-testid={`pack-rarity-pillar-${idx}`}
                      data-rarity={card.rarity}
                      className="pk-rarity-pillar absolute -inset-x-5 -bottom-1 -top-8"
                      style={{ background: `radial-gradient(ellipse, ${glow.light} 30%, transparent 70%)` }}
                      aria-hidden="true"
                    />
                  )}

                  <div className="pk-flip-scene relative z-10 h-[268px] w-[184px]">
                    <div className={`pk-flip-card h-full w-full ${isRevealed ? 'pk-is-flipped' : ''}`}>
                      <button
                        type="button"
                        data-testid={`pack-card-back-${idx}`}
                        data-rarity={card.rarity}
                        aria-label={t('Reveal card {0}', idx + 1)}
                        disabled={isRevealed}
                        onClick={() => handleFlipCard(idx)}
                        className={[
                          'pk-flip-face pk-card-back absolute inset-0 h-full w-full cursor-pointer rounded-[18px]',
                          `pk-aura-${card.rarity}`,
                          isRevealed ? 'pointer-events-none' : '',
                        ].join(' ')}
                        style={{ '--glow': glow.light } as React.CSSProperties}
                      />
                      <div
                        data-testid={`pack-card-front-${idx}`}
                        className="pk-flip-face pk-flip-face-front absolute inset-0"
                      >
                        <CardView
                          card={card}
                          size="md"
                          hoverable={false}
                          className="cursor-zoom-in"
                          onClick={() => {
                            audio.playCardFlip();
                            setInspected(card);
                          }}
                        />
                      </div>
                    </div>
                  </div>

                  {showSparkle && (
                    <div
                      data-testid={`pack-sparkle-${idx}`}
                      className="pointer-events-none absolute inset-0 z-20"
                      style={{ color: glow.light }}
                      aria-hidden="true"
                    >
                      <GameIcon name="power" className="pk-sparkle-star absolute -right-2 -top-3 h-8 w-8" />
                      <GameIcon name="power" className="pk-sparkle-star absolute -left-3 bottom-14 h-6 w-6 [animation-delay:0.7s]" />
                    </div>
                  )}

                  <div className="relative z-10 flex h-8 items-center">
                    {isRevealed && (
                      <span
                        data-testid={`pack-reveal-badge-${idx}`}
                        className="pk-title rounded-lg px-4 py-0.5 text-[18px] shadow-[0_0_0_2px_#1f1005]"
                        style={{ backgroundColor: glow.badge }}
                      >
                        {isGolden ? t('Shiny {0}', t(card.rarity)) : t(card.rarity)}
                      </span>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}

        {stage === 'revealing' && isMassOpen && (
          <div
            data-testid="mass-pack-results"
            className="flex w-full max-w-[1180px] flex-col gap-5"
          >
            <div
              data-testid="mass-pack-summary"
              className="pk-socket mx-auto flex w-full flex-wrap items-center justify-center gap-x-6 gap-y-2 px-5 py-3 text-[16px] font-semibold"
            >
              {RARITY_ORDER.map((rarity) => {
                const count = massSummary.byRarity[rarity];
                if (count <= 0) return null;
                return (
                  <span
                    key={rarity}
                    data-testid={`mass-summary-${rarity}`}
                    className="inline-flex items-center gap-2 tabular-nums"
                  >
                    <span
                      className="pk-rarity-gem"
                      style={{ backgroundColor: RARITY_GLOW[rarity].light }}
                      aria-hidden="true"
                    />
                    <span>{t(rarity)}</span>
                    <strong className="font-[family-name:var(--pk-display)] text-[19px] text-[#fff6df]">
                      {count}
                    </strong>
                  </span>
                );
              })}
              {massSummary.goldenCount > 0 && (
                <span
                  data-testid="mass-summary-golden"
                  className="inline-flex items-center gap-1.5 text-[#ffdd72] tabular-nums"
                >
                  <GameIcon name="power" className="h-4 w-4" />
                  <span>{t('Golden')}</span>
                  <strong className="font-[family-name:var(--pk-display)] text-[19px]">
                    {massSummary.goldenCount}
                  </strong>
                </span>
              )}
              {massSummary.totalRefundGold > 0 && (
                <span
                  data-testid="mass-summary-refund"
                  className="inline-flex items-center gap-1.5 text-[#ffdd72] tabular-nums"
                >
                  <span className="pk-coin !h-5 !w-5" aria-hidden="true" />
                  <strong className="font-[family-name:var(--pk-display)] text-[18px]">
                    +{massSummary.totalRefundGold} G
                  </strong>
                </span>
              )}
              {dustEarned > 0 && (
                <span
                  data-testid="mass-summary-dust"
                  className="inline-flex items-center gap-1.5 text-[#9fd8ff] tabular-nums"
                >
                  <span className="pk-dust !h-5 !w-5" aria-hidden="true" />
                  <strong className="font-[family-name:var(--pk-display)] text-[18px]">
                    +{dustEarned} {t('Dust')}
                  </strong>
                </span>
              )}
            </div>

            <section data-testid="mass-pack-highlights" className="flex flex-col items-center gap-3">
              <h3 className="pk-title text-[22px] leading-none">{t('Highlights')}</h3>
              <div className="flex flex-wrap items-start justify-center gap-5">
                {massSummary.highlights.map((entry, idx) => {
                  const glow = RARITY_GLOW[entry.card.rarity];
                  const isGolden = entry.card.finish === 'golden';
                  const showSparkle =
                    isGolden ||
                    entry.card.rarity === 'Legendary' ||
                    entry.card.rarity === 'Epic';
                  return (
                    <div
                      key={entry.key}
                      data-testid={`mass-highlight-${idx}`}
                      data-rarity={entry.card.rarity}
                      data-finish={entry.card.finish}
                      className="pk-pack-slot relative flex flex-col items-center gap-2.5"
                      style={{ '--slot': idx } as React.CSSProperties}
                    >
                      <div
                        className="pk-rarity-pillar absolute -inset-x-4 -bottom-1 -top-6"
                        style={{
                          background: `radial-gradient(ellipse, ${glow.light} 28%, transparent 70%)`,
                        }}
                        aria-hidden="true"
                      />
                      <button
                        type="button"
                        onClick={() => {
                          audio.playCardFlip();
                          setInspected(entry.card);
                        }}
                        className="pk-mass-card-btn relative z-10 cursor-zoom-in"
                        aria-label={entry.card.name}
                      >
                        <CardView card={entry.card} size="sm" hoverable={false} />
                        {entry.count > 1 && (
                          <span className="pk-mass-qty-tag">×{entry.count}</span>
                        )}
                      </button>
                      {showSparkle && (
                        <div
                          className="pointer-events-none absolute inset-0 z-20"
                          style={{ color: glow.light }}
                          aria-hidden="true"
                        >
                          <GameIcon name="power" className="pk-sparkle-star absolute -right-2 -top-2 h-7 w-7" />
                          <GameIcon
                            name="power"
                            className="pk-sparkle-star absolute -left-2 bottom-10 h-5 w-5 [animation-delay:0.7s]"
                          />
                        </div>
                      )}
                      <span
                        className="pk-title relative z-10 rounded-lg px-3 py-0.5 text-[15px] shadow-[0_0_0_2px_#1f1005]"
                        style={{ backgroundColor: glow.badge }}
                      >
                        {isGolden ? t('Shiny {0}', t(entry.card.rarity)) : t(entry.card.rarity)}
                      </span>
                    </div>
                  );
                })}
              </div>
            </section>

            <section
              data-testid="mass-pack-all-cards"
              className="pk-socket flex flex-col gap-3 px-4 py-4"
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <h3 className="pk-title text-[20px] leading-none">
                  {t('All Cards ({0})', activeCards.length)}
                </h3>
                <div
                  role="group"
                  aria-label={t('Filter pulled cards')}
                  className="flex flex-wrap items-center gap-1"
                >
                  <button
                    type="button"
                    data-testid="mass-filter-all"
                    aria-pressed={massFilter === 'all'}
                    onClick={() => {
                      audio.playUiSelect();
                      setMassFilter('all');
                    }}
                    className="pk-tab !min-h-[34px] !px-3 !py-1 !text-[14px]"
                  >
                    {t('All')} ({activeCards.length})
                  </button>
                  {RARITY_ORDER.map((rarity) => {
                    const count = massSummary.byRarity[rarity];
                    if (count <= 0) return null;
                    return (
                      <button
                        key={rarity}
                        type="button"
                        data-testid={`mass-filter-${rarity}`}
                        aria-pressed={massFilter === rarity}
                        onClick={() => {
                          audio.playUiSelect();
                          setMassFilter(rarity);
                        }}
                        className="pk-tab !min-h-[34px] !px-3 !py-1 !text-[14px]"
                      >
                        {t(rarity)} ({count})
                      </button>
                    );
                  })}
                  {massSummary.goldenCount > 0 && (
                    <button
                      type="button"
                      data-testid="mass-filter-golden"
                      aria-pressed={massFilter === 'golden'}
                      onClick={() => {
                        audio.playUiSelect();
                        setMassFilter('golden');
                      }}
                      className="pk-tab !min-h-[34px] !px-3 !py-1 !text-[14px]"
                    >
                      {t('Golden ({0})', massSummary.goldenCount)}
                    </button>
                  )}
                </div>
              </div>

              <div
                data-testid="mass-pack-cards-grid"
                className="pk-scroll grid max-h-[360px] grid-cols-2 place-items-center gap-x-3 gap-y-4 overflow-y-auto py-1 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6"
              >
                {filteredMassCards.map((entry) => (
                  <div
                    key={entry.key}
                    data-testid={`mass-card-${entry.baseCardId}-${entry.card.finish}`}
                    data-rarity={entry.card.rarity}
                    data-finish={entry.card.finish}
                    data-count={entry.count}
                    className="flex flex-col items-center gap-1.5"
                  >
                    <button
                      type="button"
                      onClick={() => {
                        audio.playCardFlip();
                        setInspected(entry.card);
                      }}
                      className="pk-mass-card-btn relative cursor-zoom-in"
                      aria-label={entry.card.name}
                    >
                      <CardView card={entry.card} size="sm" hoverable={false} />
                      {entry.count > 1 && (
                        <span className="pk-mass-qty-tag">×{entry.count}</span>
                      )}
                      {entry.refundedGold > 0 && (
                        <span className="pk-mass-refund-tag">+{entry.refundedGold}G</span>
                      )}
                    </button>
                  </div>
                ))}
              </div>
            </section>
          </div>
        )}
      </div>

      <FxSurface
        onReady={(fx) => {
          fxRef.current = fx;
        }}
        className="z-[15]"
      />

      {inspected && (
        <div
          ref={(el) => el?.focus()}
          data-testid="pack-card-inspect"
          role="dialog"
          aria-label={inspected.name}
          tabIndex={-1}
          onClick={() => {
            audio.playCardFlip();
            setInspected(null);
          }}
          onKeyDown={(e) => {
            if (e.key === 'Escape') {
              audio.playCardFlip();
              setInspected(null);
            }
          }}
          className="pk-inspect absolute inset-0 z-30 flex cursor-zoom-out items-center justify-center bg-black/75 outline-none"
        >
          <CardView card={inspected} size="lg" hoverable={false} />
        </div>
      )}

      <footer className="relative z-20 flex min-h-[54px] w-full items-center justify-center gap-4">
        {stage === 'revealing' && !isMassOpen && !allRevealed && (
          <>
            <span className="pk-title absolute whitespace-nowrap text-[21px] max-sm:hidden">
              {t('Turn over every card')}
            </span>
            {/* Away from the Done button, so a double click cannot close the pack unseen */}
            <div className="absolute right-6">
              <button
                type="button"
                data-testid="pack-reveal-all-button"
                disabled={isRevealingAll}
                onClick={handleFlipAll}
                className="pk-btn whitespace-nowrap text-[20px] disabled:opacity-50"
              >
                {t('Reveal All')}
              </button>
            </div>
          </>
        )}
        {demoMode && allRevealed && (
          <button
            type="button"
            data-testid="pack-open-another-button"
            onClick={handleResetDemoPack}
            className="pk-btn pk-btn--stone"
          >{t('Open Another Pack')}</button>
        )}
        <button
          type="button"
          data-testid="pack-done-button"
          disabled={!allRevealed}
          onClick={handleDoneClick}
          className={`pk-btn min-w-[200px] text-[20px] ${allRevealed ? '' : 'invisible'}`}
        >
          {doneLabel}
        </button>
      </footer>
    </section>
  );
};

export default PackOpener;
