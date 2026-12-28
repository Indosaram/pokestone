import React, { useEffect, useMemo, useRef, useState } from 'react';
import { matchAudio, type MatchAudioEngine } from '../audio/matchAudio';
import { CardView, type CardViewData } from './CardView';
import { GameIcon } from './GameIcon';
import { cardReveal, charge, packBurst, type FxPoint } from '../fx/effects';
import type { FxEngine } from '../fx/fxEngine';
import { FxSurface } from '../fx/FxSurface';
import type { Rarity } from '../assets/manifest';
import './packOpener.css';
import { t } from '../i18n';

export type PackStage = 'sealed' | 'bursting' | 'revealing';

export interface PackOpenerProps {
  /**
   * Optional externally supplied 5-card pack (for production ShopPage in Todo 17).
   * When omitted, PackOpener generates a local demo 5-card pack without mutating any DB.
   */
  cards?: CardViewData[];
  packTitle?: string;
  packArtUrl?: string;
  demoMode?: boolean;
  doneLabel?: string;
  /** Optional burst animation duration in ms (defaults to 1100ms). */
  burstDurationMs?: number;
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

export const PackOpener: React.FC<PackOpenerProps> = ({
  cards,
  packTitle = t('Core Set Booster Pack'),
  packArtUrl = '/scenes/pack.webp',
  demoMode = false,
  doneLabel = t('Done'),
  burstDurationMs = 1100,
  onDone,
  onOpenAnother,
  audio = matchAudio,
  className = '',
}) => {
  const [packCycle, setPackCycle] = useState(0);
  const [stage, setStage] = useState<PackStage>('sealed');
  const [revealedIndices, setRevealedIndices] = useState<number[]>([]);
  const [isDraggingPack, setIsDraggingPack] = useState(false);
  const [isOverPedestal, setIsOverPedestal] = useState(false);
  const [inspected, setInspected] = useState<CardViewData | null>(null);
  const burstTimerRef = useRef<number | null>(null);
  const rootRef = useRef<HTMLElement | null>(null);
  const fxRef = useRef<FxEngine | null>(null);

  const activeCards = useMemo<CardViewData[]>(() => {
    if (cards && cards.length > 0) {
      return cards.slice(0, 5);
    }
    return generateDemoPack(packCycle);
  }, [cards, packCycle]);

  // The shop may be scrolled down to the buy button when the opening replaces it.
  useEffect(() => {
    rootRef.current?.scrollIntoView({ block: 'start' });
  }, []);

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

  const pointOf = (el: Element | null | undefined): FxPoint | null => {
    const root = rootRef.current?.getBoundingClientRect();
    if (!root || !el) return null;
    const r = el.getBoundingClientRect();
    return { x: r.left + r.width / 2 - root.left, y: r.top + r.height / 2 - root.top };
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
    if (burstDurationMs <= 0) {
      audio.playPackBurst();
      setStage('revealing');
      return;
    }
    audio.playPackCharge(burstDurationMs / 1000);
    burstTimerRef.current = window.setTimeout(() => {
      audio.playPackBurst();
      setStage('revealing');
      burstTimerRef.current = null;
      if (altar && fxRef.current) packBurst(fxRef.current, altar);
      rootRef.current?.animate(
        [12, -10, 8, -5, 3, 0].map((x, i) => ({ transform: `translate(${x}px, ${i % 2 ? x / 2 : -x / 2}px)` })),
        { duration: 380 },
      );
    }, burstDurationMs);
  };

  const handleFlipCard = (index: number) => {
    if (stage !== 'revealing' || revealedIndices.includes(index)) return;
    const at = pointOf(rootRef.current?.querySelector(`[data-testid="pack-card-back-${index}"]`));
    const card = activeCards[index];
    audio.playPackReveal(card.rarity, card.finish === 'golden');
    if (at && fxRef.current) cardReveal(fxRef.current, at, card.rarity, card.finish === 'golden');
    setRevealedIndices((prev) => (prev.includes(index) ? prev : [...prev, index]));
  };

  const handleFlipAll = () => {
    const hidden = activeCards.map((_, index) => index).filter((i) => !revealedIndices.includes(i));
    hidden.forEach((index, order) => window.setTimeout(() => handleFlipCard(index), order * 130));
  };

  const allRevealed =
    stage === 'revealing' &&
    activeCards.length > 0 &&
    revealedIndices.length === activeCards.length;

  const handleDoneClick = () => {
    if (!allRevealed) return;
    audio.playPackClaim();
    onDone?.(activeCards);
  };

  const handleResetDemoPack = () => {
    audio.playPackGrab();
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
      ref={rootRef}
      data-testid="pack-opener"
      data-stage={stage}
      data-revealed-count={revealedIndices.length}
      className={['pk-pack-chamber relative flex w-full flex-col items-center overflow-hidden px-4 py-5', className]
        .filter(Boolean)
        .join(' ')}
    >
      <header className="relative z-10 flex shrink-0 flex-wrap items-center justify-center gap-x-12 gap-y-2">
        <h2 className="pk-ribbon">{packTitle}</h2>
        <span data-testid="pack-reveal-counter" className="pk-gold-text text-[22px]">
          {revealedIndices.length} / {activeCards.length}
        </span>
        {demoMode && (
          <span data-testid="pack-demo-badge" className="text-[17px] font-semibold text-[#ffe6b4]">{t('Demo pack')}</span>
        )}
      </header>

      <div className="relative flex min-h-[320px] w-full flex-1 flex-col items-center justify-center py-3">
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
              aria-label={t('Open sealed Pokestone booster pack')}
              className={`pk-sealed-pack relative z-10 cursor-grab active:cursor-grabbing ${isDraggingPack ? 'opacity-60' : ''}`}
            >
              <img src={packArtUrl} alt="" draggable={false} className="h-[min(43vh,400px)]" />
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
                {stage === 'bursting' ? '' : isOverPedestal ? t('Release!') : t('Drop the pack here')}
              </span>
            </div>
          </div>
        )}

        {stage === 'revealing' && (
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
        {stage === 'revealing' && !allRevealed && (
          <>
            <span className="pk-title absolute whitespace-nowrap text-[21px] max-sm:hidden">
              {t('Turn over every card')}
            </span>
            {/* Away from the Done button, so a double click cannot close the pack unseen */}
            <div className="absolute right-6">
              <button
                type="button"
                data-testid="pack-reveal-all-button"
                onClick={handleFlipAll}
                className="pk-btn whitespace-nowrap text-[20px]"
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
