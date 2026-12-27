import React, { useCallback, useEffect, useMemo, useState } from 'react';
import type { CardViewData } from '../components/CardView';
import { PackOpener } from '../components/PackOpener';
import {
  getStarterClassOption,
  syncAccountEconomy,
  useAuthStore,
} from '../state/authStore';
import {
  CollectionApiError,
  LEGENDARY_PITY_THRESHOLD,
  PACK_COST_GOLD,
  fetchCollection,
  generateIdempotencyKey,
  openGachaPack,
  pulledCardToCardViewData,
  type CollectionResponse,
  type OpenPackResponse,
  type PackType,
  type PulledCard,
} from '../state/collectionApi';

export interface ShopPageProps {
  onNavigateToDeckBuilder?: () => void;
  fetchImpl?: typeof fetch;
  /** Optional override for PackOpener burst duration in tests. */
  burstDurationMs?: number;
}

interface ActivePackState {
  packType: PackType;
  cards: CardViewData[];
  pulled: PulledCard[];
  goldRefunded: number;
  goldSpent: number;
}

export const ShopPage: React.FC<ShopPageProps> = ({
  onNavigateToDeckBuilder,
  fetchImpl = fetch,
  burstDurationMs = 120,
}) => {
  const auth = useAuthStore();
  const sessionToken = auth.sessionToken;

  const [collection, setCollection] = useState<CollectionResponse | null>(null);
  const [isLoading, setIsLoading] = useState(true);
  const [isOpening, setIsOpening] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [activePack, setActivePack] = useState<ActivePackState | null>(null);
  const [refundToast, setRefundToast] = useState<{
    goldRefunded: number;
    refundedNames: string[];
  } | null>(null);
  const [lastPackNotice, setLastPackNotice] = useState<string | null>(null);

  const loadShopState = useCallback(async () => {
    if (!sessionToken) {
      setIsLoading(false);
      return;
    }
    setIsLoading(true);
    setError(null);
    try {
      const data = await fetchCollection(sessionToken, fetchImpl);
      setCollection(data);
      syncAccountEconomy({
        gold: data.gold,
        welcome_packs_remaining: data.welcome_packs_remaining,
        pity_counter: data.pity_counter,
      });
    } catch (err) {
      setError(
        err instanceof Error
          ? err.message
          : 'Could not load the Tavern Pack Shop. Please try again.',
      );
    } finally {
      setIsLoading(false);
    }
  }, [sessionToken, fetchImpl]);

  useEffect(() => {
    void loadShopState();
  }, [loadShopState]);

  const gold = collection?.gold ?? auth.account?.gold ?? 0;
  const welcomePacksRemaining =
    collection?.welcome_packs_remaining ?? auth.account?.welcome_packs_remaining ?? 0;
  const pityCounter = collection?.pity_counter ?? auth.account?.pity_counter ?? 0;
  const starterClassSlug = collection?.starter_class ?? auth.account?.starter_class ?? 'esper';
  const starterOption = getStarterClassOption(starterClassSlug);
  const quests = collection?.quests ?? [];

  const ownedSummary = useMemo(() => {
    const items = collection?.cards ?? [];
    let totalCopies = 0;
    let goldenCopies = 0;
    for (const item of items) {
      totalCopies += item.normal_count + item.golden_count;
      goldenCopies += item.golden_count;
    }
    return {
      uniqueCards: items.length,
      totalCopies,
      goldenCopies,
    };
  }, [collection]);

  const pityPercent = Math.min(
    100,
    Math.round((pityCounter / LEGENDARY_PITY_THRESHOLD) * 100),
  );
  const packsUntilGuaranteed = Math.max(1, LEGENDARY_PITY_THRESHOLD - pityCounter);
  const canBuyStandard = gold >= PACK_COST_GOLD && !isOpening && activePack === null;
  const canOpenWelcome = welcomePacksRemaining > 0 && !isOpening && activePack === null;

  const handleOpenPack = async (packType: PackType) => {
    if (!sessionToken || isOpening) return;
    if (packType === 'standard' && gold < PACK_COST_GOLD) {
      setError(`You need at least ${PACK_COST_GOLD}G to buy a Standard Pack.`);
      return;
    }
    if (packType === 'welcome' && welcomePacksRemaining <= 0) {
      setError('No starter welcome packs remaining.');
      return;
    }

    setIsOpening(true);
    setError(null);
    setLastPackNotice(null);

    try {
      const idempotencyKey = generateIdempotencyKey();
      const res: OpenPackResponse = await openGachaPack(
        sessionToken,
        packType,
        idempotencyKey,
        fetchImpl,
      );

      const viewCards = res.cards.map((pulled, idx) => pulledCardToCardViewData(pulled, idx));

      setCollection((prev) =>
        prev
          ? {
              ...prev,
              gold: res.gold_balance,
              welcome_packs_remaining: res.welcome_packs_remaining,
              pity_counter: res.pity_counter,
            }
          : prev,
      );
      syncAccountEconomy({
        gold: res.gold_balance,
        welcome_packs_remaining: res.welcome_packs_remaining,
        pity_counter: res.pity_counter,
      });

      setActivePack({
        packType: res.pack_type,
        cards: viewCards,
        pulled: res.cards,
        goldRefunded: res.gold_refunded,
        goldSpent: res.gold_spent,
      });

      if (res.gold_refunded > 0) {
        const refundedNames = res.cards
          .filter((c) => c.is_duplicate_refund && c.refunded_gold > 0)
          .map((c) => `${c.name} (+${c.refunded_gold}G)`);
        setRefundToast({
          goldRefunded: res.gold_refunded,
          refundedNames,
        });
      } else {
        setRefundToast(null);
      }

      // Refresh collection counts in background so owned summary stays exact.
      void fetchCollection(sessionToken, fetchImpl)
        .then((fresh) => {
          setCollection(fresh);
          syncAccountEconomy({
            gold: fresh.gold,
            welcome_packs_remaining: fresh.welcome_packs_remaining,
            pity_counter: fresh.pity_counter,
          });
        })
        .catch(() => {
          // Keep optimistic economy balance from OpenPackResponse.
        });
    } catch (err) {
      if (err instanceof CollectionApiError) {
        setError(err.message);
      } else {
        setError('Could not open pack right now. Please try again.');
      }
    } finally {
      setIsOpening(false);
    }
  };

  const handlePackDone = () => {
    if (!activePack) return;
    const count = activePack.cards.length;
    setLastPackNotice(
      activePack.packType === 'welcome'
        ? `Added ${count} Welcome Pack cards to your collection!`
        : `Added ${count} Standard Pack cards to your collection!`,
    );
    setActivePack(null);
  };

  return (
    <div
      data-testid="shop-page"
      className="flex flex-1 flex-col gap-3.5 overflow-y-auto p-4 sm:p-5 text-[#2b1a0e]"
    >
      {/* Top Tavern Ledger Strip */}
      <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
        {/* Coin Purse */}
        <div className="pkst-parchment-well flex items-center justify-between rounded-xl px-4 py-3">
          <div>
            <p className="text-[11px] font-bold uppercase tracking-wider text-[#6e4b23]">
              Coin Purse
            </p>
            <p
              data-testid="shop-gold-balance"
              className="mt-0.5 text-2xl font-black text-[#3b2109]"
            >
              {gold} G
            </p>
            <p className="text-[11px] text-[#664522]">100% gameplay-earned coins</p>
          </div>
          <div
            aria-hidden="true"
            className="flex h-11 w-11 items-center justify-center rounded-full border-2 border-[#b57d1e] bg-gradient-to-b from-[#fae189] to-[#c98b1e] font-serif text-lg font-black text-[#472907] shadow-inner"
          >
            G
          </div>
        </div>

        {/* 40-Pack Legendary Pity Counter */}
        <div
          data-testid="shop-pity-counter"
          className="pkst-parchment-well flex flex-col justify-between rounded-xl px-4 py-3"
        >
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11px] font-bold uppercase tracking-wider text-[#6e4b23]">
              Legendary Pity Timer
            </span>
            <span className="rounded-full border border-[#b58432] bg-[#f8e7bc] px-2 py-0.5 font-mono text-xs font-extrabold text-[#5c3609]">
              {pityCounter} / {LEGENDARY_PITY_THRESHOLD}
            </span>
          </div>
          <div className="mt-2 h-2.5 w-full overflow-hidden rounded-full border border-[#9d7539] bg-[#d9c196]">
            <div
              className="h-full rounded-full bg-gradient-to-r from-[#c98820] to-[#e8b339] transition-all duration-300"
              style={{ width: `${pityPercent}%` }}
            />
          </div>
          <p className="mt-1.5 text-[11px] text-[#5e3e1c]">
            Guaranteed Legendary in at most <strong>{packsUntilGuaranteed}</strong>{' '}
            {packsUntilGuaranteed === 1 ? 'pack' : 'packs'}.
          </p>
        </div>

        {/* Collection Ledger */}
        <div
          data-testid="shop-owned-summary"
          className="pkst-parchment-well flex items-center justify-between rounded-xl px-4 py-3"
        >
          <div>
            <p className="text-[11px] font-bold uppercase tracking-wider text-[#6e4b23]">
              Owned Collection
            </p>
            <p className="mt-0.5 text-xl font-black text-[#3b2109]">
              {ownedSummary.totalCopies}{' '}
              <span className="text-xs font-semibold text-[#664522]">
                cards ({ownedSummary.uniqueCards} unique)
              </span>
            </p>
            <p className="text-[11px] text-[#664522]">
              ★ Golden Shiny owned: <strong>{ownedSummary.goldenCopies}</strong>
            </p>
          </div>
          {onNavigateToDeckBuilder && (
            <button
              type="button"
              data-testid="shop-to-deckbuilder-button"
              onClick={onNavigateToDeckBuilder}
              className="pkst-secondary-button cursor-pointer rounded-lg px-3 py-1.5 text-xs font-bold"
            >
              Deck Builder →
            </button>
          )}
        </div>
      </div>

      {/* Inline Error / Refund Toast / Pack Confirmation */}
      {error && (
        <div
          role="alert"
          data-testid="shop-error"
          className="pkst-wax-error flex items-center justify-between rounded-xl px-4 py-2.5 text-xs font-semibold"
        >
          <span>{error}</span>
          <button
            type="button"
            onClick={() => setError(null)}
            className="ml-3 cursor-pointer underline"
          >
            Dismiss
          </button>
        </div>
      )}

      {refundToast && (
        <div
          role="status"
          data-testid="duplicate-refund-toast"
          className="pkst-wax-warning flex flex-wrap items-center justify-between gap-2 rounded-xl px-4 py-2.5 text-xs font-bold"
        >
          <span>
            Duplicate Auto-Refund: <strong>+{refundToast.goldRefunded}G</strong> returned to your
            coin purse!{' '}
            {refundToast.refundedNames.length > 0 && (
              <span className="font-normal">({refundToast.refundedNames.join(', ')})</span>
            )}
          </span>
          <button
            type="button"
            onClick={() => setRefundToast(null)}
            className="cursor-pointer underline"
          >
            Close
          </button>
        </div>
      )}

      {lastPackNotice && !activePack && (
        <div
          role="status"
          data-testid="pack-claimed-notice"
          className="rounded-xl border border-[#8f6c31] bg-[#f8efd7] px-4 py-2 text-xs font-semibold text-[#472c12]"
        >
          {lastPackNotice}
        </div>
      )}

      {/* Interactive 5-Card PackOpener Stage OR Shop Counter */}
      {activePack ? (
        <div data-testid="shop-pack-opener-stage" className="flex flex-1 flex-col">
          <PackOpener
            cards={activePack.cards}
            packTitle={
              activePack.packType === 'welcome'
                ? `${starterOption?.displayLabel ?? 'Starter'} Welcome Pack`
                : 'Core Set Standard Booster Pack'
            }
            doneLabel="Claim Cards"
            burstDurationMs={burstDurationMs}
            onDone={handlePackDone}
          />
        </div>
      ) : (
        <div className="grid flex-1 grid-cols-1 gap-4 lg:grid-cols-12">
          {/* Welcome Packs Banner (Left 7 cols) */}
          <section
            data-testid="welcome-packs-banner"
            className="pkst-parchment-well flex flex-col justify-between rounded-2xl p-5 lg:col-span-7"
          >
            <div>
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="rounded-full border border-[#b58330] bg-[#4a2b14] px-3 py-0.5 text-[11px] font-bold uppercase tracking-wider text-[#fae4a7]">
                  Starter Welcome Gift
                </span>
                <span
                  data-testid="welcome-packs-remaining"
                  className="rounded-full border border-[#a97b2c] bg-[#f7e3b0] px-3 py-0.5 text-xs font-extrabold text-[#472909]"
                >
                  {welcomePacksRemaining} / 8 Remaining
                </span>
              </div>

              <div className="mt-4 flex flex-col items-center gap-4 sm:flex-row">
                {starterOption && (
                  <div className="pkst-spotlight-pedestal flex h-28 w-28 shrink-0 items-center justify-center rounded-full p-2">
                    <img
                      src={starterOption.hero.assets.officialArtworkRegular}
                      alt={starterOption.hero.pokemonName}
                      className="h-24 w-24 object-contain"
                    />
                  </div>
                )}
                <div>
                  <h2 className="text-xl font-bold text-[#2b1a0e]">
                    {welcomePacksRemaining > 0
                      ? '8 Free Starter Welcome Packs'
                      : 'All Welcome Packs Claimed!'}
                  </h2>
                  <p className="mt-1 text-xs leading-relaxed text-[#55381c]">
                    {welcomePacksRemaining > 0
                      ? `Draws 5 cards from your ${starterOption?.displayLabel ?? starterClassSlug} class + Neutral pool with smart duplicate protection, guaranteeing a full legal 30-card starter deck.`
                      : 'Your starter collection is ready! Head to the Deck Builder to forge your 30-card League deck, or earn coins in matches for Standard Packs.'}
                  </p>
                </div>
              </div>
            </div>

            <div className="mt-5 flex flex-wrap items-center justify-between gap-3 border-t border-[#c4a168] pt-4">
              <span className="text-xs font-semibold text-[#5a3b1b]">
                {welcomePacksRemaining > 0
                  ? 'Free · Guaranteed ≥1 Rare+ per pack · Shiny chance'
                  : 'Welcome bonus complete'}
              </span>
              {welcomePacksRemaining > 0 ? (
                <button
                  type="button"
                  data-testid="open-welcome-pack-button"
                  disabled={!canOpenWelcome || isLoading}
                  onClick={() => void handleOpenPack('welcome')}
                  className="pkst-bronze-button cursor-pointer rounded-xl px-5 py-2.5 text-sm font-extrabold"
                >
                  {isOpening ? 'Breaking Seal...' : 'Open Welcome Pack'}
                </button>
              ) : (
                onNavigateToDeckBuilder && (
                  <button
                    type="button"
                    data-testid="welcome-done-deckbuilder-button"
                    onClick={onNavigateToDeckBuilder}
                    className="pkst-bronze-button cursor-pointer rounded-xl px-5 py-2.5 text-sm font-extrabold"
                  >
                    Go to Deck Builder
                  </button>
                )
              )}
            </div>
          </section>

          {/* Standard Pack Counter + Quests (Right 5 cols) */}
          <div className="flex flex-col gap-3.5 lg:col-span-5">
            <section
              data-testid="standard-pack-card"
              className="pkst-parchment-well flex flex-col justify-between rounded-2xl p-5"
            >
              <div>
                <div className="flex items-center justify-between gap-2">
                  <h3 className="text-lg font-bold text-[#2b1a0e]">Standard Booster Pack</h3>
                  <span className="rounded-lg border border-[#a97b2c] bg-[#f7e3b0] px-2.5 py-0.5 text-xs font-black text-[#472909]">
                    {PACK_COST_GOLD} G
                  </span>
                </div>
                <p className="mt-1.5 text-xs leading-relaxed text-[#55381c]">
                  5 collectible cards across all 9 Pokemon classes + Neutral. Excess copies beyond
                  deck cap automatically refund coins (5G–200G).
                </p>
              </div>

              <div className="mt-4 flex flex-col gap-2">
                <button
                  type="button"
                  data-testid="buy-standard-pack-button"
                  disabled={!canBuyStandard || isLoading}
                  onClick={() => void handleOpenPack('standard')}
                  className="pkst-bronze-button w-full cursor-pointer rounded-xl px-4 py-2.5 text-sm font-extrabold"
                >
                  {isOpening ? 'Purchasing Pack...' : `Buy Standard Pack (${PACK_COST_GOLD}G)`}
                </button>
                {gold < PACK_COST_GOLD && (
                  <p
                    data-testid="insufficient-gold-hint"
                    className="text-center text-[11px] font-semibold text-[#7a4b1e]"
                  >
                    Need {PACK_COST_GOLD - gold} more G — earn coins from matches, daily quests, or
                    duplicate refunds.
                  </p>
                )}
              </div>
            </section>

            {/* Daily Quests Ledger */}
            <section className="pkst-parchment-well flex-1 rounded-2xl p-4">
              <h4 className="text-xs font-bold uppercase tracking-wider text-[#6e4b23]">
                Daily Tavern Quests
              </h4>
              {quests.length === 0 ? (
                <p className="mt-2 text-xs text-[#664522]">
                  Complete matches to earn repeatable 100G quest bounties.
                </p>
              ) : (
                <ul className="mt-2 space-y-2">
                  {quests.map((q) => (
                    <li
                      key={q.id}
                      className="flex items-center justify-between rounded-lg border border-[#c7a56e] bg-[#fbf4e3] px-3 py-1.5 text-xs"
                    >
                      <span className="font-semibold text-[#3b2109]">{q.description}</span>
                      <span className="font-mono text-[11px] font-bold text-[#7a4b12]">
                        {q.progress}/{q.target_count} · +{q.reward_gold}G
                      </span>
                    </li>
                  ))}
                </ul>
              )}
            </section>
          </div>
        </div>
      )}
    </div>
  );
};

export default ShopPage;
