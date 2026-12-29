import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { matchAudio } from '../audio/matchAudio';
import { type HeroClass, type PokemonType } from '../assets/manifest';
import { CardRowFace } from '../components/CardRow';
import { CardView } from '../components/CardView';
import { GameIcon } from '../components/GameIcon';
import { classTone } from '../components/HeroPortrait';
import {
  KEYWORD_META,
  POKEMON_TYPES,
  type CardKeyword,
} from '../components/typeEffectiveness';
import {
  STARTER_CLASS_OPTIONS,
  syncAccountEconomy,
  useAuthStore,
} from '../state/authStore';
import {
  CARD_CATALOG,
  CollectionApiError,
  DECK_SIZE,
  autoBuildDeck,
  buildOwnedMap,
  canAddCardToDeck,
  claimPokedexMilestone,
  craftCard,
  craftCostDust,
  maxCopiesForRarity,
  computeManaCurve,
  createDeck,
  deleteDeck,
  fetchCollection,
  fetchDecks,
  getCatalogCard,
  heroClassToSlug,
  normalizeFinish,
  slugToHeroClass,
  toCardViewData,
  updateDeck,
  type ApiCardFinish,
  type AutoDeckSummary,
  type CatalogCard,
  type CollectionCardItem,
  type DeckArchetype,
  type DeckCardDto,
  type DeckResponse,
  type PokedexSummary,
} from '../state/collectionApi';
import { t } from '../i18n';

export interface DeckBuilderPageProps {
  deckRefreshKey?: number;
  onDecksChanged?: (decks: DeckResponse[]) => void;
  fetchImpl?: typeof fetch;
}

type ScopeFilter = 'all' | 'class' | 'neutral';

const ALL_KEYWORDS = Object.keys(KEYWORD_META) as CardKeyword[];
const MANA_BUCKETS = [0, 1, 2, 3, 4, 5, 6, 7] as const;
const ARCHETYPE_OPTIONS: ReadonlyArray<{ id: DeckArchetype; label: string }> = [
  { id: 'auto', label: 'Auto' },
  { id: 'aggro', label: 'Aggro' },
  { id: 'midrange', label: 'Midrange' },
  { id: 'control', label: 'Control' },
];

function archetypeLabel(arch: DeckArchetype): string {
  switch (arch) {
    case 'aggro':
      return t('Aggro');
    case 'midrange':
      return t('Midrange');
    case 'control':
      return t('Control');
    case 'auto':
    default:
      return t('Auto');
  }
}

interface GroupedDeckEntry {
  cardId: string;
  finish: ApiCardFinish;
  count: number;
  card: CatalogCard | undefined;
}

export const DeckBuilderPage: React.FC<DeckBuilderPageProps> = ({
  deckRefreshKey = 0,
  onDecksChanged,
  fetchImpl = fetch,
}) => {
  const auth = useAuthStore();
  const sessionToken = auth.sessionToken;

  const initialHeroClass = slugToHeroClass(auth.account?.starter_class ?? 'esper');

  const [collectionItems, setCollectionItems] = useState<CollectionCardItem[]>([]);
  const [dustBalance, setDustBalance] = useState<number>(auth.account?.dust ?? 0);
  const [pokedex, setPokedex] = useState<PokedexSummary | null>(null);
  const [craftingCardKey, setCraftingCardKey] = useState<string | null>(null);
  const [claimingMilestoneId, setClaimingMilestoneId] = useState<string | null>(null);
  const [savedDecks, setSavedDecks] = useState<DeckResponse[]>([]);
  const [selectedClass, setSelectedClass] = useState<HeroClass>(initialHeroClass);
  const [activeDeckId, setActiveDeckId] = useState<number | null>(null);
  const [deckName, setDeckName] = useState<string>(t('{0} League Deck', t(initialHeroClass)));
  const [deckCards, setDeckCards] = useState<DeckCardDto[]>([]);
  const [archetype, setArchetype] = useState<DeckArchetype>('auto');
  const [variationSeed, setVariationSeed] = useState<number>(0);
  const [autoSummary, setAutoSummary] = useState<AutoDeckSummary | null>(null);

  // Filters
  const [searchQuery, setSearchQuery] = useState('');
  const [scopeFilter, setScopeFilter] = useState<ScopeFilter>('all');
  const [manaFilter, setManaFilter] = useState<number | 'all'>('all');
  const [keywordFilter, setKeywordFilter] = useState<CardKeyword | 'all'>('all');
  const [typeFilter, setTypeFilter] = useState<PokemonType | 'all'>('all');
  const [goldenOnly, setGoldenOnly] = useState(false);
  const [ownedOnly, setOwnedOnly] = useState(false);

  // UI status
  const [isLoading, setIsLoading] = useState(true);
  const [isSaving, setIsSaving] = useState(false);
  const [isAutoBuilding, setIsAutoBuilding] = useState(false);
  const [deletingDeckId, setDeletingDeckId] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [statusToast, setStatusToast] = useState<string | null>(null);

  const activeDeckIdRef = useRef<number | null>(activeDeckId);
  activeDeckIdRef.current = activeDeckId;
  const deckCardCountRef = useRef<number>(deckCards.length);
  deckCardCountRef.current = deckCards.length;
  const autoBuildSeqRef = useRef<number>(0);

  const loadData = useCallback(async () => {
    if (!sessionToken) {
      setIsLoading(false);
      return;
    }
    setIsLoading(true);
    setError(null);
    try {
      const [col, decks] = await Promise.all([
        fetchCollection(sessionToken, fetchImpl),
        fetchDecks(sessionToken, fetchImpl),
      ]);
      setCollectionItems(col.cards);
      if (typeof col.dust === 'number') setDustBalance(col.dust);
      if (col.pokedex) setPokedex(col.pokedex);
      setSavedDecks(decks);
      onDecksChanged?.(decks);
      syncAccountEconomy({
        gold: col.gold,
        ...(typeof col.dust === 'number' ? { dust: col.dust } : {}),
        welcome_packs_remaining: col.welcome_packs_remaining,
        pity_counter: col.pity_counter,
      });

      if (decks.length > 0 && activeDeckIdRef.current === null && deckCardCountRef.current === 0) {
        const first = decks[0];
        setActiveDeckId(first.id);
        setSelectedClass(slugToHeroClass(first.hero_class));
        setDeckName(first.name);
        setDeckCards(
          first.cards.map((c) => ({
            card_id: c.card_id,
            finish: normalizeFinish(c.finish),
          })),
        );
      }
    } catch (err) {
      setError(
        err instanceof Error
          ? err.message
          : t('Could not load your card collection and decks.'),
      );
    } finally {
      setIsLoading(false);
    }
  }, [sessionToken, fetchImpl]);

  useEffect(() => {
    void loadData();
  }, [loadData, deckRefreshKey]);

  const ownedMap = useMemo(() => buildOwnedMap(collectionItems), [collectionItems]);
  // How many owned cards could go into one deck of this class: its own cards and Neutral ones
  const usableCount = useMemo(
    () =>
      CARD_CATALOG.reduce((sum, card) => {
        if (card.heroClass !== selectedClass && card.heroClass !== 'Neutral') return sum;
        const owned = ownedMap.get(card.cardId);
        const copies = (owned?.normal ?? 0) + (owned?.golden ?? 0);
        return sum + Math.min(copies, maxCopiesForRarity(card.rarity));
      }, 0),
    [ownedMap, selectedClass],
  );

  const deckCountMap = useMemo(() => {
    const map = new Map<string, { normal: number; golden: number }>();
    for (const entry of deckCards) {
      const cur = map.get(entry.card_id) ?? { normal: 0, golden: 0 };
      if (normalizeFinish(entry.finish) === 'golden') {
        cur.golden += 1;
      } else {
        cur.normal += 1;
      }
      map.set(entry.card_id, cur);
    }
    return map;
  }, [deckCards]);

  const filteredCards = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return CARD_CATALOG.filter((card) => {
      // Only cards eligible for the selected class (selected class + Neutral)
      if (card.heroClass !== selectedClass && card.heroClass !== 'Neutral') {
        return false;
      }
      if (scopeFilter === 'class' && card.heroClass !== selectedClass) return false;
      if (scopeFilter === 'neutral' && card.heroClass !== 'Neutral') return false;

      if (manaFilter !== 'all') {
        if (manaFilter === 7 ? card.cost < 7 : card.cost !== manaFilter) return false;
      }
      if (keywordFilter !== 'all' && !card.keywords.includes(keywordFilter)) return false;
      if (typeFilter !== 'all' && card.pokemonType !== typeFilter) return false;

      const owned = ownedMap.get(card.cardId) ?? { normal: 0, golden: 0 };
      if (goldenOnly && owned.golden <= 0) return false;
      if (ownedOnly && owned.normal + owned.golden <= 0) return false;

      if (q.length > 0) {
        const hay = `${card.name} ${card.text} ${card.pokemonType} ${card.keywords.join(' ')}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    }).sort((a, b) => {
      const ownedA = ownedMap.get(a.cardId);
      const ownedB = ownedMap.get(b.cardId);
      const hasA = (ownedA?.normal ?? 0) + (ownedA?.golden ?? 0) > 0 ? 0 : 1;
      const hasB = (ownedB?.normal ?? 0) + (ownedB?.golden ?? 0) > 0 ? 0 : 1;
      if (hasA !== hasB) return hasA - hasB;
      if (a.cost !== b.cost) return a.cost - b.cost;
      return a.name.localeCompare(b.name);
    });
  }, [
    selectedClass,
    scopeFilter,
    manaFilter,
    keywordFilter,
    typeFilter,
    goldenOnly,
    ownedOnly,
    searchQuery,
    ownedMap,
  ]);

  const manaCurve = useMemo(() => computeManaCurve(deckCards), [deckCards]);
  const maxManaBucket = useMemo(() => Math.max(1, ...manaCurve), [manaCurve]);

  const deckStats = useMemo(() => {
    let totalCost = 0;
    let minions = 0;
    let nonMinions = 0;
    for (const entry of deckCards) {
      const card = getCatalogCard(entry.card_id);
      if (!card) continue;
      totalCost += card.cost;
      if (card.kind === 'Minion') minions += 1;
      else nonMinions += 1;
    }
    const avgCost = deckCards.length > 0 ? totalCost / deckCards.length : 0;
    return { avgCost, minions, nonMinions };
  }, [deckCards]);

  const groupedDeckList = useMemo<GroupedDeckEntry[]>(() => {
    const map = new Map<string, GroupedDeckEntry>();
    for (const entry of deckCards) {
      const finish = normalizeFinish(entry.finish);
      const key = `${entry.card_id}::${finish}`;
      const existing = map.get(key);
      if (existing) {
        existing.count += 1;
      } else {
        map.set(key, {
          cardId: entry.card_id,
          finish,
          count: 1,
          card: getCatalogCard(entry.card_id),
        });
      }
    }
    return Array.from(map.values()).sort((a, b) => {
      const costDiff = (a.card?.cost ?? 0) - (b.card?.cost ?? 0);
      if (costDiff !== 0) return costDiff;
      const nameDiff = (a.card?.name ?? a.cardId).localeCompare(b.card?.name ?? b.cardId);
      if (nameDiff !== 0) return nameDiff;
      return a.finish === 'golden' ? -1 : 1;
    });
  }, [deckCards]);

  const handleSelectClass = (heroClass: HeroClass) => {
    autoBuildSeqRef.current += 1;
    if (heroClass !== selectedClass) matchAudio.playUiSelect();
    setSelectedClass(heroClass);
    setVariationSeed(0);
    setAutoSummary(null);
    setError(null);
    setStatusToast(null);
    // Keep Neutral cards, drop cards from other classes, and detach saved deck if class changed
    setDeckCards((prev) =>
      prev.filter((entry) => {
        const card = getCatalogCard(entry.card_id);
        return card && (card.heroClass === 'Neutral' || card.heroClass === heroClass);
      }),
    );
    if (activeDeckId !== null) {
      const currentSaved = savedDecks.find((d) => d.id === activeDeckId);
      if (currentSaved && slugToHeroClass(currentSaved.hero_class) !== heroClass) {
        setActiveDeckId(null);
        setDeckName(t('{0} League Deck', t(heroClass)));
      }
    }
  };

  const handleAddCard = (cardId: string, finish: ApiCardFinish) => {
    setError(null);
    setStatusToast(null);
    const check = canAddCardToDeck(cardId, finish, deckCards, ownedMap, selectedClass);
    if (!check.allowed) {
      matchAudio.playUiError();
      return;
    }
    matchAudio.playDeckAdd();
    setAutoSummary(null);
    setVariationSeed(0);
    setDeckCards((prev) => [...prev, { card_id: cardId, finish }]);
  };

  const handleCraftCard = async (card: CatalogCard, finish: ApiCardFinish) => {
    if (!sessionToken || craftingCardKey !== null) return;
    const cost = craftCostDust(card.rarity, finish);
    if (dustBalance < cost) {
      matchAudio.playUiError();
      setError(t('Need {0} Pocket Dust to craft {1}.', cost, card.name));
      return;
    }
    setCraftingCardKey(`${card.cardId}:${finish}`);
    setError(null);
    setStatusToast(null);
    try {
      const res = await craftCard(sessionToken, card.cardId, finish, fetchImpl);
      matchAudio.playCardFlip();
      setDustBalance(res.dust_balance);
      syncAccountEconomy({ dust: res.dust_balance });
      setCollectionItems((prev) => {
        const exists = prev.some((item) => item.card_id === res.card_id);
        if (exists) {
          return prev.map((item) =>
            item.card_id === res.card_id
              ? { ...item, normal_count: res.normal_count, golden_count: res.golden_count }
              : item,
          );
        }
        return [
          ...prev,
          { card_id: res.card_id, normal_count: res.normal_count, golden_count: res.golden_count },
        ];
      });
      setStatusToast(t('Crafted {0} (-{1} Dust)!', card.name, res.dust_spent));
      void fetchCollection(sessionToken, fetchImpl)
        .then((fresh) => {
          if (fresh.pokedex) setPokedex(fresh.pokedex);
        })
        .catch(() => {});
    } catch (err) {
      matchAudio.playUiError();
      setError(err instanceof Error ? err.message : t('Could not craft card.'));
    } finally {
      setCraftingCardKey(null);
    }
  };

  const handleClaimPokedex = async (milestoneId: string) => {
    if (!sessionToken || claimingMilestoneId !== null) return;
    setClaimingMilestoneId(milestoneId);
    setError(null);
    setStatusToast(null);
    try {
      const res = await claimPokedexMilestone(sessionToken, milestoneId, fetchImpl);
      matchAudio.playCoinClink();
      setDustBalance(res.dust_balance);
      setPokedex(res.pokedex);
      const nextClaimable =
        typeof auth.account?.claimable_quests_count === 'number'
          ? Math.max(0, auth.account.claimable_quests_count - 1)
          : undefined;
      syncAccountEconomy({
        gold: res.gold_balance,
        dust: res.dust_balance,
        ...(nextClaimable !== undefined ? { claimable_quests_count: nextClaimable } : {}),
      });
      setStatusToast(
        t('Pokédex reward claimed: +{0}G · +{1} Dust!', res.reward_gold, res.reward_dust),
      );
    } catch (err) {
      matchAudio.playUiError();
      setError(err instanceof Error ? err.message : t('Could not claim Pokédex reward.'));
    } finally {
      setClaimingMilestoneId(null);
    }
  };

  const handleCardTileClick = (card: CatalogCard) => {
    const owned = ownedMap.get(card.cardId) ?? { normal: 0, golden: 0 };
    if (owned.normal + owned.golden <= 0) {
      // Strictly non-addable when unowned.
      matchAudio.playUiError();
      return;
    }
    const preferGolden = goldenOnly || owned.golden > 0;
    const primaryFinish: ApiCardFinish = preferGolden ? 'golden' : 'normal';
    const fallbackFinish: ApiCardFinish = preferGolden ? 'normal' : 'golden';

    if (canAddCardToDeck(card.cardId, primaryFinish, deckCards, ownedMap, selectedClass).allowed) {
      handleAddCard(card.cardId, primaryFinish);
    } else if (
      canAddCardToDeck(card.cardId, fallbackFinish, deckCards, ownedMap, selectedClass).allowed
    ) {
      handleAddCard(card.cardId, fallbackFinish);
    } else {
      matchAudio.playUiError();
    }
  };

  const handleRemoveDeckCard = (cardId: string, finish: ApiCardFinish) => {
    setError(null);
    setStatusToast(null);
    matchAudio.playDeckRemove();
    setAutoSummary(null);
    setVariationSeed(0);
    setDeckCards((prev) => {
      const idx = prev.findIndex(
        (c) => c.card_id === cardId && normalizeFinish(c.finish) === finish,
      );
      if (idx === -1) return prev;
      return [...prev.slice(0, idx), ...prev.slice(idx + 1)];
    });
  };

  const handleStartNewDeck = () => {
    matchAudio.playUiClick();
    setActiveDeckId(null);
    setDeckName(t('{0} League Deck', t(selectedClass)));
    setDeckCards([]);
    setAutoSummary(null);
    setVariationSeed(0);
    setError(null);
    setStatusToast(null);
  };

  const handleLoadSavedDeck = (deck: DeckResponse) => {
    matchAudio.playUiSelect();
    setActiveDeckId(deck.id);
    setSelectedClass(slugToHeroClass(deck.hero_class));
    setDeckName(deck.name);
    setAutoSummary(null);
    setVariationSeed(0);
    setDeckCards(
      deck.cards.map((c) => ({
        card_id: c.card_id,
        finish: normalizeFinish(c.finish),
      })),
    );
    setError(null);
    setStatusToast(t('Loaded "{0}".', deck.name));
  };

  const handleSelectArchetype = (next: DeckArchetype) => {
    if (next !== archetype) matchAudio.playUiClick();
    setArchetype(next);
    setVariationSeed(0);
  };

  const handleAutoBuild = async (mode: 'smart' | 'rebuild' = 'smart') => {
    if (!sessionToken || isAutoBuilding) return;
    const reqSeq = ++autoBuildSeqRef.current;
    const startingActiveDeckId = activeDeckIdRef.current;
    setIsAutoBuilding(true);
    setError(null);
    setStatusToast(null);

    const isPartialComplete =
      mode === 'smart' && deckCards.length > 0 && deckCards.length < DECK_SIZE;
    const lockedCards = isPartialComplete
      ? deckCards.map((c) => ({
          card_id: c.card_id,
          finish: normalizeFinish(c.finish),
        }))
      : [];
    const nextSeed = !isPartialComplete && variationSeed > 0 ? variationSeed : undefined;

    try {
      const built = await autoBuildDeck(
        sessionToken,
        {
          hero_class: heroClassToSlug(selectedClass),
          archetype,
          locked_cards: lockedCards,
          prefer_golden: true,
          ...(nextSeed !== undefined ? { seed: nextSeed } : {}),
        },
        fetchImpl,
      );
      if (
        autoBuildSeqRef.current !== reqSeq ||
        activeDeckIdRef.current !== startingActiveDeckId
      ) {
        return;
      }
      setSelectedClass(slugToHeroClass(built.hero_class));
      setDeckCards(
        built.cards.map((c) => ({
          card_id: c.card_id,
          finish: normalizeFinish(c.finish),
        })),
      );
      setAutoSummary(built.summary);
      setVariationSeed((prev) => (isPartialComplete ? 1 : prev + 1));
      matchAudio.playDeckSave();
      const resolvedLabel = archetypeLabel(built.summary.resolved_archetype);
      const avgText = built.summary.average_cost.toFixed(1);
      if (isPartialComplete) {
        setStatusToast(
          t(
            'Completed {0} deck ({1} kept · Avg {2} mana). Click Save Deck to store.',
            resolvedLabel,
            lockedCards.length,
            avgText,
          ),
        );
      } else {
        setStatusToast(
          t(
            'Auto-built {0} deck (Avg {1} mana · {2} evo). Click Save Deck to store.',
            resolvedLabel,
            avgText,
            built.summary.evolution_pairs.length,
          ),
        );
      }
    } catch (err) {
      matchAudio.playUiError();
      setError(
        err instanceof CollectionApiError
          ? err.message
          : t('Could not auto-build a 30-card starter deck yet. Open more Welcome Packs first.'),
      );
    } finally {
      setIsAutoBuilding(false);
    }
  };

  const handleSaveDeck = async () => {
    if (!sessionToken || isSaving) return;
    const trimmedName = deckName.trim();
    if (!trimmedName) {
      matchAudio.playUiError();
      setError(t('Enter a deck name before saving.'));
      return;
    }
    if (deckCards.length !== DECK_SIZE) {
      matchAudio.playUiError();
      setError(t('A legal League deck requires exactly {0} cards (currently {1}).', DECK_SIZE, deckCards.length));
      return;
    }

    setIsSaving(true);
    setError(null);
    setStatusToast(null);

    const payload = {
      name: trimmedName,
      hero_class: heroClassToSlug(selectedClass),
      cards: deckCards.map((c) => ({
        card_id: c.card_id,
        finish: normalizeFinish(c.finish),
      })),
    };

    try {
      const saved =
        activeDeckId !== null
          ? await updateDeck(sessionToken, activeDeckId, payload, fetchImpl)
          : await createDeck(sessionToken, payload, fetchImpl);
      setActiveDeckId(saved.id);
      setDeckName(saved.name);
      setSavedDecks((prev) => {
        const next = [saved, ...prev.filter((d) => d.id !== saved.id)];
        onDecksChanged?.(next);
        return next;
      });
      matchAudio.playDeckSave();
      setStatusToast(t('Saved "{0}" (30/30 verified by server)!', saved.name));
    } catch (err) {
      matchAudio.playUiError();
      setError(
        err instanceof CollectionApiError
          ? `${err.code}: ${err.message}`
          : t('Could not save deck. Please verify all 30 cards are owned.'),
      );
    } finally {
      setIsSaving(false);
    }
  };

  const handleDeleteDeck = async (deckId: number) => {
    if (!sessionToken || deletingDeckId !== null) return;
    setDeletingDeckId(deckId);
    setError(null);
    setStatusToast(null);
    try {
      await deleteDeck(sessionToken, deckId, fetchImpl);
      setSavedDecks((prev) => {
        const next = prev.filter((d) => d.id !== deckId);
        onDecksChanged?.(next);
        return next;
      });
      if (activeDeckId === deckId) {
        setActiveDeckId(null);
        setDeckCards([]);
      }
      matchAudio.playDeckRemove();
      setStatusToast(t('Deck removed from your ledger.'));
    } catch (err) {
      matchAudio.playUiError();
      setError(err instanceof Error ? err.message : t('Could not delete deck.'));
    } finally {
      setDeletingDeckId(null);
    }
  };

  const canSave =
    deckCards.length === DECK_SIZE && deckName.trim().length > 0 && !isSaving && !isLoading;

  return (
    <div
      data-testid="deck-builder-page"
      className="pk-stage flex flex-col gap-4 px-4 pb-3 pt-2 lg:flex-row lg:overflow-hidden"
    >
      <section className="mx-auto flex w-full min-w-0 max-w-[1100px] flex-col lg:min-h-0 lg:flex-1">
        <div
          data-testid="deck-class-selector"
          className="pk-scroll flex shrink-0 gap-1 overflow-x-auto overflow-y-hidden px-5 pt-0.5"
        >
          {STARTER_CLASS_OPTIONS.map((opt) => (
            <button
              key={opt.slug}
              type="button"
              data-testid={`class-tab-${opt.slug}`}
              aria-pressed={opt.heroClass === selectedClass}
              onClick={() => handleSelectClass(opt.heroClass)}
              className="pk-bookmark min-w-[74px] flex-1"
              style={classTone(opt)}
            >
              <img src={opt.hero.trainerPortrait} alt="" className="h-8 w-8 rounded-full object-cover object-top" />
              {opt.displayLabel}
            </button>
          ))}
        </div>

        {pokedex && (
          <div
            data-testid="pokedex-progress-bar"
            className="pk-wood mb-1.5 flex shrink-0 flex-wrap items-center justify-between gap-2 ![border-image-width:22px] px-3 py-1.5"
          >
            <div className="flex flex-wrap items-center gap-3 text-[15px] font-bold text-[#ffe6b4]">
              <span className="pk-title text-[17px]">
                {t('Pokédex')}: {pokedex.unique_owned} / {pokedex.total_collectible}
              </span>
              <span className="text-[#ffd766]">
                {t('Shiny')}: {pokedex.shiny_unique_owned}
              </span>
              <span className="inline-flex items-center gap-1 text-[#9edfff]">
                <span className="pk-dust !h-4 !w-4" aria-hidden="true" />
                {dustBalance} {t('Dust')}
              </span>
            </div>
            <div className="flex flex-wrap items-center gap-1.5">
              {pokedex.milestones.map((m) =>
                m.claimable ? (
                  <button
                    key={m.id}
                    type="button"
                    data-testid={`claim-pokedex-${m.id}`}
                    disabled={claimingMilestoneId === m.id}
                    onClick={() => void handleClaimPokedex(m.id)}
                    className="pk-btn pk-btn--small !py-0.5 text-[13px]"
                  >
                    {t('Claim {0} (+{1}G / +{2}D)', m.threshold, m.reward_gold, m.reward_dust)}
                  </button>
                ) : (
                  <span
                    key={m.id}
                    className={`rounded px-2 py-0.5 text-[12px] font-bold ${
                      m.claimed
                        ? 'bg-[#2b6b1c]/80 text-[#dcffd0]'
                        : 'bg-[#2b1a0d]/80 text-[#bfa682]'
                    }`}
                  >
                    {m.threshold}
                    {m.claimed ? ' ✓' : ''}
                  </span>
                ),
              )}
            </div>
          </div>
        )}

        <div className="pk-book h-[70dvh] p-4 lg:h-auto lg:min-h-0 lg:flex-1">
          <div
            data-testid="collection-grid"
            className="pk-scroll grid h-full grid-cols-2 max-sm:[&>*]:[zoom:0.86] content-start gap-x-3 gap-y-5 px-2 pt-3 sm:grid-cols-4"
          >
            {isLoading ? (
              <p className="col-span-full py-16 text-center text-[20px] font-semibold">{t('Opening your collection...')}</p>
            ) : filteredCards.length === 0 ? (
              <p className="col-span-full py-16 text-center text-[20px] font-semibold">{t('No cards match these filters.')}</p>
            ) : (
              filteredCards.map((card) => {
                const owned = ownedMap.get(card.cardId) ?? { normal: 0, golden: 0 };
                const isOwned = owned.normal + owned.golden > 0;
                const inDeck = deckCountMap.get(card.cardId) ?? { normal: 0, golden: 0 };
                const previewFinish: ApiCardFinish = owned.golden > 0 ? 'golden' : 'normal';

                return (
                  <div
                    key={card.cardId}
                    data-testid={`collection-card-${card.cardId}`}
                    data-owned={isOwned ? 'true' : 'false'}
                    data-unowned={isOwned ? 'false' : 'true'}
                    className={`flex flex-col items-center gap-2.5 ${isOwned ? '' : 'opacity-75'}`}
                  >
                    <div
                      onClick={() => handleCardTileClick(card)}
                      className={
                        isOwned
                          ? 'cursor-pointer transition-transform duration-150 hover:-translate-y-1.5 hover:scale-[1.05]'
                          : 'cursor-not-allowed opacity-65 grayscale'
                      }
                    >
                      <CardView card={toCardViewData(card, previewFinish)} size="sm" hoverable={false} />
                    </div>

                    <div data-testid={`owned-counts-${card.cardId}`} className="flex min-h-9 flex-wrap items-center justify-center gap-1.5">
                      {isOwned ? (
                        (['normal', 'golden'] as const).map((finish) => (
                          <button
                            key={finish}
                            type="button"
                            data-testid={`add-${finish}-${card.cardId}`}
                            disabled={
                              !canAddCardToDeck(card.cardId, finish, deckCards, ownedMap, selectedClass).allowed
                            }
                            onClick={() => handleAddCard(card.cardId, finish)}
                            aria-label={t('Add {0} {1}', t(finish), card.name)}
                            title={t('{0} in deck, {1} owned', inDeck[finish], owned[finish])}
                            className={`pk-btn pk-btn--small !gap-1 !px-2.5 ${finish === 'normal' ? 'pk-btn--stone' : ''}`}
                          >
                            {finish === 'golden' && <GameIcon name="star" className="h-3.5 w-3.5" />}
                            <span>
                              {inDeck[finish]}/<span data-testid={`owned-${finish}-${card.cardId}`}>{owned[finish]}</span>
                            </span>
                          </button>
                        ))
                      ) : (
                        <span
                          data-testid={`unowned-badge-${card.cardId}`}
                          className="inline-flex items-center gap-1 text-[15px] font-bold text-[#5b3a1c]"
                        >
                          <GameIcon name="lock" className="h-4 w-4" /> {t('Not owned')}
                        </span>
                      )}
                      {owned.normal < maxCopiesForRarity(card.rarity) && (
                        <button
                          type="button"
                          data-testid={`craft-normal-${card.cardId}`}
                          disabled={
                            dustBalance < craftCostDust(card.rarity, 'normal') ||
                            craftingCardKey !== null
                          }
                          onClick={() => void handleCraftCard(card, 'normal')}
                          title={t('Craft Normal for {0} Pocket Dust', craftCostDust(card.rarity, 'normal'))}
                          className="pk-btn pk-btn--stone pk-btn--small !gap-1 !px-2 !text-[12px]"
                        >
                          <span className="pk-dust !h-3 !w-3" aria-hidden="true" />
                          {craftCostDust(card.rarity, 'normal')}
                        </button>
                      )}
                    </div>
                  </div>
                );
              })
            )}
          </div>
        </div>

        <div className="pk-wood mt-2 flex shrink-0 flex-wrap xl:flex-nowrap items-center justify-center gap-x-2.5 gap-y-2 ![border-image-width:26px] px-3 py-2">
          <div className="flex items-center gap-0.5" role="group" aria-label={t('Filter by mana cost')}>
            <button
              type="button"
              data-testid="filter-mana-all"
              aria-pressed={manaFilter === 'all'}
              onClick={() => {
                matchAudio.playUiClick();
                setManaFilter('all');
              }}
              className="pk-tab !min-h-9 !px-2 !py-1"
            >{t('All')}</button>
            {MANA_BUCKETS.map((cost) => (
              <button
                key={cost}
                type="button"
                data-testid={`filter-mana-${cost}`}
                aria-pressed={manaFilter === cost}
                aria-label={cost === 7 ? t('7 or more mana') : t('{0} mana', cost)}
                onClick={() => {
                  matchAudio.playUiClick();
                  setManaFilter(cost);
                }}
                className="pk-mana-hex pkst-mana-pick h-8 w-7 cursor-pointer text-[16px]"
              >
                {cost === 7 ? '7+' : cost}
              </button>
            ))}
          </div>

          <input
            type="search"
            aria-label={t('Search cards')}
            data-testid="collection-search-input"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder={t('Search')}
            className="pk-input pkst-filter w-[96px]"
          />
          <select
            aria-label={t('Filter by keyword')}
            data-testid="filter-keyword"
            value={keywordFilter}
            onChange={(e) => {
              matchAudio.playUiClick();
              setKeywordFilter(e.target.value as CardKeyword | 'all');
            }}
            className="pk-input pkst-filter w-[112px]"
          >
            <option value="all">{t('Keywords')}</option>
            {ALL_KEYWORDS.map((kw) => (
              <option key={kw} value={kw}>
                {KEYWORD_META[kw].label}
              </option>
            ))}
          </select>
          <select
            aria-label={t('Filter by Pokemon type')}
            data-testid="filter-type"
            value={typeFilter}
            onChange={(e) => {
              matchAudio.playUiClick();
              setTypeFilter(e.target.value as PokemonType | 'all');
            }}
            className="pk-input pkst-filter w-[84px]"
          >
            <option value="all">{t('Types')}</option>
            {POKEMON_TYPES.map((type) => (
              <option key={type} value={type}>
                {t(type)}
              </option>
            ))}
          </select>
          <div className="flex items-center" role="group" aria-label={t('Filter by class')}>
            {(['all', 'class', 'neutral'] as const).map((scope) => (
              <button
                key={scope}
                type="button"
                data-testid={`filter-scope-${scope}`}
                aria-pressed={scopeFilter === scope}
                onClick={() => {
                  matchAudio.playUiClick();
                  setScopeFilter(scope);
                }}
                className="pk-tab !min-h-9 !px-2 !py-1 capitalize"
              >
                {t(scope)}
              </button>
            ))}
          </div>
          <label className="flex cursor-pointer items-center gap-1.5 text-[16px] font-semibold">
            <input
              type="checkbox"
              data-testid="filter-golden-only"
              checked={goldenOnly}
              onChange={(e) => {
                matchAudio.playUiClick();
                setGoldenOnly(e.target.checked);
              }}
              className="h-5 w-5 accent-[#d99f32]"
            />
            {t('Golden')}
          </label>
          <label className="flex cursor-pointer items-center gap-1.5 text-[16px] font-semibold">
            <input
              type="checkbox"
              data-testid="filter-owned-only"
              checked={ownedOnly}
              onChange={(e) => {
                matchAudio.playUiClick();
                setOwnedOnly(e.target.checked);
              }}
              className="h-5 w-5 accent-[#d99f32]"
            />
            {t('Owned')}
          </label>
        </div>
      </section>

      <aside className="pk-wood mx-auto flex w-full max-w-[420px] shrink-0 flex-col gap-2.5 p-3 lg:min-h-0 lg:w-[296px]">
        <div data-testid="saved-decks-list" className="pk-scroll flex max-h-[92px] shrink-0 flex-col gap-1.5 p-0.5">
          <button
            type="button"
            data-testid="new-deck-button"
            onClick={handleStartNewDeck}
            className="pk-btn pk-btn--stone pk-btn--small shrink-0"
          >{t('+ New Deck')}</button>
          {savedDecks.map((saved) => (
            <div key={saved.id} className="flex shrink-0 items-center gap-1.5">
              <button
                type="button"
                data-testid={`load-deck-${saved.id}`}
                aria-pressed={saved.id === activeDeckId}
                onClick={() => handleLoadSavedDeck(saved)}
                className="pk-tab !min-h-9 min-w-0 flex-1 truncate !py-1 text-left"
              >
                {saved.name}
              </button>
              <button
                type="button"
                data-testid={`delete-deck-${saved.id}`}
                aria-label={t('Delete {0}', saved.name)}
                disabled={deletingDeckId !== null}
                onClick={() => void handleDeleteDeck(saved.id)}
                className="h-9 w-9 shrink-0 cursor-pointer font-[family-name:var(--pk-display)] text-[21px] text-[#ff9a86] hover:text-white disabled:opacity-45"
              >
                ×
              </button>
            </div>
          ))}
        </div>

        <input
          type="text"
          aria-label={t('Deck name')}
          data-testid="deck-name-input"
          value={deckName}
          maxLength={48}
          onChange={(e) => setDeckName(e.target.value)}
          placeholder={t('Deck name')}
          className="pk-input shrink-0 text-center"
        />

        {error && (
          <div role="alert" data-testid="deck-error" className="pk-message pk-message--error shrink-0">
            {error}
          </div>
        )}
        {statusToast && (
          <div role="status" data-testid="deck-status-toast" className="pk-message pk-message--good shrink-0 !py-1.5">
            {statusToast}
          </div>
        )}

        <div data-testid="deck-list" className="pk-socket pk-scroll flex h-[340px] flex-col gap-1.5 p-2 lg:h-auto lg:flex-1">
          {groupedDeckList.length === 0 ? (
            <p className="m-auto px-3 text-center text-[18px] font-semibold text-[#dcc299]">{t('Click cards in the book to add them, or let us build a deck for you.')}</p>
          ) : (
            groupedDeckList.map((entry) => (
              <button
                key={`${entry.cardId}-${entry.finish}`}
                type="button"
                data-testid={`remove-deck-card-${entry.cardId}-${entry.finish}`}
                onClick={() => handleRemoveDeckCard(entry.cardId, entry.finish)}
                title={t('Click to remove one copy')}
                className="pk-deck-row shrink-0"
              >
                <CardRowFace
                  cardId={entry.cardId}
                  card={entry.card}
                  count={entry.count}
                  golden={entry.finish === 'golden'}
                />
              </button>
            ))
          )}
        </div>

        <div className="flex shrink-0 items-end gap-3">
          <div data-testid="mana-curve-chart" className="grid h-[54px] flex-1 grid-cols-8 items-end gap-1" aria-label={t('Mana curve')}>
            {manaCurve.map((count, idx) => (
              <div
                key={idx}
                data-testid={`mana-curve-bar-${idx}`}
                title={t('{0} cards at {1} mana', count, idx === 7 ? '7+' : idx)}
                className="flex h-full flex-col items-center justify-end"
              >
                <div
                  className="w-full rounded-t-[3px] bg-gradient-to-t from-[#12468f] to-[#6cc4ff]"
                  style={{ height: `${count > 0 ? Math.max(12, (count / maxManaBucket) * 64) : 4}%` }}
                />
                <span className="font-[family-name:var(--pk-display)] text-[13px] leading-[17px] text-[#dcc299]">
                  {idx === 7 ? '7+' : idx}
                </span>
              </div>
            ))}
          </div>
          <span
            data-testid="deck-card-count"
            className={`pk-title text-[24px] ${deckCards.length === DECK_SIZE ? '!text-[#8ff06a]' : ''}`}
          >
            {deckCards.length} / {DECK_SIZE}
          </span>
        </div>

        {deckCards.length > 0 && (
          <div
            data-testid="deck-analysis-bar"
            className="pk-socket shrink-0 px-2.5 py-1.5 text-[13px] font-semibold leading-snug text-[#dcc299]"
          >
            <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-0.5">
              <span>
                {autoSummary
                  ? `${archetypeLabel(autoSummary.resolved_archetype)} · `
                  : ''}
                {t('Avg {0}', deckStats.avgCost.toFixed(1))} ·{' '}
                {t('{0}M / {1}S', deckStats.minions, deckStats.nonMinions)}
              </span>
              {autoSummary && autoSummary.evolution_pairs.length > 0 && (
                <span className="text-[#9edfff]">
                  {t('Evo ×{0}', autoSummary.evolution_pairs.length)}
                </span>
              )}
            </div>
            {autoSummary && autoSummary.synergy_tags.length > 0 && (
              <div className="mt-0.5 truncate text-[12px] text-[#ffe6b4]">
                {autoSummary.synergy_tags.map((tag) => t(tag)).join(' · ')}
              </div>
            )}
          </div>
        )}

        <div
          data-testid="auto-build-archetype-selector"
          role="group"
          aria-label={t('Deck strategy')}
          className="flex shrink-0 items-center gap-1"
        >
          {ARCHETYPE_OPTIONS.map((opt) => (
            <button
              key={opt.id}
              type="button"
              data-testid={`archetype-tab-${opt.id}`}
              aria-pressed={archetype === opt.id}
              onClick={() => handleSelectArchetype(opt.id)}
              className="pk-tab !min-h-8 flex-1 !px-1 !py-0.5 !text-[13px]"
            >
              {t(opt.label)}
            </button>
          ))}
        </div>

        {!isLoading && usableCount < DECK_SIZE && (
          <p data-testid="usable-card-hint" className="shrink-0 px-2 text-center text-[15px] font-semibold text-[#ffe6b4]">
            {t('You own {0} of the 30 cards a deck needs. Neutral cards count too; open more packs.', usableCount)}
          </p>
        )}
        {deckCards.length > 0 && deckCards.length < DECK_SIZE && (
          <div className="flex shrink-0 justify-between px-1 text-[13px] font-semibold text-[#dcc299]">
            <span>{t('Keeps your {0} cards', deckCards.length)}</span>
            <button
              type="button"
              data-testid="auto-rebuild-button"
              disabled={isAutoBuilding || isLoading}
              onClick={() => void handleAutoBuild('rebuild')}
              className="pk-link text-[13px]"
            >
              {t('Rebuild fresh')}
            </button>
          </div>
        )}
        <div className="flex shrink-0 gap-3 p-1">
          <button
            type="button"
            data-testid="auto-starter-button"
            disabled={isAutoBuilding || isLoading}
            onClick={() => void handleAutoBuild('smart')}
            className="pk-btn pk-btn--stone flex-1 !px-2"
          >
            {isAutoBuilding
              ? t('Building...')
              : deckCards.length === 0
                ? t('Auto-Build')
                : deckCards.length < DECK_SIZE
                  ? t('Complete')
                  : t('Rebuild')}
          </button>
          <button
            type="button"
            data-testid="save-deck-button"
            disabled={!canSave}
            onClick={() => void handleSaveDeck()}
            className="pk-btn flex-1 !px-2"
          >
            {isSaving ? t('Saving...') : t('Save Deck')}
          </button>
        </div>
      </aside>
    </div>
  );
};

export default DeckBuilderPage;
