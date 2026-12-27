import React, { useCallback, useEffect, useMemo, useState } from 'react';
import type { HeroClass, PokemonType } from '../assets/manifest';
import { CardView } from '../components/CardView';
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
  autoBuildStarterDeck,
  buildOwnedMap,
  canAddCardToDeck,
  computeManaCurve,
  createDeck,
  deleteDeck,
  fetchCollection,
  fetchDecks,
  getCatalogCard,
  heroClassToSlug,
  maxCopiesForRarity,
  normalizeFinish,
  slugToHeroClass,
  toCardViewData,
  updateDeck,
  type ApiCardFinish,
  type CatalogCard,
  type CollectionCardItem,
  type DeckCardDto,
  type DeckResponse,
} from '../state/collectionApi';

export interface DeckBuilderPageProps {
  fetchImpl?: typeof fetch;
}

type ScopeFilter = 'all' | 'class' | 'neutral';

const ALL_KEYWORDS = Object.keys(KEYWORD_META) as CardKeyword[];
const MANA_BUCKETS = [0, 1, 2, 3, 4, 5, 6, 7] as const;

interface GroupedDeckEntry {
  cardId: string;
  finish: ApiCardFinish;
  count: number;
  card: CatalogCard | undefined;
}

export const DeckBuilderPage: React.FC<DeckBuilderPageProps> = ({ fetchImpl = fetch }) => {
  const auth = useAuthStore();
  const sessionToken = auth.sessionToken;

  const initialHeroClass = slugToHeroClass(auth.account?.starter_class ?? 'esper');

  const [collectionItems, setCollectionItems] = useState<CollectionCardItem[]>([]);
  const [savedDecks, setSavedDecks] = useState<DeckResponse[]>([]);
  const [selectedClass, setSelectedClass] = useState<HeroClass>(initialHeroClass);
  const [activeDeckId, setActiveDeckId] = useState<number | null>(null);
  const [deckName, setDeckName] = useState<string>(`${initialHeroClass} League Deck`);
  const [deckCards, setDeckCards] = useState<DeckCardDto[]>([]);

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
  const [error, setError] = useState<string | null>(null);
  const [statusToast, setStatusToast] = useState<string | null>(null);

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
      setSavedDecks(decks);
      syncAccountEconomy({
        gold: col.gold,
        welcome_packs_remaining: col.welcome_packs_remaining,
        pity_counter: col.pity_counter,
      });

      if (decks.length > 0 && activeDeckId === null && deckCards.length === 0) {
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
          : 'Could not load your card collection and decks.',
      );
    } finally {
      setIsLoading(false);
    }
  }, [sessionToken, fetchImpl]);

  useEffect(() => {
    void loadData();
  }, [loadData]);

  const ownedMap = useMemo(() => buildOwnedMap(collectionItems), [collectionItems]);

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
    setSelectedClass(heroClass);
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
        setDeckName(`${heroClass} League Deck`);
      }
    }
  };

  const handleAddCard = (cardId: string, finish: ApiCardFinish) => {
    setError(null);
    setStatusToast(null);
    const check = canAddCardToDeck(cardId, finish, deckCards, ownedMap, selectedClass);
    if (!check.allowed) {
      return;
    }
    setDeckCards((prev) => [...prev, { card_id: cardId, finish }]);
  };

  const handleCardTileClick = (card: CatalogCard) => {
    const owned = ownedMap.get(card.cardId) ?? { normal: 0, golden: 0 };
    if (owned.normal + owned.golden <= 0) {
      // Strictly non-addable when unowned.
      return;
    }
    const preferGolden = goldenOnly || owned.normal <= 0;
    const primaryFinish: ApiCardFinish = preferGolden ? 'golden' : 'normal';
    const fallbackFinish: ApiCardFinish = preferGolden ? 'normal' : 'golden';

    if (canAddCardToDeck(card.cardId, primaryFinish, deckCards, ownedMap, selectedClass).allowed) {
      handleAddCard(card.cardId, primaryFinish);
    } else if (
      canAddCardToDeck(card.cardId, fallbackFinish, deckCards, ownedMap, selectedClass).allowed
    ) {
      handleAddCard(card.cardId, fallbackFinish);
    }
  };

  const handleRemoveDeckCard = (cardId: string, finish: ApiCardFinish) => {
    setError(null);
    setStatusToast(null);
    setDeckCards((prev) => {
      const idx = prev.findIndex(
        (c) => c.card_id === cardId && normalizeFinish(c.finish) === finish,
      );
      if (idx === -1) return prev;
      return [...prev.slice(0, idx), ...prev.slice(idx + 1)];
    });
  };

  const handleStartNewDeck = () => {
    setActiveDeckId(null);
    setDeckName(`${selectedClass} League Deck`);
    setDeckCards([]);
    setError(null);
    setStatusToast(null);
  };

  const handleLoadSavedDeck = (deck: DeckResponse) => {
    setActiveDeckId(deck.id);
    setSelectedClass(slugToHeroClass(deck.hero_class));
    setDeckName(deck.name);
    setDeckCards(
      deck.cards.map((c) => ({
        card_id: c.card_id,
        finish: normalizeFinish(c.finish),
      })),
    );
    setError(null);
    setStatusToast(`Loaded "${deck.name}".`);
  };

  const handleAutoStarter = async () => {
    if (!sessionToken || isAutoBuilding) return;
    setIsAutoBuilding(true);
    setError(null);
    setStatusToast(null);
    try {
      const created = await autoBuildStarterDeck(
        sessionToken,
        { hero_class: heroClassToSlug(selectedClass) },
        fetchImpl,
      );
      setActiveDeckId(created.id);
      setSelectedClass(slugToHeroClass(created.hero_class));
      setDeckName(created.name);
      setDeckCards(
        created.cards.map((c) => ({
          card_id: c.card_id,
          finish: normalizeFinish(c.finish),
        })),
      );
      setSavedDecks((prev) => [created, ...prev.filter((d) => d.id !== created.id)]);
      setStatusToast(`Auto-built & saved "${created.name}" (${created.cards.length}/30)!`);
    } catch (err) {
      setError(
        err instanceof CollectionApiError
          ? err.message
          : 'Could not auto-build a 30-card starter deck yet. Open more Welcome Packs first.',
      );
    } finally {
      setIsAutoBuilding(false);
    }
  };

  const handleSaveDeck = async () => {
    if (!sessionToken || isSaving) return;
    const trimmedName = deckName.trim();
    if (!trimmedName) {
      setError('Enter a deck name before saving.');
      return;
    }
    if (deckCards.length !== DECK_SIZE) {
      setError(`A legal League deck requires exactly ${DECK_SIZE} cards (currently ${deckCards.length}).`);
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
      setSavedDecks((prev) => [saved, ...prev.filter((d) => d.id !== saved.id)]);
      setStatusToast(`Saved "${saved.name}" (30/30 verified by server)!`);
    } catch (err) {
      setError(
        err instanceof CollectionApiError
          ? `${err.code}: ${err.message}`
          : 'Could not save deck. Please verify all 30 cards are owned.',
      );
    } finally {
      setIsSaving(false);
    }
  };

  const handleDeleteDeck = async (deckId: number) => {
    if (!sessionToken) return;
    setError(null);
    setStatusToast(null);
    try {
      await deleteDeck(sessionToken, deckId, fetchImpl);
      setSavedDecks((prev) => prev.filter((d) => d.id !== deckId));
      if (activeDeckId === deckId) {
        setActiveDeckId(null);
        setDeckCards([]);
      }
      setStatusToast('Deck removed from your ledger.');
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not delete deck.');
    }
  };

  const canSave =
    deckCards.length === DECK_SIZE && deckName.trim().length > 0 && !isSaving && !isLoading;

  return (
    <div
      data-testid="deck-builder-page"
      className="flex flex-1 flex-col gap-3 overflow-hidden p-3 sm:p-4 text-[#2b1a0e]"
    >
      {/* 9-Class Selector Strip */}
      <div
        data-testid="deck-class-selector"
        className="flex flex-wrap items-center gap-1.5 rounded-xl border border-[#a98144] bg-[#462914]/90 p-1.5 shadow-inner"
      >
        {STARTER_CLASS_OPTIONS.map((opt) => {
          const isSelected = opt.heroClass === selectedClass;
          return (
            <button
              key={opt.slug}
              type="button"
              data-testid={`class-tab-${opt.slug}`}
              aria-pressed={isSelected}
              onClick={() => handleSelectClass(opt.heroClass)}
              className={[
                'flex cursor-pointer items-center gap-1.5 rounded-lg px-2.5 py-1 text-xs font-bold transition',
                isSelected ? 'pkst-tab-active' : 'pkst-tab-inactive',
              ].join(' ')}
            >
              <img
                src={opt.hero.assets.officialArtworkRegular}
                alt=""
                aria-hidden="true"
                className="h-5 w-5 object-contain"
              />
              <span>{opt.displayLabel}</span>
            </button>
          );
        })}
      </div>

      {/* Main 16:9 Two-Page Collection Book Split */}
      <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 lg:grid-cols-12">
        {/* LEFT PAGE: Filter Toolbar + Owned/Unowned Card Grid (8 cols) */}
        <section className="pkst-parchment-well flex min-h-0 flex-col rounded-2xl p-3 lg:col-span-8">
          {/* Search & Filter Controls */}
          <div className="flex flex-wrap items-center gap-2 border-b border-[#c4a168] pb-2.5">
            <input
              type="search"
              data-testid="collection-search-input"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Search card name, text, keyword..."
              className="pkst-input min-w-[170px] flex-1 rounded-lg px-2.5 py-1 text-xs"
            />

            {/* Class / Neutral Scope */}
            <div className="flex items-center overflow-hidden rounded-lg border border-[#9e783f] bg-[#efe0be] text-[11px] font-bold">
              {(['all', 'class', 'neutral'] as const).map((scope) => (
                <button
                  key={scope}
                  type="button"
                  data-testid={`filter-scope-${scope}`}
                  onClick={() => setScopeFilter(scope)}
                  className={[
                    'cursor-pointer px-2.5 py-1 capitalize transition',
                    scopeFilter === scope
                      ? 'bg-[#6e4516] text-[#fff3d2]'
                      : 'text-[#4b3119] hover:bg-[#e5cfa1]',
                  ].join(' ')}
                >
                  {scope === 'class' ? selectedClass : scope}
                </button>
              ))}
            </div>

            {/* Keyword Filter */}
            <select
              aria-label="Filter by keyword"
              data-testid="filter-keyword"
              value={keywordFilter}
              onChange={(e) => setKeywordFilter(e.target.value as CardKeyword | 'all')}
              className="pkst-input rounded-lg px-2 py-1 text-xs font-semibold"
            >
              <option value="all">All Keywords</option>
              {ALL_KEYWORDS.map((kw) => (
                <option key={kw} value={kw}>
                  {KEYWORD_META[kw].label}
                </option>
              ))}
            </select>

            {/* Pokemon Type Filter */}
            <select
              aria-label="Filter by Pokemon type"
              data-testid="filter-type"
              value={typeFilter}
              onChange={(e) => setTypeFilter(e.target.value as PokemonType | 'all')}
              className="pkst-input rounded-lg px-2 py-1 text-xs font-semibold"
            >
              <option value="all">All Types</option>
              {POKEMON_TYPES.map((t) => (
                <option key={t} value={t}>
                  {t}
                </option>
              ))}
            </select>
          </div>

          {/* Second Filter Row: Mana Cost Pills + Golden-only + Owned-only */}
          <div className="mt-2 flex flex-wrap items-center justify-between gap-2 pb-2">
            <div className="flex flex-wrap items-center gap-1">
              <span className="mr-1 text-[11px] font-bold text-[#6e4b23]">Mana:</span>
              <button
                type="button"
                data-testid="filter-mana-all"
                onClick={() => setManaFilter('all')}
                className={[
                  'cursor-pointer rounded-md border px-2 py-0.5 text-[11px] font-bold',
                  manaFilter === 'all'
                    ? 'border-[#7a4b12] bg-[#d49c33] text-[#261407]'
                    : 'border-[#b89458] bg-[#f7ebd1] text-[#4b3119]',
                ].join(' ')}
              >
                All
              </button>
              {MANA_BUCKETS.map((cost) => (
                <button
                  key={cost}
                  type="button"
                  data-testid={`filter-mana-${cost}`}
                  onClick={() => setManaFilter(cost)}
                  className={[
                    'cursor-pointer rounded-md border px-2 py-0.5 text-[11px] font-bold',
                    manaFilter === cost
                      ? 'border-[#7a4b12] bg-[#d49c33] text-[#261407]'
                      : 'border-[#b89458] bg-[#f7ebd1] text-[#4b3119]',
                  ].join(' ')}
                >
                  {cost === 7 ? '7+' : cost}
                </button>
              ))}
            </div>

            <div className="flex items-center gap-3 text-xs font-bold text-[#4b3119]">
              <label className="flex cursor-pointer items-center gap-1.5">
                <input
                  type="checkbox"
                  data-testid="filter-golden-only"
                  checked={goldenOnly}
                  onChange={(e) => setGoldenOnly(e.target.checked)}
                  className="accent-[#b57d1e]"
                />
                <span>★ Golden Only</span>
              </label>
              <label className="flex cursor-pointer items-center gap-1.5">
                <input
                  type="checkbox"
                  data-testid="filter-owned-only"
                  checked={ownedOnly}
                  onChange={(e) => setOwnedOnly(e.target.checked)}
                  className="accent-[#6e4516]"
                />
                <span>Owned Only</span>
              </label>
            </div>
          </div>

          {/* Scrollable Collection Grid */}
          <div
            data-testid="collection-grid"
            className="grid min-h-0 flex-1 grid-cols-2 gap-3 overflow-y-auto pr-1 sm:grid-cols-3 xl:grid-cols-4"
          >
            {isLoading ? (
              <div className="col-span-full flex items-center justify-center py-12 text-sm font-semibold text-[#664522]">
                Opening your collection book...
              </div>
            ) : filteredCards.length === 0 ? (
              <div className="col-span-full flex items-center justify-center py-12 text-sm font-semibold text-[#664522]">
                No cards match the current filters.
              </div>
            ) : (
              filteredCards.map((card) => {
                const owned = ownedMap.get(card.cardId) ?? { normal: 0, golden: 0 };
                const totalOwned = owned.normal + owned.golden;
                const isOwned = totalOwned > 0;
                const inDeck = deckCountMap.get(card.cardId) ?? { normal: 0, golden: 0 };
                const inDeckTotal = inDeck.normal + inDeck.golden;
                const maxCopies = maxCopiesForRarity(card.rarity);

                const canAddNormal = canAddCardToDeck(
                  card.cardId,
                  'normal',
                  deckCards,
                  ownedMap,
                  selectedClass,
                ).allowed;
                const canAddGolden = canAddCardToDeck(
                  card.cardId,
                  'golden',
                  deckCards,
                  ownedMap,
                  selectedClass,
                ).allowed;

                const previewFinish: ApiCardFinish =
                  owned.golden > 0 && (goldenOnly || owned.normal === 0) ? 'golden' : 'normal';

                return (
                  <div
                    key={card.cardId}
                    data-testid={`collection-card-${card.cardId}`}
                    data-owned={isOwned ? 'true' : 'false'}
                    data-unowned={isOwned ? 'false' : 'true'}
                    className={[
                      'flex flex-col items-center rounded-xl border p-2 transition',
                      isOwned
                        ? 'border-[#b58d52] bg-[#fbf3df]/90 shadow-sm'
                        : 'border-[#c8b38c] bg-[#e4d3b0]/65 opacity-45 grayscale-[70%]',
                    ].join(' ')}
                  >
                    <div
                      onClick={() => handleCardTileClick(card)}
                      className={isOwned ? 'cursor-pointer' : 'cursor-not-allowed'}
                    >
                      <CardView
                        card={toCardViewData(card, previewFinish)}
                        size="sm"
                        hoverable={false}
                      />
                    </div>

                    {/* Owned Normal vs Golden Count Badges */}
                    <div
                      data-testid={`owned-counts-${card.cardId}`}
                      className="mt-1.5 flex w-full items-center justify-between gap-1 text-[10px] font-bold"
                    >
                      <span
                        data-testid={`owned-normal-${card.cardId}`}
                        className="rounded border border-[#a98144] bg-[#f4e5c3] px-1.5 py-0.5 text-[#3b2109]"
                      >
                        Normal: {owned.normal}
                      </span>
                      <span
                        data-testid={`owned-golden-${card.cardId}`}
                        className="rounded border border-[#c99538] bg-[#fae9b8] px-1.5 py-0.5 text-[#6b4005]"
                      >
                        ★ Golden: {owned.golden}
                      </span>
                    </div>

                    {/* Add Controls or Unowned Plaque */}
                    {isOwned ? (
                      <div className="mt-1.5 flex w-full items-center gap-1">
                        <button
                          type="button"
                          data-testid={`add-normal-${card.cardId}`}
                          disabled={!canAddNormal}
                          onClick={() => handleAddCard(card.cardId, 'normal')}
                          className="pkst-secondary-button flex-1 cursor-pointer rounded-md px-1.5 py-1 text-[10px] font-extrabold disabled:cursor-not-allowed disabled:opacity-45"
                        >
                          + Normal ({inDeck.normal}/{owned.normal})
                        </button>
                        <button
                          type="button"
                          data-testid={`add-golden-${card.cardId}`}
                          disabled={!canAddGolden}
                          onClick={() => handleAddCard(card.cardId, 'golden')}
                          className="pkst-bronze-button flex-1 cursor-pointer rounded-md px-1.5 py-1 text-[10px] font-extrabold disabled:cursor-not-allowed disabled:opacity-45"
                        >
                          + ★ ({inDeck.golden}/{owned.golden})
                        </button>
                      </div>
                    ) : (
                      <div
                        data-testid={`unowned-badge-${card.cardId}`}
                        className="mt-1.5 w-full rounded-md border border-[#9e8664] bg-[#d4c19e] py-1 text-center text-[10px] font-bold uppercase tracking-wider text-[#5c4830]"
                      >
                        Unowned · Locked
                      </div>
                    )}

                    {inDeckTotal > 0 && (
                      <span className="mt-1 text-[10px] font-bold text-[#6e4516]">
                        In Deck: {inDeckTotal} / {maxCopies}
                      </span>
                    )}
                  </div>
                );
              })
            )}
          </div>
        </section>

        {/* RIGHT PAGE: Deck Ledger, Mana Curve & Controls (4 cols) */}
        <aside className="pkst-parchment-well flex min-h-0 flex-col gap-2.5 rounded-2xl p-3 lg:col-span-4">
          {/* Saved Decks Bar */}
          <div className="flex items-center justify-between gap-2 border-b border-[#c4a168] pb-2">
            <span className="text-xs font-bold uppercase tracking-wider text-[#6e4b23]">
              Deck Ledger ({savedDecks.length})
            </span>
            <button
              type="button"
              data-testid="new-deck-button"
              onClick={handleStartNewDeck}
              className="pkst-secondary-button cursor-pointer rounded-md px-2.5 py-1 text-[11px] font-bold"
            >
              + New Deck
            </button>
          </div>

          {savedDecks.length > 0 && (
            <div
              data-testid="saved-decks-list"
              className="flex max-h-20 flex-wrap gap-1.5 overflow-y-auto"
            >
              {savedDecks.map((d) => {
                const isActive = d.id === activeDeckId;
                return (
                  <div
                    key={d.id}
                    className={[
                      'inline-flex items-center gap-1 rounded-lg border px-2 py-0.5 text-[11px] font-bold',
                      isActive
                        ? 'border-[#8f5f1a] bg-[#f2cf78] text-[#291608]'
                        : 'border-[#b89458] bg-[#f8efd7] text-[#4b3119]',
                    ].join(' ')}
                  >
                    <button
                      type="button"
                      data-testid={`load-deck-${d.id}`}
                      onClick={() => handleLoadSavedDeck(d)}
                      className="cursor-pointer truncate max-w-[140px]"
                    >
                      {d.name}
                    </button>
                    <button
                      type="button"
                      data-testid={`delete-deck-${d.id}`}
                      aria-label={`Delete ${d.name}`}
                      onClick={() => void handleDeleteDeck(d.id)}
                      className="cursor-pointer text-[#8f2d24] hover:font-black"
                    >
                      ×
                    </button>
                  </div>
                );
              })}
            </div>
          )}

          {/* Deck Name + 30-Card Counter */}
          <div className="flex items-center gap-2">
            <input
              type="text"
              data-testid="deck-name-input"
              value={deckName}
              maxLength={48}
              onChange={(e) => setDeckName(e.target.value)}
              placeholder="Enter deck name..."
              className="pkst-input flex-1 rounded-lg px-2.5 py-1.5 text-xs font-bold"
            />
            <span
              data-testid="deck-card-count"
              className={[
                'rounded-lg border px-2.5 py-1.5 font-mono text-xs font-black',
                deckCards.length === DECK_SIZE
                  ? 'border-[#346e3b] bg-[#dff0df] text-[#1f4d24]'
                  : 'border-[#a98144] bg-[#f7e7c1] text-[#4a2b10]',
              ].join(' ')}
            >
              {deckCards.length} / {DECK_SIZE}
            </span>
          </div>

          {/* Visual Mana Curve Bar Chart (0–7+ Mana) */}
          <div
            data-testid="mana-curve-chart"
            className="rounded-xl border border-[#b89458] bg-[#f7ecd2] px-3 py-2"
          >
            <div className="mb-1 flex items-center justify-between text-[10px] font-bold uppercase tracking-wider text-[#6e4b23]">
              <span>Mana Curve</span>
              <span>0 – 7+</span>
            </div>
            <div className="grid h-16 grid-cols-8 items-end gap-1.5">
              {manaCurve.map((count, idx) => {
                const heightPct = count > 0 ? Math.max(18, Math.round((count / maxManaBucket) * 100)) : 6;
                return (
                  <div
                    key={idx}
                    data-testid={`mana-curve-bar-${idx}`}
                    className="flex h-full flex-col items-center justify-end"
                  >
                    <span className="text-[9px] font-bold text-[#4a2b10]">{count}</span>
                    <div
                      className="w-full rounded-t border border-[#8c5d19] bg-gradient-to-t from-[#9c6518] to-[#e3b04b] transition-all duration-200"
                      style={{ height: `${heightPct}%` }}
                    />
                    <span className="mt-0.5 text-[9px] font-extrabold text-[#5e3e1c]">
                      {idx === 7 ? '7+' : idx}
                    </span>
                  </div>
                );
              })}
            </div>
          </div>

          {/* Inline Error or Status Toast */}
          {error && (
            <div
              role="alert"
              data-testid="deck-error"
              className="pkst-wax-error rounded-lg px-2.5 py-1.5 text-[11px] font-semibold"
            >
              {error}
            </div>
          )}
          {statusToast && (
            <div
              role="status"
              data-testid="deck-status-toast"
              className="rounded-lg border border-[#346e3b] bg-[#e4f2e2] px-2.5 py-1.5 text-[11px] font-bold text-[#1f4d24]"
            >
              {statusToast}
            </div>
          )}

          {/* Deck Card List */}
          <div
            data-testid="deck-list"
            className="min-h-0 flex-1 space-y-1 overflow-y-auto rounded-xl border border-[#c4a168] bg-[#faf2de] p-2"
          >
            {groupedDeckList.length === 0 ? (
              <p className="py-6 text-center text-xs text-[#6e4b23]">
                Click owned cards on the left or press <strong>Auto-Build Starter Deck</strong>.
              </p>
            ) : (
              groupedDeckList.map((entry) => (
                <button
                  key={`${entry.cardId}-${entry.finish}`}
                  type="button"
                  data-testid={`remove-deck-card-${entry.cardId}-${entry.finish}`}
                  onClick={() => handleRemoveDeckCard(entry.cardId, entry.finish)}
                  title="Click to remove one copy"
                  className={[
                    'flex w-full cursor-pointer items-center justify-between rounded-lg border px-2 py-1 text-left text-xs transition hover:brightness-95',
                    entry.finish === 'golden'
                      ? 'border-[#c99538] bg-gradient-to-r from-[#faeab8] to-[#f4d782] text-[#3b2109]'
                      : 'border-[#c4a168] bg-[#f5e7c6] text-[#2b1a0e]',
                  ].join(' ')}
                >
                  <span className="flex items-center gap-1.5 truncate">
                    <span className="inline-flex h-5 w-5 shrink-0 items-center justify-center rounded-full border border-[#1d4e89] bg-[#2a6db5] font-mono text-[10px] font-black text-white">
                      {entry.card?.cost ?? '?'}
                    </span>
                    <span className="truncate font-bold">
                      {entry.card?.name ?? entry.cardId}
                    </span>
                    {entry.finish === 'golden' && (
                      <span className="text-[10px] font-black text-[#8f5606]">★</span>
                    )}
                  </span>
                  <span className="ml-2 shrink-0 rounded bg-[#4a2b14] px-1.5 py-0.5 font-mono text-[10px] font-bold text-[#fae4a7]">
                    x{entry.count}
                  </span>
                </button>
              ))
            )}
          </div>

          {/* Bottom Deck Actions */}
          <div className="flex flex-col gap-2 pt-1">
            <button
              type="button"
              data-testid="auto-starter-button"
              disabled={isAutoBuilding || isLoading}
              onClick={() => void handleAutoStarter()}
              className="pkst-secondary-button w-full cursor-pointer rounded-xl px-3 py-2 text-xs font-extrabold disabled:cursor-not-allowed disabled:opacity-50"
            >
              {isAutoBuilding ? 'Forging Starter Deck...' : 'Auto-Build Starter Deck'}
            </button>
            <button
              type="button"
              data-testid="save-deck-button"
              disabled={!canSave}
              onClick={() => void handleSaveDeck()}
              className="pkst-bronze-button w-full cursor-pointer rounded-xl px-3 py-2 text-sm font-extrabold"
            >
              {isSaving
                ? 'Validating & Saving...'
                : activeDeckId !== null
                  ? 'Update Saved Deck (30/30)'
                  : 'Save Deck (30/30)'}
            </button>
          </div>
        </aside>
      </div>
    </div>
  );
};

export default DeckBuilderPage;
