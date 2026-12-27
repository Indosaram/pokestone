import React, { useEffect, useMemo, useRef, useState } from 'react';
import { CardView, type CardViewData } from './CardView';
import type { Rarity } from '../assets/manifest';
import './packOpener.css';

export type PackStage = 'sealed' | 'bursting' | 'revealing';

export interface PackOpenerProps {
  /**
   * Optional externally supplied 5-card pack (for production ShopPage in Todo 17).
   * When omitted, PackOpener generates a local demo 5-card pack without mutating any DB.
   */
  cards?: CardViewData[];
  packTitle?: string;
  demoMode?: boolean;
  doneLabel?: string;
  /** Optional burst animation duration in ms (defaults to 340ms). */
  burstDurationMs?: number;
  onDone?: (revealedCards: CardViewData[]) => void;
  onOpenAnother?: () => void;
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

const RARITY_PILLAR_STYLES: Record<
  Rarity,
  {
    pillarBg: string;
    badgeBg: string;
    badgeBorder: string;
    badgeText: string;
    auraLabel: string;
    sparkleColor: string;
  }
> = {
  Common: {
    pillarBg: 'linear-gradient(180deg, rgba(245,236,216,0) 0%, rgba(235,222,196,0.34) 55%, rgba(245,236,216,0.52) 100%)',
    badgeBg: '#4a3a29',
    badgeBorder: '#cbb48c',
    badgeText: '#f5ead6',
    auraLabel: 'Common Aura',
    sparkleColor: '#f5ead6',
  },
  Rare: {
    pillarBg: 'linear-gradient(180deg, rgba(28,126,214,0) 0%, rgba(51,154,240,0.42) 55%, rgba(165,216,255,0.68) 100%)',
    badgeBg: '#123e6b',
    badgeBorder: '#74c0fc',
    badgeText: '#e7f5ff',
    auraLabel: 'Rare Sapphire Aura',
    sparkleColor: '#a5d8ff',
  },
  Epic: {
    pillarBg: 'linear-gradient(180deg, rgba(121,80,242,0) 0%, rgba(151,117,250,0.46) 55%, rgba(208,191,255,0.72) 100%)',
    badgeBg: '#3f226b',
    badgeBorder: '#d0bfff',
    badgeText: '#f3f0ff',
    auraLabel: 'Epic Amethyst Aura',
    sparkleColor: '#e5dbff',
  },
  Legendary: {
    pillarBg: 'linear-gradient(180deg, rgba(240,140,0,0) 0%, rgba(250,176,5,0.52) 52%, rgba(255,236,153,0.86) 100%)',
    badgeBg: '#7a4506',
    badgeBorder: '#ffe066',
    badgeText: '#fff9db',
    auraLabel: 'Legendary Gold Aura',
    sparkleColor: '#fff3bf',
  },
};

export const PackOpener: React.FC<PackOpenerProps> = ({
  cards,
  packTitle = 'Core Set Booster Pack',
  demoMode = false,
  doneLabel = 'Done',
  burstDurationMs = 340,
  onDone,
  onOpenAnother,
  className = '',
}) => {
  const [packCycle, setPackCycle] = useState(0);
  const [stage, setStage] = useState<PackStage>('sealed');
  const [revealedIndices, setRevealedIndices] = useState<number[]>([]);
  const [isDraggingPack, setIsDraggingPack] = useState(false);
  const [isOverPedestal, setIsOverPedestal] = useState(false);
  const burstTimerRef = useRef<number | null>(null);

  const activeCards = useMemo<CardViewData[]>(() => {
    if (cards && cards.length > 0) {
      return cards.slice(0, 5);
    }
    return generateDemoPack(packCycle);
  }, [cards, packCycle]);

  useEffect(() => {
    return () => {
      if (burstTimerRef.current !== null) {
        window.clearTimeout(burstTimerRef.current);
      }
    };
  }, []);

  // Reset reveal state when external cards prop changes
  useEffect(() => {
    if (cards && cards.length > 0) {
      setStage('sealed');
      setRevealedIndices([]);
    }
  }, [cards]);

  const triggerOpenPack = () => {
    if (stage !== 'sealed') return;
    setIsDraggingPack(false);
    setIsOverPedestal(false);
    setStage('bursting');
    if (burstTimerRef.current !== null) {
      window.clearTimeout(burstTimerRef.current);
    }
    if (burstDurationMs <= 0) {
      setStage('revealing');
      return;
    }
    burstTimerRef.current = window.setTimeout(() => {
      setStage('revealing');
      burstTimerRef.current = null;
    }, burstDurationMs);
  };

  const handleFlipCard = (index: number) => {
    if (stage !== 'revealing') return;
    setRevealedIndices((prev) => (prev.includes(index) ? prev : [...prev, index]));
  };

  const allRevealed =
    stage === 'revealing' &&
    activeCards.length > 0 &&
    revealedIndices.length === activeCards.length;

  const handleDoneClick = () => {
    if (!allRevealed) return;
    onDone?.(activeCards);
  };

  const handleResetDemoPack = () => {
    if (burstTimerRef.current !== null) {
      window.clearTimeout(burstTimerRef.current);
      burstTimerRef.current = null;
    }
    setRevealedIndices([]);
    setStage('sealed');
    if (onOpenAnother) {
      onOpenAnother();
    } else {
      setPackCycle((prev) => prev + 1);
    }
  };

  return (
    <section
      data-testid="pack-opener"
      data-stage={stage}
      data-revealed-count={revealedIndices.length}
      className={[
        'pk-pack-chamber relative flex w-full flex-col justify-between overflow-hidden rounded-2xl border-4 border-[#c9a055] p-5 text-[#f7ebd4] shadow-2xl',
        className,
      ]
        .filter(Boolean)
        .join(' ')}
    >
      {/* Top Carved Brass Banner */}
      <header className="relative z-10 flex flex-wrap items-center justify-between gap-2 border-b border-[#c9a055]/35 pb-3">
        <div className="flex items-center gap-2.5">
          <span className="inline-flex h-7 w-7 items-center justify-center rounded-full border-2 border-[#f2cf78] bg-[#6e461f] font-serif text-xs font-black text-[#fff4cf] shadow">
            5
          </span>
          <div>
            <h2 className="font-serif text-lg font-bold tracking-wide text-[#fff4d4] leading-tight">
              {packTitle}
            </h2>
            <p className="text-xs text-[#e5cfa8]/85">
              {stage === 'sealed'
                ? 'Drag or click the sealed booster pack onto the ornate brass pedestal.'
                : stage === 'bursting'
                  ? 'Breaking the brass seal...'
                  : allRevealed
                    ? 'All 5 cards revealed! Claim your pack below.'
                    : `Click each card back to flip (${revealedIndices.length} / ${activeCards.length} revealed).`}
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2">
          {demoMode && (
            <span
              data-testid="pack-demo-badge"
              className="rounded-full border border-[#d6b168] bg-[#4a3119]/90 px-2.5 py-0.5 text-[11px] font-semibold uppercase tracking-wider text-[#f7e2b2]"
            >
              Demo Showcase · No DB Mutation
            </span>
          )}
          <span
            data-testid="pack-reveal-counter"
            className="rounded-full border border-[#c9a055] bg-[#362210] px-2.5 py-0.5 font-mono text-xs font-bold text-[#ffe394]"
          >
            {revealedIndices.length} / {activeCards.length}
          </span>
        </div>
      </header>

      {/* Center Interactive Stage */}
      <div className="relative my-4 flex min-h-[340px] flex-1 flex-col items-center justify-center">
        {/* Stage 1: Sealed Pack + Brass Pedestal */}
        {stage === 'sealed' && (
          <div className="flex w-full max-w-2xl flex-col items-center justify-around gap-6 sm:flex-row">
            {/* Draggable / Clickable Sealed Booster Pack */}
            <div className="flex flex-col items-center gap-2.5">
              <button
                type="button"
                data-testid="sealed-pack"
                draggable
                onDragStart={(e) => {
                  setIsDraggingPack(true);
                  e.dataTransfer?.setData('text/plain', 'pokestone-booster-pack');
                }}
                onDragEnd={() => {
                  setIsDraggingPack(false);
                  setIsOverPedestal(false);
                }}
                onClick={triggerOpenPack}
                aria-label="Open sealed PokeStone booster pack"
                className={[
                  'pk-sealed-pack group relative flex h-[238px] w-[166px] cursor-grab flex-col items-center justify-between overflow-hidden rounded-xl border-[3px] border-[#f2cf78] p-3.5 text-center shadow-[0_18px_34px_rgba(16,8,2,0.75)] active:cursor-grabbing',
                  isDraggingPack ? 'opacity-70 scale-95' : '',
                ].join(' ')}
                style={{
                  background:
                    'linear-gradient(148deg, #8c2f1b 0%, #632013 42%, #4a190f 70%, #7d2c19 100%)',
                }}
              >
                {/* Crimped Top & Bottom Foil Edges */}
                <div className="pointer-events-none absolute inset-x-0 top-0 h-3 bg-[repeating-linear-gradient(90deg,#f5d782_0,#f5d782_4px,#8f621c_4px,#8f621c_8px)] opacity-85" />
                <div className="pointer-events-none absolute inset-x-0 bottom-0 h-3 bg-[repeating-linear-gradient(90deg,#f5d782_0,#f5d782_4px,#8f621c_4px,#8f621c_8px)] opacity-85" />

                <span className="mt-2 rounded-full border border-[#f5d782]/80 bg-[#3a160c]/85 px-2.5 py-0.5 font-serif text-[10px] font-bold uppercase tracking-widest text-[#ffe899]">
                  PokeStone
                </span>

                {/* Sculpted Brass Poké-Crest Emblem */}
                <svg
                  viewBox="0 0 88 88"
                  className="h-24 w-24 drop-shadow-[0_4px_8px_rgba(18,8,2,0.7)]"
                  aria-hidden="true"
                >
                  <defs>
                    <radialGradient id="pack-crest-gold" cx="38%" cy="32%" r="70%">
                      <stop offset="0%" stopColor="#fff4b8" />
                      <stop offset="52%" stopColor="#d99f2b" />
                      <stop offset="100%" stopColor="#75470a" />
                    </radialGradient>
                  </defs>
                  <circle
                    cx="44"
                    cy="44"
                    r="38"
                    fill="url(#pack-crest-gold)"
                    stroke="#472806"
                    strokeWidth="3"
                  />
                  <circle
                    cx="44"
                    cy="44"
                    r="30"
                    fill="none"
                    stroke="#fff3bf"
                    strokeWidth="1.5"
                    strokeDasharray="6 4"
                  />
                  <line x1="8" y1="44" x2="80" y2="44" stroke="#472806" strokeWidth="5" />
                  <circle cx="44" cy="44" r="11" fill="#fff5d1" stroke="#472806" strokeWidth="3.5" />
                  <circle cx="44" cy="44" r="4.5" fill="#d97706" />
                </svg>

                <div className="mb-2">
                  <div className="font-serif text-sm font-extrabold tracking-wide text-[#fff4cf]">
                    5 Cards
                  </div>
                  <div className="text-[10px] font-semibold text-[#f3d49b]/90">
                    Guaranteed Rare+ · Shiny Chance
                  </div>
                </div>
              </button>
              <span className="text-xs font-semibold text-[#ecd5a7]">
                Click or drag pack →
              </span>
            </div>

            {/* Ornate Brass Opening Pedestal */}
            <div
              data-testid="pack-pedestal"
              role="button"
              tabIndex={0}
              aria-label="Ornate brass pack opening pedestal"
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
              className={[
                'pk-brass-pedestal relative flex h-[230px] w-[230px] cursor-pointer flex-col items-center justify-center rounded-full border-4 text-center transition-transform duration-200',
                isOverPedestal
                  ? 'scale-105 border-[#fff0a6]'
                  : 'border-[#e5bd67] hover:scale-[1.03]',
              ].join(' ')}
            >
              <div className="pointer-events-none absolute inset-3 rounded-full border-2 border-dashed border-[#fff0b8]/55" />
              <div className="pointer-events-none absolute inset-7 rounded-full border border-[#3d2309]/55 bg-[#2e1b0b]/45" />
              <div className="relative z-10 px-6">
                <div className="font-serif text-sm font-extrabold uppercase tracking-wider text-[#fff4ce] drop-shadow">
                  {isOverPedestal ? 'Release to Open!' : 'Brass Pedestal'}
                </div>
                <p className="mt-1.5 text-[11px] leading-snug text-[#f5dfb3]">
                  Drop booster pack here or click to unseal 5 cards
                </p>
              </div>
            </div>
          </div>
        )}

        {/* Stage 2: Tactile Golden Seal Burst */}
        {stage === 'bursting' && (
          <div
            data-testid="pack-burst-vfx"
            className="relative flex h-[260px] w-[260px] items-center justify-center"
          >
            <div className="pk-burst-ring absolute h-44 w-44 rounded-full border-4 border-[#ffe066]" />
            <div
              className="pk-burst-flash absolute h-52 w-52 rounded-full"
              style={{
                background:
                  'radial-gradient(circle, rgba(255,248,204,0.95) 0%, rgba(240,168,38,0.68) 45%, rgba(168,84,18,0) 75%)',
              }}
            />
            <span className="relative z-10 font-serif text-lg font-extrabold tracking-widest text-[#fff9db] drop-shadow">
              UNSEALING...
            </span>
          </div>
        )}

        {/* Stage 3: 5 Face-Down Card Backs -> Click to Flip & Reveal */}
        {stage === 'revealing' && (
          <div
            data-testid="pack-cards-grid"
            className="grid w-full grid-cols-2 place-items-center gap-4 sm:grid-cols-3 lg:grid-cols-5"
          >
            {activeCards.map((card, idx) => {
              const isRevealed = revealedIndices.includes(idx);
              const pillarStyle = RARITY_PILLAR_STYLES[card.rarity];
              const isGolden = card.finish === 'golden';
              const showSparkle = isRevealed && (isGolden || card.rarity === 'Legendary' || card.rarity === 'Epic');

              return (
                <div
                  key={card.cardId}
                  data-testid={`pack-slot-${idx}`}
                  data-revealed={isRevealed ? 'true' : 'false'}
                  data-rarity={card.rarity}
                  data-finish={card.finish}
                  className="relative flex flex-col items-center pt-5"
                >
                  {/* Rarity Light Pillar behind revealed card */}
                  {isRevealed && (
                    <div
                      data-testid={`pack-rarity-pillar-${idx}`}
                      data-rarity={card.rarity}
                      className="pk-rarity-pillar absolute -top-3 bottom-6 left-1/2 z-0 w-[166px] -translate-x-1/2 rounded-t-full"
                      style={{ background: pillarStyle.pillarBg }}
                      aria-hidden="true"
                    />
                  )}

                  {/* Sparkle bursts for Golden / Epic / Legendary reveals */}
                  {showSparkle && (
                    <div
                      data-testid={`pack-sparkle-${idx}`}
                      className="pointer-events-none absolute inset-0 z-20"
                      aria-hidden="true"
                    >
                      <svg
                        viewBox="0 0 24 24"
                        className="pk-sparkle-star absolute -right-1 top-2 h-5 w-5"
                      >
                        <path
                          d="M12 1 L14.8 9.2 L23 12 L14.8 14.8 L12 23 L9.2 14.8 L1 12 L9.2 9.2 Z"
                          fill={isGolden ? '#fff3bf' : pillarStyle.sparkleColor}
                        />
                      </svg>
                      <svg
                        viewBox="0 0 24 24"
                        className="pk-sparkle-star absolute -left-1 bottom-12 h-4 w-4"
                        style={{ animationDelay: '0.7s' }}
                      >
                        <path
                          d="M12 1 L14.8 9.2 L23 12 L14.8 14.8 L12 23 L9.2 14.8 L1 12 L9.2 9.2 Z"
                          fill={isGolden ? '#ffe066' : pillarStyle.sparkleColor}
                        />
                      </svg>
                    </div>
                  )}

                  {/* 3D Flip Container */}
                  <div className="pk-flip-scene relative z-10 h-[222px] w-[152px]">
                    <div
                      className={[
                        'pk-flip-card h-full w-full',
                        isRevealed ? 'pk-is-flipped' : '',
                      ].join(' ')}
                    >
                      {/* Face-Down Card Back */}
                      <button
                        type="button"
                        data-testid={`pack-card-back-${idx}`}
                        data-rarity={card.rarity}
                        aria-label={`Reveal card ${idx + 1} (${pillarStyle.auraLabel})`}
                        disabled={isRevealed}
                        onClick={() => handleFlipCard(idx)}
                        className={[
                          'pk-flip-face pk-card-back absolute inset-0 flex h-full w-full cursor-pointer flex-col items-center justify-between rounded-[14px] p-3 text-center focus:outline-none',
                          `pk-aura-${card.rarity}`,
                          isRevealed ? 'pointer-events-none' : '',
                        ].join(' ')}
                      >
                        <div className="pointer-events-none absolute inset-[5px] rounded-[10px] border border-[#e6c47a]/55" />
                        <span className="mt-1 font-serif text-[9px] font-bold uppercase tracking-widest text-[#e9cf97]">
                          PokeStone
                        </span>

                        {/* Carved Brass Pokéball Filigree */}
                        <svg
                          viewBox="0 0 72 72"
                          className="h-16 w-16 drop-shadow-[0_3px_5px_rgba(14,7,2,0.75)]"
                          aria-hidden="true"
                        >
                          <circle
                            cx="36"
                            cy="36"
                            r="28"
                            fill="#875a26"
                            stroke="#f2cf78"
                            strokeWidth="2.5"
                          />
                          <line x1="10" y1="36" x2="62" y2="36" stroke="#361e09" strokeWidth="4" />
                          <circle
                            cx="36"
                            cy="36"
                            r="9"
                            fill="#f7e7c6"
                            stroke="#361e09"
                            strokeWidth="2.8"
                          />
                          <circle cx="36" cy="36" r="3.8" fill="#c98f22" />
                        </svg>

                        <span className="mb-1 rounded-full border border-[#d6b168]/70 bg-[#2b180a]/85 px-2 py-0.5 text-[10px] font-bold text-[#f7e5be]">
                          Click to Flip
                        </span>
                      </button>

                      {/* Face-Up Revealed CardView */}
                      <div
                        data-testid={`pack-card-front-${idx}`}
                        className="pk-flip-face pk-flip-face-front absolute inset-0"
                      >
                        <CardView card={card} size="sm" hoverable={false} />
                      </div>
                    </div>
                  </div>

                  {/* Rarity + Finish Plaque below card */}
                  <div className="relative z-10 mt-2.5 flex h-6 items-center justify-center">
                    {isRevealed ? (
                      <span
                        data-testid={`pack-reveal-badge-${idx}`}
                        className="inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[10px] font-bold uppercase tracking-wider shadow"
                        style={{
                          backgroundColor: pillarStyle.badgeBg,
                          borderColor: pillarStyle.badgeBorder,
                          color: pillarStyle.badgeText,
                        }}
                      >
                        <span>{card.rarity}</span>
                        {isGolden && <span className="text-[#ffe066]">· ★ Shiny</span>}
                      </span>
                    ) : (
                      <span className="text-[10px] font-medium text-[#d8be92]/75">
                        Hover for rarity aura
                      </span>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* Footer Action Bar */}
      <footer className="relative z-10 flex flex-wrap items-center justify-between gap-3 border-t border-[#c9a055]/35 pt-3">
        <span className="text-xs text-[#e5cfa8]/85">
          {stage === 'revealing' && !allRevealed
            ? `Flip the remaining ${activeCards.length - revealedIndices.length} card${activeCards.length - revealedIndices.length === 1 ? '' : 's'} to unlock Done.`
            : stage === 'revealing' && allRevealed
              ? 'Pack complete! All 5 cards revealed.'
              : 'Each booster contains 5 cards with Rare+ guarantee and Shiny chance.'}
        </span>

        <div className="flex items-center gap-2.5">
          {demoMode && stage === 'revealing' && allRevealed && (
            <button
              type="button"
              data-testid="pack-open-another-button"
              onClick={handleResetDemoPack}
              className="rounded-lg border-2 border-[#d4ac5c] bg-[#54371d] px-3.5 py-1.5 font-serif text-xs font-bold text-[#fff4d4] shadow transition hover:brightness-110"
            >
              Open Another Pack
            </button>
          )}

          <button
            type="button"
            data-testid="pack-done-button"
            disabled={!allRevealed}
            aria-disabled={!allRevealed}
            onClick={handleDoneClick}
            className={[
              'rounded-lg border-2 px-5 py-1.5 font-serif text-sm font-extrabold tracking-wide shadow transition',
              allRevealed
                ? 'cursor-pointer border-[#ffe066] bg-gradient-to-b from-[#c98722] to-[#874d0d] text-[#fff9e0] hover:brightness-110'
                : 'cursor-not-allowed border-[#786552] bg-[#3b3026] text-[#9e8e7b] opacity-70',
            ].join(' ')}
          >
            {doneLabel}
          </button>
        </div>
      </footer>
    </section>
  );
};

export default PackOpener;
