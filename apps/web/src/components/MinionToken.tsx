import React, { useMemo, useState } from 'react';
import {
  assetManifest,
  getAssetsByDexId,
  type CardFinish,
  type PokemonType,
} from '../assets/manifest';
import {
  KEYWORD_META,
  POKEMON_TYPE_META,
  type CardKeyword,
  type TypeDamagePreview,
} from './typeEffectiveness';
import type { PrimaryStatus } from '../state/matchClient';
import { GameIcon, TypeIcon } from './GameIcon';
import './cards.css';
import { t } from '../i18n';

export interface MinionTokenData {
  entityId: string;
  cardId: string;
  name: string;
  dexId: number;
  pokemonType: PokemonType;
  finish: CardFinish;
  attack: number;
  baseAttack?: number;
  health: number;
  maxHealth: number;
  keywords?: CardKeyword[];
  taunt?: boolean;
  divineShield?: boolean;
  stealth?: boolean;
  frozen?: boolean;
  status?: PrimaryStatus | null;
  confusedTurns?: number;
  windfury?: boolean;
  poisonous?: boolean;
  lifesteal?: boolean;
  deathrattle?: boolean;
  spellDamage?: number;
  ongoing?: boolean;
  typeGuard?: boolean;
  canAttack?: boolean;
  isEnemy?: boolean;
  isWild?: boolean;
  artworkUrl?: string;
}

export interface EvolvePreviewData {
  cost: number;
  savedMana: number;
  targetName: string;
  resultingAttack: number;
  resultingHealth: number;
  bonusAttack: number;
  bonusHealth: number;
  healsDamage: boolean;
  unfreezes: boolean;
  curesStatus?: boolean;
  refreshesAttack: boolean;
  grantsRushAndDraw: boolean;
}

export interface MinionTokenProps {
  minion: MinionTokenData;
  damagePreview?: TypeDamagePreview | null;
  highlighted?: boolean;
  targeted?: boolean;
  /** Mana it costs to evolve this minion with the card being played. */
  evolveCost?: number;
  /** Live evolution preview shown when hovering or dragging an evolution card onto this minion. */
  evolvePreview?: EvolvePreviewData | null;
  onPointerDown?: (minion: MinionTokenData, e: React.PointerEvent<HTMLDivElement>) => void;
  onMouseEnter?: (minion: MinionTokenData) => void;
  onMouseLeave?: (minion: MinionTokenData) => void;
  onClick?: (minion: MinionTokenData, e: React.MouseEvent<HTMLDivElement>) => void;
  className?: string;
}

function resolveMinionArtwork(minion: MinionTokenData): string[] {
  if (minion.artworkUrl) {
    return [minion.artworkUrl];
  }
  const assets = getAssetsByDexId(minion.dexId);
  if (minion.finish === 'golden') {
    return [
      assets.showdownGifShiny,
      assets.officialArtworkShiny,
      assets.officialArtworkRegular,
    ];
  }
  return [assets.officialArtworkRegular, assets.showdownGifRegular];
}

export const MinionToken: React.FC<MinionTokenProps> = ({
  minion,
  damagePreview = null,
  highlighted = false,
  targeted = false,
  evolveCost,
  evolvePreview = null,
  onPointerDown,
  onMouseEnter,
  onMouseLeave,
  onClick,
  className = '',
}) => {
  const artworkChain = useMemo(
    () => resolveMinionArtwork(minion),
    [minion.artworkUrl, minion.dexId, minion.finish],
  );
  const artworkKey = artworkChain.join('|');
  const [fallbackState, setFallbackState] = useState<{ key: string; index: number }>({
    key: artworkKey,
    index: 0,
  });
  const fallbackIndex = fallbackState.key === artworkKey ? fallbackState.index : 0;
  const artworkSrc =
    artworkChain[Math.min(fallbackIndex, artworkChain.length - 1)] ?? '';

  const kwSet = new Set(minion.keywords ?? []);
  const hasTaunt = Boolean(minion.taunt || kwSet.has('Taunt'));
  const hasDivineShield = minion.divineShield ?? kwSet.has('DivineShield');
  const hasStealth = minion.stealth ?? kwSet.has('Stealth');
  const hasFrozen = Boolean(minion.frozen);
  const primaryStatus = minion.status ?? null;
  const isBurned = primaryStatus?.kind === 'Burn';
  const isToxic = primaryStatus?.kind === 'Toxic';
  const isParalyzed = primaryStatus?.kind === 'Paralyze';
  const isAsleep = primaryStatus?.kind === 'Sleep';
  const isConfused = (minion.confusedTurns ?? 0) > 0;
  const activeStatusKind = hasFrozen ? 'Freeze' : (primaryStatus?.kind ?? 'none');
  const hasDeathrattle = Boolean(minion.deathrattle || kwSet.has('Deathrattle'));
  const hasPoisonous = Boolean(minion.poisonous || kwSet.has('Poisonous'));
  const hasLifesteal = Boolean(minion.lifesteal || kwSet.has('Lifesteal'));
  const hasWindfury = Boolean(minion.windfury || kwSet.has('Windfury'));
  const spellDamage = Math.max(0, Math.trunc(minion.spellDamage ?? 0));
  const hasSpellDamage = spellDamage > 0;

  const isGolden = minion.finish === 'golden';
  const typeMeta = POKEMON_TYPE_META[minion.pokemonType];

  const atkColor =
    isBurned || (minion.baseAttack !== undefined && minion.attack < minion.baseAttack)
      ? '#ff6b6b'
      : minion.baseAttack !== undefined && minion.attack > minion.baseAttack
        ? '#7ce868'
        : '#ffffff';
  const hpColor =
    minion.health < minion.maxHealth
      ? '#ff6b6b'
      : minion.health > minion.maxHealth
        ? '#7ce868'
        : '#ffffff';

  const isLethalPreview =
    damagePreview !== null &&
    !hasDivineShield &&
    damagePreview.effectiveness !== 'Immune' &&
    damagePreview.finalDamage >= minion.health;

  const previewBadgePalette =
    damagePreview?.effectiveness === 'SuperEffective'
      ? {
          bg: 'linear-gradient(180deg, #b82918 0%, #7d150b 100%)',
          border: '#f7c85c',
          text: '#fff7e0',
        }
      : damagePreview?.effectiveness === 'NotVeryEffective'
        ? {
            bg: 'linear-gradient(180deg, #5e503f 0%, #3b3024 100%)',
            border: '#c9b186',
            text: '#f5ead6',
          }
        : damagePreview?.effectiveness === 'Immune'
          ? {
              bg: 'linear-gradient(180deg, #4b5259 0%, #2d3238 100%)',
              border: '#adb5bd',
              text: '#e9ecef',
            }
          : {
              bg: 'linear-gradient(180deg, #875a26 0%, #573714 100%)',
              border: '#dfb76c',
              text: '#fff8e6',
            };

  return (
    <div
      data-testid={`minion-token-${minion.entityId}`}
      data-entity-id={minion.entityId}
      data-targetable={highlighted ? 'true' : 'false'}
      data-pokemon-type={minion.pokemonType}
      data-finish={minion.finish}
      data-taunt={hasTaunt ? 'true' : 'false'}
      data-divine-shield={hasDivineShield ? 'true' : 'false'}
      data-type-guard={minion.typeGuard ? 'true' : 'false'}
      data-status={activeStatusKind}
      data-confused={isConfused ? 'true' : 'false'}
      data-spell-damage={spellDamage}
      role="button"
      tabIndex={0}
      aria-label={`${minion.name} (${minion.attack}/${minion.health}, ${typeMeta.label}${hasTaunt && !isAsleep ? `, ${t('Taunt')}` : ''}${hasDivineShield ? `, ${t('Divine Shield')}` : ''}${activeStatusKind !== 'none' ? `, ${KEYWORD_META[activeStatusKind].label}` : ''}${isConfused ? `, ${KEYWORD_META.Confuse.label}` : ''}${hasSpellDamage ? `, ${t('Spell Damage +{0}', spellDamage)}` : ''})`}
      title={`${minion.name} · ${minion.attack}/${minion.health} (${typeMeta.label}${activeStatusKind !== 'none' ? ` · ${KEYWORD_META[activeStatusKind].label}` : ''}${isConfused ? ` · ${KEYWORD_META.Confuse.label}` : ''}${hasSpellDamage ? ` · ${t('Spell Damage +{0}', spellDamage)}` : ''})`}
      className={[
        'relative flex h-[138px] w-[112px] select-none flex-col items-center justify-center transition-transform duration-150',
        minion.canAttack ? 'cursor-grab active:cursor-grabbing' : 'cursor-pointer',
        targeted ? 'scale-108 z-30' : 'hover:scale-106 hover:z-30',
        className,
      ]
        .filter(Boolean)
        .join(' ')}
      onPointerDown={(e) => onPointerDown?.(minion, e)}
      onMouseEnter={() => onMouseEnter?.(minion)}
      onMouseLeave={() => onMouseLeave?.(minion)}
      onClick={(e) => onClick?.(minion, e)}
    >
      {/* Grounded elliptical battlefield cast shadow on sandstone floor */}
      <div
        className="pointer-events-none absolute -bottom-1 left-1/2 h-[22px] w-[88px] -translate-x-1/2 rounded-[50%] bg-[#1a0d04]/60 blur-[5px]"
        aria-hidden="true"
      />

      {/* Live Type Effectiveness Damage Preview Badge (only shown on targeting hover) */}
      {damagePreview && (
        <div
          data-testid="damage-preview-badge"
          data-effectiveness={damagePreview.effectiveness}
          data-multiplier={damagePreview.multiplierLabel}
          className="pointer-events-none absolute -top-10 left-1/2 z-40 flex -translate-x-1/2 flex-col items-center whitespace-nowrap rounded-lg border-2 px-2.5 py-1 shadow-[0_6px_14px_rgba(16,8,2,0.85)]"
          style={{
            background: previewBadgePalette.bg,
            borderColor: previewBadgePalette.border,
            color: previewBadgePalette.text,
          }}
        >
          <div className="flex items-center gap-1.5 text-[11px] font-extrabold tracking-wide">
            <span className="rounded bg-black/35 px-1 py-[0.5px] font-mono text-[11px]">
              {damagePreview.multiplierLabel}
            </span>
            <span>
              {damagePreview.effectiveness === 'Immune'
                ? t('0 DMG · Immune')
                : t('{0} DMG', damagePreview.finalDamage)}
            </span>
            {isLethalPreview && (
              <span title={t('Lethal damage')} aria-label={t('Lethal')}>
                <GameIcon name="skull" className="h-4 w-4" />
              </span>
            )}
          </div>
          <span className="text-[9px] font-semibold uppercase tracking-wider opacity-90">
            {hasDivineShield && damagePreview.effectiveness !== 'Immune'
              ? t('Blocked by Divine Shield')
              : damagePreview.label}
          </span>
        </div>
      )}

      {(minion.canAttack || highlighted || targeted) && (
        <span
          className="hs-token-ring"
          data-tone={
            evolveCost !== undefined
              ? 'evolve'
              : targeted
                ? 'target'
                : 'ready'
          }
          aria-hidden="true"
        />
      )}

      {/* Arcane Sapphire-Violet Spell Damage Aura & Orbiting Star Motes */}
      {hasSpellDamage && (
        <div
          data-testid="spell-damage-aura"
          className="hs-token-spell-aura"
          aria-hidden="true"
        >
          <span className="hs-token-spell-mote hs-token-spell-mote--1" />
          <span className="hs-token-spell-mote hs-token-spell-mote--2" />
          <span className="hs-token-spell-mote hs-token-spell-mote--3" />
        </div>
      )}

      {evolvePreview && targeted && (
        <div
          data-testid="evolve-preview-badge"
          className="hs-evolve-preview pointer-events-none"
        >
          <div className="hs-evolve-preview__head">
            <GameIcon name="power" className="h-3.5 w-3.5 shrink-0 text-[#9dffce]" />
            <span>
              → {evolvePreview.targetName} ({evolvePreview.resultingAttack}/{evolvePreview.resultingHealth})
            </span>
            {evolvePreview.savedMana > 0 && (
              <span className="hs-evolve-preview__save">
                {t('-{0} Mana', evolvePreview.savedMana)}
              </span>
            )}
          </div>
          <div className="hs-evolve-preview__perks">
            <span>+{evolvePreview.bonusAttack}/+{evolvePreview.bonusHealth}</span>
            {evolvePreview.healsDamage && <span>{t('Full Heal')}</span>}
            {evolvePreview.unfreezes && <span>{t('Unfreeze')}</span>}
            {evolvePreview.curesStatus && <span>{t('Cures Status')}</span>}
            {evolvePreview.refreshesAttack && <span>{t('Attack Again')}</span>}
            {evolvePreview.grantsRushAndDraw && <span>{t('Rush + Draw')}</span>}
            {!evolvePreview.healsDamage &&
              !evolvePreview.unfreezes &&
              !evolvePreview.curesStatus &&
              !evolvePreview.refreshesAttack &&
              !evolvePreview.grantsRushAndDraw && (
                <span>{t('Full HP · Keeps Buffs')}</span>
              )}
          </div>
        </div>
      )}

      {evolveCost !== undefined && (
        <span
          data-testid="evolve-badge"
          data-active={targeted ? 'true' : 'false'}
          className="hs-evolve-badge"
        >
          <GameIcon name="power" className="h-3.5 w-3.5 text-[#a6ffd0]" />
          <span>{t('Evolve')}</span>
          <b>{evolveCost}</b>
        </span>
      )}

      {minion.isWild && (
        <span
          data-testid="wild-minion-badge"
          title={t('Wild Pokémon — throw a Poké Ball to capture!')}
          className="pointer-events-none absolute -top-1 left-1/2 z-30 inline-flex -translate-x-1/2 items-center gap-1 whitespace-nowrap rounded-full border border-[#f5cc66] bg-[#5c1914]/95 px-2 py-[1px] font-[family-name:var(--pk-display)] text-[11px] leading-tight tracking-wide text-[#fff2c2] shadow-[0_3px_8px_rgba(0,0,0,0.75)]"
        >
          {isGolden ? (
            <GameIcon name="star" className="h-3 w-3 text-[#ffdd72]" />
          ) : (
            assetManifest.items.poke_ball?.iconUrl && (
              <img
                src={assetManifest.items.poke_ball.iconUrl}
                alt=""
                draggable={false}
                className="h-3.5 w-3.5 object-contain"
              />
            )
          )}
          <span>{t('WILD')}</span>
        </span>
      )}

      {hasTaunt && (
        <img
          data-testid="taunt-shield"
          src="/ui/taunt.webp"
          alt=""
          draggable={false}
          className={`hs-token-taunt${isAsleep ? ' opacity-35 grayscale' : ''}`}
        />
      )}

      <div
        className="hs-token-portrait"
        data-stealth={hasStealth ? 'true' : 'false'}
        style={{ backgroundColor: typeMeta.bg, backgroundImage: `url('/ui/types/${minion.pokemonType}.webp')` }}
      >
        {artworkSrc && (
          <img
            src={artworkSrc}
            alt={minion.name}
            draggable={false}
            onError={() => {
              if (fallbackIndex < artworkChain.length - 1) {
                setFallbackState({ key: artworkKey, index: fallbackIndex + 1 });
              }
            }}
          />
        )}
        {isGolden && (
          <>
            <div className="hs-golden-sheen" />
            <div className="hs-golden-prism" />
          </>
        )}
        {hasStealth && <div className="hs-token-mist" />}
        {hasFrozen && <div data-testid="frozen-overlay" className="hs-token-frost" />}
        {isBurned && <div data-testid="status-overlay-Burn" className="hs-token-burn" />}
        {isToxic && <div data-testid="status-overlay-Toxic" className="hs-token-toxic" />}
        {isParalyzed && <div data-testid="status-overlay-Paralyze" className="hs-token-paralyze" />}
        {isAsleep && <div data-testid="status-overlay-Sleep" className="hs-token-sleep" />}
        {isConfused && <div data-testid="status-overlay-Confuse" className="hs-token-confuse" />}
      </div>
      <img src="/ui/token.webp" alt="" draggable={false} className="hs-token-frame" data-golden={isGolden ? 'true' : 'false'} />

      {isGolden && !minion.isWild && (
        <span data-testid="minion-golden-crest" title={t('Shiny')} className="hs-token-golden-crest">
          <GameIcon name="star" className="h-3 w-3" />
        </span>
      )}

      {/* Golden Divine Shield Dome */}
      {hasDivineShield && (
        <div data-testid="divine-shield-dome" className="hs-token-dome" aria-hidden="true" />
      )}

      {/* Cerulean Type Guard Barrier */}
      {minion.typeGuard && (
        <div
          data-testid="type-guard-barrier"
          title={t('Type Guard Active')}
          className="hs-token-guard"
          aria-hidden="true"
        />
      )}

      {/* Subtle Jewel Type Pip inset cleanly at top bezel (no bulky floating pill!) */}
      <span
        data-testid={`minion-type-${minion.pokemonType}`}
        title={typeMeta.label}
        className="pointer-events-none absolute top-[2px] z-20 flex h-[22px] w-[22px] items-center justify-center rounded-full border-[1.5px] text-[9px] shadow-[0_2px_4px_rgba(0,0,0,0.85)]"
        style={{
          backgroundColor: typeMeta.bg,
          borderColor: typeMeta.border,
          color: typeMeta.text,
        }}
      >
        <TypeIcon type={minion.pokemonType} className="h-3.5 w-3.5" />
      </span>

      {/* Active Pokemon Status Pills (top-left primary status, top-right volatile Confusion) */}
      {(isBurned || isToxic || isParalyzed || isAsleep) && (
        <span
          data-testid={`status-badge-${primaryStatus!.kind}`}
          className={`hs-status-pill hs-status-pill--${primaryStatus!.kind.toLowerCase()}`}
          title={KEYWORD_META[primaryStatus!.kind].description}
        >
          {primaryStatus!.kind === 'Toxic'
            ? `${t('Toxic')} ${primaryStatus!.next_damage}`
            : primaryStatus!.kind === 'Sleep'
              ? `${t('Sleep')} ${primaryStatus!.turns_left}`
              : KEYWORD_META[primaryStatus!.kind].label}
        </span>
      )}
      {isConfused && (
        <span
          data-testid="status-badge-Confuse"
          className="hs-status-pill hs-status-pill--confuse"
          title={KEYWORD_META.Confuse.description}
        >
          {t('Confuse')}
        </span>
      )}

      {/* Sleep or Summoning Sickness Zzz indicator */}
      {(isAsleep || (!minion.isEnemy && !minion.canAttack && !hasFrozen)) && (
        <span
          className={`hs-minion-zzz pointer-events-none absolute right-2 top-3 z-25 text-[17px]${isAsleep ? ' text-[#c4b5fd]' : ''}`}
          aria-hidden="true"
        >{t('zZ')}</span>
      )}

      {/* Bottom Keyword Emblem Icons (Spell Damage, ongoing ability, Deathrattle, Poisonous, Lifesteal, Windfury) */}
      {(hasSpellDamage || minion.ongoing || hasDeathrattle || hasPoisonous || hasLifesteal || hasWindfury) && (
        <div className="pointer-events-none absolute bottom-[6px] left-1/2 z-20 flex -translate-x-1/2 items-center gap-0.5 rounded-full border border-[#d6b26a] bg-[#211307] px-1.5 py-[2px] text-[#ffe9bd]">
          {hasSpellDamage && (
            <span
              data-testid="spell-damage-mark"
              title={t('Spell Damage +{0}', spellDamage)}
              className="inline-flex items-center gap-[1px] font-[family-name:var(--pk-display)] text-[11px] leading-none text-[#a8e4ff]"
            >
              <GameIcon name="spell" className="h-3.5 w-3.5 text-[#6fd0ff]" />
              <span>+{spellDamage}</span>
            </span>
          )}
          {minion.ongoing && <span data-testid="ongoing-mark" title={t('Ongoing ability')}><GameIcon name="power" className="h-3.5 w-3.5 text-[#ffd25e]" /></span>}
          {hasDeathrattle && <span title={t('Deathrattle')}><GameIcon name="skull" className="h-3.5 w-3.5" /></span>}
          {hasPoisonous && <span title={t('Poisonous')}><GameIcon name="vial" className="h-3.5 w-3.5 text-[#8ff06a]" /></span>}
          {hasLifesteal && <span title={t('Lifesteal')}><GameIcon name="heart" className="h-3.5 w-3.5 text-[#ff8fa0]" /></span>}
          {hasWindfury && (
            <span
              title={t('Windfury')}
              className={isParalyzed ? 'opacity-35' : undefined}
            >
              <GameIcon name="wind" className="h-3.5 w-3.5 text-[#bfe6ff]" />
            </span>
          )}
        </div>
      )}

      {/* Oversized Hearthstone Gold Attack Badge (Bottom-Left) */}
      <div
        data-testid="minion-attack-badge"
        className="pointer-events-none absolute -bottom-1 -left-1 z-25 flex h-[46px] w-[46px] items-center justify-center"
      >
        <img src="/ui/attack.webp" alt="" draggable={false} className="absolute inset-0 h-full w-full" />
        <span
          className="hs-stat-text relative z-10 text-[22px] leading-none"
          style={{ color: atkColor }}
        >
          {minion.attack}
        </span>
      </div>

      {/* Oversized Hearthstone Crimson Blood-Drop Health Badge (Bottom-Right) */}
      <div
        data-testid="minion-health-badge"
        className="pointer-events-none absolute -bottom-1 right-0 z-25 flex h-[48px] w-[36px] items-center justify-center"
      >
        <img src="/ui/health.webp" alt="" draggable={false} className="absolute inset-0 h-full w-full" />
        <span
          className="hs-stat-text relative z-10 mt-3 text-[22px] leading-none"
          style={{ color: hpColor }}
        >
          {minion.health}
        </span>
      </div>
    </div>
  );
};
