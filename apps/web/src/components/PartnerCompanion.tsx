import React, { forwardRef, useEffect, useMemo, useRef, useState } from 'react';
import {
  assetManifest,
  getAssetsByDexId,
  getCardByDexId,
  type PokemonType,
} from '../assets/manifest';
import { pokemonName, serverText, t } from '../i18n';
import type { QuestSummary } from '../state/collectionApi';
import type { PartnerEmoteKind } from '../state/matchClient';
import { GameIcon, TypeIcon, type GameIconName } from './GameIcon';
import {
  POKEMON_TYPES,
  POKEMON_TYPE_META,
  getEffectiveness,
} from './typeEffectiveness';
import './partner.css';

export type PartnerCoachKind =
  | 'rope'
  | 'burst'
  | 'evolve'
  | 'all_done'
  | 'low_hp'
  | 'your_turn'
  | 'enemy_turn';

export interface PartnerCoachSignal {
  kind: PartnerCoachKind;
  label: string | null;
  icon: GameIconName | null;
  tone: 'danger' | 'gold' | 'ready' | 'neutral';
}

export interface PartnerCoachInput {
  isYourTurn: boolean;
  isMulligan: boolean;
  isEnded: boolean;
  ropeActive: boolean;
  burstReady: boolean;
  canEvolveInHand: boolean;
  allDone: boolean;
  heroHp: number;
}

/**
 * Pure priority resolver for the Partner's diegetic coach cue.
 * Priority: Rope Warning > Type Burst Ready > Evolution Available > All Done > Low HP > Turn Idle.
 */
export function computePartnerCoachSignal(input: PartnerCoachInput): PartnerCoachSignal {
  if (input.isEnded) {
    return { kind: 'enemy_turn', label: null, icon: null, tone: 'neutral' };
  }
  if (input.isMulligan) {
    return { kind: 'your_turn', label: t('Pick opening hand'), icon: 'card', tone: 'gold' };
  }
  if (!input.isYourTurn) {
    if (input.heroHp <= 10) {
      return { kind: 'low_hp', label: t('Stay alert!'), icon: 'impact', tone: 'danger' };
    }
    return { kind: 'enemy_turn', label: null, icon: null, tone: 'neutral' };
  }
  if (input.ropeActive) {
    return { kind: 'rope', label: t('Hurry!'), icon: 'hourglass', tone: 'danger' };
  }
  if (input.burstReady) {
    return { kind: 'burst', label: t('Type Burst!'), icon: 'burst', tone: 'gold' };
  }
  if (input.canEvolveInHand) {
    return { kind: 'evolve', label: t('Evolve ready!'), icon: 'power', tone: 'ready' };
  }
  if (input.allDone) {
    return { kind: 'all_done', label: t('End Turn?'), icon: 'check', tone: 'neutral' };
  }
  if (input.heroHp <= 10) {
    return { kind: 'low_hp', label: t('Watch HP!'), icon: 'impact', tone: 'danger' };
  }
  return { kind: 'your_turn', label: null, icon: null, tone: 'neutral' };
}

export interface PartnerEmoteMeta {
  kind: PartnerEmoteKind;
  label: string;
  bubble: string;
  icon: GameIconName;
}

export const PARTNER_EMOTES: readonly PartnerEmoteMeta[] = [
  { kind: 'greet', label: 'Hello!', bubble: 'Hi there!', icon: 'star' },
  { kind: 'cheer', label: 'Nice play!', bubble: 'Awesome!', icon: 'heart' },
  { kind: 'sweat', label: 'Whoa...', bubble: 'Close one!', icon: 'wind' },
  { kind: 'think', label: 'Hmm...', bubble: 'Thinking...', icon: 'secret' },
  { kind: 'gg', label: 'Good game!', bubble: 'Well played!', icon: 'swords' },
] as const;

export function getPartnerEmoteMeta(kind: PartnerEmoteKind): PartnerEmoteMeta {
  return PARTNER_EMOTES.find((e) => e.kind === kind) ?? PARTNER_EMOTES[0];
}

export interface PartnerSpriteProps {
  dexId: number;
  shiny?: boolean;
  name?: string;
  size?: number;
  flip?: boolean;
  className?: string;
}

export function resolvePartnerDisplayName(dexId: number, speciesName?: string): string {
  if (speciesName) {
    return pokemonName(speciesName, dexId);
  }
  const card = getCardByDexId(dexId);
  if (card) {
    return card.name;
  }
  const hero = assetManifest.heroes.find((h) => h.dexId === dexId);
  if (hero) {
    return hero.pokemonName;
  }
  return pokemonName(`#${dexId}`, dexId);
}

function wantsReducedMotion(): boolean {
  return (
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches
  );
}

/**
 * Animated Showdown sprite for a Partner Pokemon, falling back cleanly through
 * Shiny/Regular Official Artwork on error or when `prefers-reduced-motion: reduce` is set.
 */
export const PartnerSprite: React.FC<PartnerSpriteProps> = ({
  dexId,
  shiny = false,
  name,
  size = 84,
  flip = false,
  className = '',
}) => {
  const assets = useMemo(() => getAssetsByDexId(dexId), [dexId]);
  const reduced = wantsReducedMotion();
  const srcChain = useMemo(() => {
    if (reduced) {
      return shiny
        ? [assets.officialArtworkShiny, assets.officialArtworkRegular]
        : [assets.officialArtworkRegular];
    }
    return shiny
      ? [assets.showdownGifShiny, assets.officialArtworkShiny, assets.officialArtworkRegular]
      : [assets.showdownGifRegular, assets.officialArtworkRegular];
  }, [assets, shiny, reduced]);

  const [fallbackIdx, setFallbackIdx] = useState(0);

  useEffect(() => {
    setFallbackIdx(0);
  }, [dexId, shiny, reduced]);

  const resolvedName = resolvePartnerDisplayName(dexId, name);
  const currentSrc = srcChain[Math.min(fallbackIdx, srcChain.length - 1)] ?? '';

  return (
    <img
      src={currentSrc}
      alt={resolvedName}
      draggable={false}
      width={size}
      height={size}
      onError={() => {
        setFallbackIdx((idx) => (idx + 1 < srcChain.length ? idx + 1 : idx));
      }}
      style={{ width: size, height: size }}
      className={`pk-partner-sprite ${flip ? 'pk-partner-sprite--flip' : ''} ${className}`}
    />
  );
};

export interface PartnerPedestalProps {
  dexId: number;
  shiny?: boolean;
  speciesName?: string;
  side: 'player' | 'opponent';
  coach?: PartnerCoachSignal;
  activeEmote?: PartnerEmoteKind | null;
  reaction?: 'none' | 'pet' | 'cheer' | 'flinch' | 'intro';
  muted?: boolean;
  menuOpen?: boolean;
  onClick?: () => void;
  testId?: string;
}

export const PartnerPedestal = forwardRef<HTMLButtonElement, PartnerPedestalProps>(
  function PartnerPedestal(
    {
      dexId,
      shiny = false,
      speciesName,
      side,
      coach,
      activeEmote = null,
      reaction = 'none',
      muted = false,
      menuOpen = false,
      onClick,
      testId,
    },
    ref,
  ) {
    const displayName = resolvePartnerDisplayName(dexId, speciesName);
    const emoteMeta = activeEmote ? getPartnerEmoteMeta(activeEmote) : null;
    const showCoachBubble = !emoteMeta && side === 'player' && coach?.label;

    const ariaLabel =
      side === 'player'
        ? t('Partner {0} — pet or open quick tools', displayName)
        : muted
          ? t('Opponent partner {0} (emotes muted, click to unmute)', displayName)
          : t('Opponent partner {0} (click to mute emotes)', displayName);

    return (
      <button
        ref={ref}
        type="button"
        data-testid={testId ?? `partner-pedestal-${side}`}
        data-dex-id={dexId}
        data-shiny={shiny ? 'true' : 'false'}
        data-coach={side === 'player' ? (coach?.kind ?? 'your_turn') : 'enemy_turn'}
        data-reaction={reaction}
        data-menu-open={menuOpen ? 'true' : 'false'}
        aria-label={ariaLabel}
        aria-expanded={side === 'player' ? menuOpen : undefined}
        onClick={onClick}
        className="pk-partner-pedestal"
      >
        <span className="pk-partner-pedestal__aura" aria-hidden="true" />
        <span className="pk-partner-pedestal__base" aria-hidden="true" />

        {emoteMeta && (
          <span
            data-testid={`partner-emote-bubble-${side}`}
            data-tone="emote"
            className="pk-partner-pedestal__bubble"
          >
            <GameIcon name={emoteMeta.icon} className="h-3.5 w-3.5 shrink-0" />
            <span>{t(emoteMeta.bubble)}</span>
          </span>
        )}

        {showCoachBubble && coach && (
          <span
            data-testid="partner-coach-bubble"
            data-tone={coach.tone}
            className="pk-partner-pedestal__bubble"
          >
            {coach.icon && <GameIcon name={coach.icon} className="h-3.5 w-3.5 shrink-0" />}
            <span>{coach.label}</span>
          </span>
        )}

        {side === 'opponent' && muted && (
          <span
            data-testid="opponent-partner-muted-badge"
            title={t('Opponent emotes muted')}
            className="pk-partner-pedestal__mute-badge"
          >
            <GameIcon name="muted" className="h-3.5 w-3.5" />
          </span>
        )}

        <span className="pk-partner-pedestal__sprite-wrap">
          <PartnerSprite
            dexId={dexId}
            shiny={shiny}
            name={displayName}
            size={88}
            flip={side === 'player'}
          />
        </span>

        <span className="pk-partner-pedestal__nameplate">
          {shiny && <GameIcon name="star" className="h-3 w-3 shrink-0 text-[#ffe27a]" />}
          <span className="truncate">{displayName}</span>
        </span>
      </button>
    );
  },
);

export type PartnerMenuTab = 'types' | 'quests' | 'emotes';

export interface LiveBoardTarget {
  label: string;
  pokemonType: PokemonType;
}

export interface PartnerQuickMenuProps {
  open: boolean;
  activeTab: PartnerMenuTab;
  onSelectTab: (tab: PartnerMenuTab) => void;
  onClose: () => void;
  /** Enemy hero + enemy minions currently on board for instant matchup lookup. */
  enemyTargets: readonly LiveBoardTarget[];
  inverseRoomActive: boolean;
  quests: readonly QuestSummary[];
  questsLoading: boolean;
  emoteCooldownMs: number;
  onSendEmote: (emote: PartnerEmoteKind) => void;
}

function typesHittingTarget(
  defenderType: PokemonType,
  inverted: boolean,
): { superEffective: PokemonType[]; resisted: PokemonType[]; immune: PokemonType[] } {
  const superEffective: PokemonType[] = [];
  const resisted: PokemonType[] = [];
  const immune: PokemonType[] = [];
  for (const atk of POKEMON_TYPES) {
    const eff = getEffectiveness(atk, defenderType, inverted);
    if (eff === 'SuperEffective') superEffective.push(atk);
    else if (eff === 'NotVeryEffective') resisted.push(atk);
    else if (eff === 'Immune') immune.push(atk);
  }
  return { superEffective, resisted, immune };
}

function TypeChip({ type, selected, onClick }: { type: PokemonType; selected?: boolean; onClick?: () => void }) {
  const meta = POKEMON_TYPE_META[type];
  const Comp = onClick ? 'button' : 'span';
  return (
    <Comp
      {...(onClick ? { type: 'button' as const, onClick, 'aria-pressed': Boolean(selected) } : {})}
      className="inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-bold leading-tight"
      style={{
        backgroundColor: meta.bg,
        color: meta.text,
        boxShadow: selected ? '0 0 0 2px #f2c14e' : 'inset 0 0 0 1px rgba(255,255,255,0.22)',
      }}
    >
      <TypeIcon type={type} className="h-3 w-3 shrink-0" />
      <span>{meta.label}</span>
    </Comp>
  );
}

export const PartnerQuickMenu: React.FC<PartnerQuickMenuProps> = ({
  open,
  activeTab,
  onSelectTab,
  onClose,
  enemyTargets,
  inverseRoomActive,
  quests,
  questsLoading,
  emoteCooldownMs,
  onSendEmote,
}) => {
  const [selectedType, setSelectedType] = useState<PokemonType>(
    enemyTargets[0]?.pokemonType ?? 'Fire',
  );

  // Deduplicate live enemy board types while preserving hero-first ordering.
  const uniqueTargets = useMemo(() => {
    const seen = new Set<PokemonType>();
    const out: LiveBoardTarget[] = [];
    for (const target of enemyTargets) {
      if (!seen.has(target.pokemonType)) {
        seen.add(target.pokemonType);
        out.push(target);
      }
    }
    return out;
  }, [enemyTargets]);

  const manualTypeSelectedRef = useRef(false);

  useEffect(() => {
    if (!open) {
      manualTypeSelectedRef.current = false;
      return;
    }
    if (!manualTypeSelectedRef.current && uniqueTargets.length > 0) {
      setSelectedType(uniqueTargets[0].pokemonType);
    }
  }, [open, uniqueTargets]);

  const matchup = useMemo(
    () => typesHittingTarget(selectedType, inverseRoomActive),
    [selectedType, inverseRoomActive],
  );

  if (!open) return null;

  const cooldownSecs = Math.ceil(emoteCooldownMs / 1000);

  return (
    <div
      data-testid="partner-quick-menu"
      role="dialog"
      aria-label={t('Partner quick tools')}
      className="pk-wood pk-partner-menu"
    >
      <div className="flex items-center justify-between border-b border-[#f2c14e]/25 px-3 py-1.5">
        <span className="font-[family-name:var(--pk-display)] text-[14px] text-[#f2c14e]">
          {t('Partner Helper')}
        </span>
        <button
          type="button"
          data-testid="partner-menu-close"
          onClick={onClose}
          aria-label={t('Close')}
          className="rounded px-1.5 py-0.5 text-[12px] font-bold text-[#dcc299] hover:text-[#fff1cf]"
        >
          ×
        </button>
      </div>

      <div role="tablist" className="pk-partner-menu__tabs">
        <button
          type="button"
          role="tab"
          data-testid="partner-tab-types"
          aria-selected={activeTab === 'types'}
          onClick={() => onSelectTab('types')}
          className="pk-partner-menu__tab"
        >
          <GameIcon name="burst" className="h-3.5 w-3.5" />
          <span>{t('Types')}</span>
        </button>
        <button
          type="button"
          role="tab"
          data-testid="partner-tab-quests"
          aria-selected={activeTab === 'quests'}
          onClick={() => onSelectTab('quests')}
          className="pk-partner-menu__tab"
        >
          <GameIcon name="check" className="h-3.5 w-3.5" />
          <span>{t('Quests')}</span>
        </button>
        <button
          type="button"
          role="tab"
          data-testid="partner-tab-emotes"
          aria-selected={activeTab === 'emotes'}
          onClick={() => onSelectTab('emotes')}
          className="pk-partner-menu__tab"
        >
          <GameIcon name="heart" className="h-3.5 w-3.5" />
          <span>{t('Emotes')}</span>
        </button>
      </div>

      <div className="pk-partner-menu__body">
        {activeTab === 'types' && (
          <div data-testid="partner-type-guide" className="flex flex-col gap-2.5">
            {inverseRoomActive && (
              <div
                data-testid="partner-inverse-badge"
                className="rounded border border-[#d9a6ff] bg-[#361557]/80 px-2.5 py-1 text-center text-[12px] font-bold text-[#f6e5ff]"
              >
                {t('Inverse Room active — matchups flipped!')}
              </div>
            )}

            {uniqueTargets.length > 0 && (
              <div>
                <div className="mb-1 text-[11px] font-bold uppercase tracking-wide text-[#dcc299]">
                  {t('Enemy board types')}
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {uniqueTargets.map((target) => (
                    <TypeChip
                      key={target.pokemonType}
                      type={target.pokemonType}
                      selected={selectedType === target.pokemonType}
                      onClick={() => setSelectedType(target.pokemonType)}
                    />
                  ))}
                </div>
              </div>
            )}

            <div className="rounded-lg border border-[#c99a3e]/40 bg-[#1a0e06]/70 p-2.5">
              <div className="mb-2 flex items-center justify-between gap-2">
                <span className="text-[12px] font-bold text-[#dcc299]">{t('Attacking into')}</span>
                <TypeChip type={selectedType} />
              </div>

              <div className="flex flex-col gap-1.5 text-[12px]">
                <div>
                  <span className="mr-1.5 font-bold text-[#7ae054]">{t('x2 Weak to')}</span>
                  <div className="mt-1 flex flex-wrap gap-1">
                    {matchup.superEffective.length > 0 ? (
                      matchup.superEffective.map((tp) => <TypeChip key={tp} type={tp} />)
                    ) : (
                      <span className="text-[#dcc299]">{t('None')}</span>
                    )}
                  </div>
                </div>
                <div>
                  <span className="mr-1.5 font-bold text-[#f2c14e]">{t('x0.5 Resists')}</span>
                  <div className="mt-1 flex flex-wrap gap-1">
                    {matchup.resisted.length > 0 ? (
                      matchup.resisted.map((tp) => <TypeChip key={tp} type={tp} />)
                    ) : (
                      <span className="text-[#dcc299]">{t('None')}</span>
                    )}
                  </div>
                </div>
                {matchup.immune.length > 0 && (
                  <div>
                    <span className="mr-1.5 font-bold text-[#e87968]">{t('x0 Immune')}</span>
                    <div className="mt-1 flex flex-wrap gap-1">
                      {matchup.immune.map((tp) => (
                        <TypeChip key={tp} type={tp} />
                      ))}
                    </div>
                  </div>
                )}
              </div>
            </div>

            <div>
              <div className="mb-1 text-[11px] font-bold uppercase tracking-wide text-[#dcc299]">
                {t('All 18 types')}
              </div>
              <div className="flex flex-wrap gap-1">
                {POKEMON_TYPES.map((tp) => (
                  <TypeChip
                    key={tp}
                    type={tp}
                    selected={selectedType === tp}
                    onClick={() => {
                      manualTypeSelectedRef.current = true;
                      setSelectedType(tp);
                    }}
                  />
                ))}
              </div>
            </div>
          </div>
        )}

        {activeTab === 'quests' && (
          <div data-testid="partner-quest-tracker" className="flex flex-col gap-2">
            {questsLoading ? (
              <p className="py-4 text-center text-[13px] text-[#dcc299]">{t('Checking quests...')}</p>
            ) : quests.length === 0 ? (
              <p className="py-4 text-center text-[13px] text-[#dcc299]">{t('No active quests right now.')}</p>
            ) : (
              quests.map((q) => {
                const pct = Math.min(100, Math.round((q.progress / Math.max(1, q.target_count)) * 100));
                return (
                  <div
                    key={q.id}
                    data-testid={`partner-quest-${q.id}`}
                    className="rounded-lg border border-[#c99a3e]/40 bg-[#1a0e06]/70 px-2.5 py-2"
                  >
                    <div className="flex items-start justify-between gap-2 text-[12px]">
                      <span className="font-semibold leading-snug text-[#fff1cf]">
                        {serverText(q.description)}
                      </span>
                      <span className="shrink-0 font-[family-name:var(--pk-display)] text-[13px] text-[#f2c14e]">
                        {Math.min(q.progress, q.target_count)}/{q.target_count}
                      </span>
                    </div>
                    <div className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-[#3a2211]">
                      <div
                        className="h-full rounded-full transition-all"
                        style={{
                          width: `${pct}%`,
                          backgroundColor: q.completed ? '#7ae054' : '#f2c14e',
                        }}
                      />
                    </div>
                  </div>
                );
              })
            )}
          </div>
        )}

        {activeTab === 'emotes' && (
          <div data-testid="partner-emote-panel" className="flex flex-col gap-2">
            <div className="pk-partner-emote-grid">
              {PARTNER_EMOTES.map((em) => (
                <button
                  key={em.kind}
                  type="button"
                  data-testid={`partner-send-emote-${em.kind}`}
                  disabled={emoteCooldownMs > 0}
                  onClick={() => onSendEmote(em.kind)}
                  className="pk-partner-emote-btn"
                >
                  <GameIcon name={em.icon} className="h-4 w-4 text-[#f2c14e]" />
                  <span>{t(em.label)}</span>
                </button>
              ))}
            </div>
            <p className="text-center text-[11px] text-[#dcc299]">
              {emoteCooldownMs > 0
                ? t('Emote ready in {0}s', cooldownSecs)
                : t('Your partner shares emotes with your opponent.')}
            </p>
          </div>
        )}
      </div>
    </div>
  );
};

export interface PartnerResultSpotlightProps {
  dexId: number;
  shiny?: boolean;
  mood: 'victory' | 'defeat' | 'curious' | 'excited';
  caption?: string;
  size?: number;
  testId?: string;
}

export const PartnerResultSpotlight: React.FC<PartnerResultSpotlightProps> = ({
  dexId,
  shiny = false,
  mood,
  caption,
  size = 104,
  testId = 'partner-result-spotlight',
}) => {
  const displayName = resolvePartnerDisplayName(dexId);
  return (
    <div data-testid={testId} data-mood={mood} className="pk-partner-spotlight">
      <div className="pk-partner-spotlight__sprite">
        <PartnerSprite dexId={dexId} shiny={shiny} name={displayName} size={size} />
      </div>
      {caption && (
        <span className="rounded-full border border-[#c99a3e] bg-[#2a1508]/90 px-3 py-0.5 font-[family-name:var(--pk-display)] text-[13px] text-[#fff1cf]">
          {caption}
        </span>
      )}
    </div>
  );
};
