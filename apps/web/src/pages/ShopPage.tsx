import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { matchAudio } from '../audio/matchAudio';
import type { CardViewData } from '../components/CardView';
import { PackOpener } from '../components/PackOpener';
import {
  STARTER_CLASS_OPTIONS,
  getStarterClassOption,
  resolveAccountPartner,
  syncAccountEconomy,
  useAuthStore,
} from '../state/authStore';
import {
  CLASS_PACK_COST_GOLD,
  CollectionApiError,
  LEGENDARY_PITY_THRESHOLD,
  MAX_BULK_OPEN_PACKS,
  PACK_COST_GOLD,
  PACK_RATES,
  fetchCollection,
  generateIdempotencyKey,
  getCatalogCard,
  openBulkGachaPacks,
  openGachaPack,
  pulledCardToCardViewData,
  rerollChallengeQuest,
  type CollectionResponse,
  type OpenBulkPacksResponse,
  type OpenPackResponse,
  type PackType,
  type PulledCard,
} from '../state/collectionApi';
import { serverText, t } from '../i18n';

export interface ShopPageProps {
  onNavigateToDeckBuilder?: () => void;
  onNavigateToQuests?: () => void;
  onPackOpeningChange?: (opening: boolean) => void;
  fetchImpl?: typeof fetch;
  /** Optional override for PackOpener burst duration in tests. */
  burstDurationMs?: number;
}

interface ActivePackState {
  packType: PackType;
  packCount: number;
  targetClass?: string | null;
  cards: CardViewData[];
  pulled: PulledCard[];
  goldRefunded: number;
  dustEarned: number;
  candyEarnedTotal: number;
  goldSpent: number;
}

export const ShopPage: React.FC<ShopPageProps> = ({
  onNavigateToDeckBuilder,
  onNavigateToQuests,
  onPackOpeningChange,
  fetchImpl = fetch,
  burstDurationMs = 1100,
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
  const [selectedClassPack, setSelectedClassPack] = useState<string>(
    auth.account?.starter_class ?? 'fire',
  );
  const [standardBulkChoice, setStandardBulkChoice] = useState<number | null>(null);
  const [classBulkChoice, setClassBulkChoice] = useState<number | null>(null);
  const [rerollingQuestId, setRerollingQuestId] = useState<number | null>(null);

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
        ...(typeof data.dust === 'number' ? { dust: data.dust } : {}),
        welcome_packs_remaining: data.welcome_packs_remaining,
        pity_counter: data.pity_counter,
      });
    } catch (err) {
      setError(
        err instanceof Error
          ? err.message
          : t('Could not load the Pokémon Center Shop. Please try again.'),
      );
    } finally {
      setIsLoading(false);
    }
  }, [sessionToken, fetchImpl]);

  useEffect(() => {
    void loadShopState();
  }, [loadShopState]);

  useEffect(() => {
    onPackOpeningChange?.(activePack !== null);
    return () => onPackOpeningChange?.(false);
  }, [activePack, onPackOpeningChange]);

  const gold = collection?.gold ?? auth.account?.gold ?? 0;
  const dust = collection?.dust ?? auth.account?.dust ?? 0;
  const welcomePacksRemaining =
    collection?.welcome_packs_remaining ?? auth.account?.welcome_packs_remaining ?? 0;
  const pityCounter = collection?.pity_counter ?? auth.account?.pity_counter ?? 0;
  const starterClassSlug = collection?.starter_class ?? auth.account?.starter_class ?? 'esper';
  const starterOption = getStarterClassOption(starterClassSlug);
  const quests = collection?.quests ?? [];
  const challengeQuests = collection?.challenge_quests ?? [];
  const classPackTickets = collection?.class_pack_tickets ?? {};
  const selectedClassTickets = classPackTickets[selectedClassPack] ?? 0;
  const selectedClassOption = getStarterClassOption(selectedClassPack);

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
  const canBuyClassPack =
    (selectedClassTickets > 0 || gold >= CLASS_PACK_COST_GOLD) && !isOpening && activePack === null;

  const maxAffordableStandard = Math.min(
    MAX_BULK_OPEN_PACKS,
    Math.floor(gold / PACK_COST_GOLD),
  );
  const defaultStandardBulk = Math.min(maxAffordableStandard, 5);
  const effectiveStandardBulk =
    maxAffordableStandard >= 2
      ? Math.max(2, Math.min(standardBulkChoice ?? defaultStandardBulk, maxAffordableStandard))
      : 2;

  const maxAffordableClass = Math.min(
    MAX_BULK_OPEN_PACKS,
    selectedClassTickets + Math.floor(gold / CLASS_PACK_COST_GOLD),
  );
  const defaultClassBulk =
    selectedClassTickets >= 2
      ? Math.min(selectedClassTickets, MAX_BULK_OPEN_PACKS)
      : Math.min(maxAffordableClass, 5);
  const effectiveClassBulk =
    maxAffordableClass >= 2
      ? Math.max(2, Math.min(classBulkChoice ?? defaultClassBulk, maxAffordableClass))
      : 2;
  const classBulkFreeUsed = Math.min(selectedClassTickets, effectiveClassBulk);
  const classBulkGoldCost = (effectiveClassBulk - classBulkFreeUsed) * CLASS_PACK_COST_GOLD;

  const handleRerollQuest = async (questId: number) => {
    if (!sessionToken || rerollingQuestId !== null) return;
    setRerollingQuestId(questId);
    setError(null);
    try {
      const res = await rerollChallengeQuest(sessionToken, questId, fetchImpl);
      matchAudio.playUiClick();
      setCollection((prev) => (prev ? { ...prev, challenge_quests: res.challenge_quests } : prev));
    } catch (err) {
      matchAudio.playUiError();
      setError(err instanceof Error ? err.message : t('Could not reroll quest right now.'));
    } finally {
      setRerollingQuestId(null);
    }
  };

  const openingRef = useRef(false);
  const collectionReqSeqRef = useRef(0);

  const handleOpenPack = async (packType: PackType) => {
    if (!sessionToken || isOpening || openingRef.current) return;
    if (packType === 'standard' && gold < PACK_COST_GOLD) {
      matchAudio.playUiError();
      setError(t('You need at least {0}G to buy a Standard Pack.', PACK_COST_GOLD));
      return;
    }
    if (packType === 'welcome' && welcomePacksRemaining <= 0) {
      matchAudio.playUiError();
      setError(t('No starter welcome packs remaining.'));
      return;
    }
    if (packType === 'class' && selectedClassTickets <= 0 && gold < CLASS_PACK_COST_GOLD) {
      matchAudio.playUiError();
      setError(t('You need at least {0}G to buy a Class Pack.', CLASS_PACK_COST_GOLD));
      return;
    }

    if (packType === 'standard' || (packType === 'class' && selectedClassTickets <= 0)) {
      matchAudio.playCoinClink();
    } else {
      matchAudio.playPackGrab();
    }

    openingRef.current = true;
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
        packType === 'class' ? selectedClassPack : undefined,
      );

      const viewCards = res.cards.map((pulled, idx) => pulledCardToCardViewData(pulled, idx));

      const refreshSeq = ++collectionReqSeqRef.current;
      setCollection((prev) => {
        if (!prev) return prev;
        let nextTickets = prev.class_pack_tickets;
        if (res.free_class_pack_used && res.target_class && prev.class_pack_tickets) {
          const cur = prev.class_pack_tickets[res.target_class] ?? 0;
          nextTickets = {
            ...prev.class_pack_tickets,
            [res.target_class]: Math.max(0, cur - 1),
          };
        }
        return {
          ...prev,
          gold: res.gold_balance,
          ...(typeof res.dust_balance === 'number' ? { dust: res.dust_balance } : {}),
          welcome_packs_remaining: res.welcome_packs_remaining,
          pity_counter: res.pity_counter,
          ...(nextTickets ? { class_pack_tickets: nextTickets } : {}),
        };
      });
      syncAccountEconomy({
        gold: res.gold_balance,
        ...(typeof res.dust_balance === 'number' ? { dust: res.dust_balance } : {}),
        welcome_packs_remaining: res.welcome_packs_remaining,
        pity_counter: res.pity_counter,
      });

      setActivePack({
        packType: res.pack_type,
        packCount: 1,
        targetClass: res.target_class,
        cards: viewCards,
        pulled: res.cards,
        goldRefunded: res.gold_refunded,
        dustEarned: res.dust_earned ?? 0,
        candyEarnedTotal: (res.candy_earned ?? []).reduce((sum, c) => sum + c.amount, 0),
        goldSpent: res.gold_spent,
      });

      if (res.gold_refunded > 0) {
        matchAudio.playCoinClink();
        const refundedNames = res.cards
          .filter((c) => c.is_duplicate_refund && c.refunded_gold > 0)
          .map((c) => `${getCatalogCard(c.card_id)?.name ?? c.name} (+${c.refunded_gold}G)`);
        setRefundToast({
          goldRefunded: res.gold_refunded,
          refundedNames,
        });
      } else {
        setRefundToast(null);
      }

      // Refresh collection counts in background so owned summary stays exact without
      // overwriting newer pack results if another pack opens before this completes.
      void fetchCollection(sessionToken, fetchImpl)
        .then((fresh) => {
          if (collectionReqSeqRef.current !== refreshSeq) return;
          setCollection(fresh);
          syncAccountEconomy({
            gold: fresh.gold,
            ...(typeof fresh.dust === 'number' ? { dust: fresh.dust } : {}),
            welcome_packs_remaining: fresh.welcome_packs_remaining,
            pity_counter: fresh.pity_counter,
          });
        })
        .catch(() => {
          // Keep optimistic economy balance from OpenPackResponse.
        });
    } catch (err) {
      matchAudio.playUiError();
      if (err instanceof CollectionApiError) {
        setError(err.message);
      } else {
        setError(t('Could not open pack right now. Please try again.'));
      }
    } finally {
      openingRef.current = false;
      setIsOpening(false);
    }
  };

  const handleOpenBulkPacks = async (packType: PackType, count: number) => {
    if (!sessionToken || isOpening || openingRef.current || count < 2) return;
    if (packType === 'standard' && gold < count * PACK_COST_GOLD) {
      matchAudio.playUiError();
      setError(t('You need at least {0}G to open {1} packs.', count * PACK_COST_GOLD, count));
      return;
    }
    if (packType === 'welcome' && welcomePacksRemaining < count) {
      matchAudio.playUiError();
      setError(t('Not enough welcome packs remaining.'));
      return;
    }
    const freeTicketsToUse = packType === 'class' ? Math.min(selectedClassTickets, count) : 0;
    const paidClassPacks = packType === 'class' ? count - freeTicketsToUse : 0;
    if (packType === 'class' && gold < paidClassPacks * CLASS_PACK_COST_GOLD) {
      matchAudio.playUiError();
      setError(
        t('You need at least {0}G to open {1} packs.', paidClassPacks * CLASS_PACK_COST_GOLD, count),
      );
      return;
    }

    if (packType === 'standard' || (packType === 'class' && paidClassPacks > 0)) {
      matchAudio.playCoinClink();
    } else {
      matchAudio.playPackGrab();
    }

    openingRef.current = true;
    setIsOpening(true);
    setError(null);
    setLastPackNotice(null);

    try {
      const idempotencyKey = generateIdempotencyKey();
      const res: OpenBulkPacksResponse = await openBulkGachaPacks(
        sessionToken,
        packType,
        count,
        idempotencyKey,
        fetchImpl,
        packType === 'class' ? selectedClassPack : undefined,
      );

      const viewCards = res.cards.map((pulled, idx) => pulledCardToCardViewData(pulled, idx));

      const refreshSeq = ++collectionReqSeqRef.current;
      setCollection((prev) =>
        prev
          ? {
              ...prev,
              gold: res.gold_balance,
              ...(typeof res.dust_balance === 'number' ? { dust: res.dust_balance } : {}),
              welcome_packs_remaining: res.welcome_packs_remaining,
              pity_counter: res.pity_counter,
              ...(res.class_pack_tickets ? { class_pack_tickets: res.class_pack_tickets } : {}),
            }
          : prev,
      );
      syncAccountEconomy({
        gold: res.gold_balance,
        ...(typeof res.dust_balance === 'number' ? { dust: res.dust_balance } : {}),
        welcome_packs_remaining: res.welcome_packs_remaining,
        pity_counter: res.pity_counter,
      });
      setStandardBulkChoice(null);
      setClassBulkChoice(null);

      setActivePack({
        packType: res.pack_type,
        packCount: res.packs_opened,
        targetClass: res.target_class,
        cards: viewCards,
        pulled: res.cards,
        goldRefunded: res.gold_refunded,
        dustEarned: res.dust_earned ?? 0,
        candyEarnedTotal: (res.candy_earned ?? []).reduce((sum, c) => sum + c.amount, 0),
        goldSpent: res.gold_spent,
      });

      if (res.gold_refunded > 0) {
        matchAudio.playCoinClink();
        const allRefunded = res.cards
          .filter((c) => c.is_duplicate_refund && c.refunded_gold > 0)
          .map((c) => `${getCatalogCard(c.card_id)?.name ?? c.name} (+${c.refunded_gold}G)`);
        const preview = allRefunded.slice(0, 3);
        if (allRefunded.length > 3) {
          preview.push(t('and {0} more', allRefunded.length - 3));
        }
        setRefundToast({
          goldRefunded: res.gold_refunded,
          refundedNames: preview,
        });
      } else {
        setRefundToast(null);
      }

      void fetchCollection(sessionToken, fetchImpl)
        .then((fresh) => {
          if (collectionReqSeqRef.current !== refreshSeq) return;
          setCollection(fresh);
          syncAccountEconomy({
            gold: fresh.gold,
            ...(typeof fresh.dust === 'number' ? { dust: fresh.dust } : {}),
            welcome_packs_remaining: fresh.welcome_packs_remaining,
            pity_counter: fresh.pity_counter,
          });
        })
        .catch(() => {
          // Keep optimistic economy balance from OpenBulkPacksResponse.
        });
    } catch (err) {
      matchAudio.playUiError();
      if (err instanceof CollectionApiError) {
        setError(err.message);
      } else {
        setError(t('Could not open pack right now. Please try again.'));
      }
    } finally {
      openingRef.current = false;
      setIsOpening(false);
    }
  };

  const handlePackDone = () => {
    if (!activePack) return;
    const count = activePack.cards.length;
    const bonusParts: string[] = [];
    if (activePack.dustEarned > 0) bonusParts.push(`+${activePack.dustEarned} ${t('Dust')}`);
    if (activePack.candyEarnedTotal > 0) {
      bonusParts.push(`+${activePack.candyEarnedTotal} ${t('Species Candy')}`);
    }
    const bonusSuffix = bonusParts.length > 0 ? ` (${bonusParts.join(' · ')})` : '';
    if (activePack.packCount > 1) {
      setLastPackNotice(
        activePack.packType === 'welcome'
          ? `${t('Added {0} cards from {1} Welcome Packs to your collection!', count, activePack.packCount)}${bonusSuffix}`
          : activePack.packType === 'class'
            ? `${t('Added {0} cards from {1} Class Packs to your collection!', count, activePack.packCount)}${bonusSuffix}`
            : `${t('Added {0} cards from {1} Standard Packs to your collection!', count, activePack.packCount)}${bonusSuffix}`,
      );
    } else {
      setLastPackNotice(
        activePack.packType === 'welcome'
          ? `${t('Added {0} Welcome Pack cards to your collection!', count)}${bonusSuffix}`
          : activePack.packType === 'class'
            ? `${t('Added {0} Class Pack cards to your collection!', count)}${bonusSuffix}`
            : `${t('Added {0} Standard Pack cards to your collection!', count)}${bonusSuffix}`,
      );
    }
    setActivePack(null);
  };

  const refundMessage = refundToast && (
    <div role="status" data-testid="duplicate-refund-toast" className="pk-message">
      <span>
        {t('Extra copies turned into')} <strong>+{refundToast.goldRefunded}G</strong>
        {refundToast.refundedNames.length > 0 && `: ${refundToast.refundedNames.join(', ')}`}
      </span>
      <button
        type="button"
        onClick={() => {
          matchAudio.playUiClick();
          setRefundToast(null);
        }}
        className="pk-link"
      >{t('Close')}</button>
    </div>
  );

  const goldBalance = (
    <div className="flex flex-wrap items-center justify-between gap-3">
      <div className="flex items-center gap-3">
        <span className="pk-coin !h-11 !w-11" aria-hidden="true" />
        <span
          data-testid="shop-gold-balance"
          className="font-[family-name:var(--pk-display)] whitespace-nowrap text-[34px] leading-none max-sm:text-[26px]"
        >
          {gold} G
        </span>
      </div>
      <div className="flex items-center gap-2" data-testid="shop-dust-balance">
        <span className="pk-dust" aria-hidden="true" />
        <span className="font-[family-name:var(--pk-display)] whitespace-nowrap text-[24px] leading-none text-[#1e5c99]">
          {dust} {t('Dust')}
        </span>
      </div>
    </div>
  );

  const pityMeter = (
    <div data-testid="shop-pity-counter">
      <h3 className="font-[family-name:var(--pk-display)] text-[21px]">{t('Next Legendary')}</h3>
      <p className="text-[17px] font-semibold leading-tight">{packsUntilGuaranteed === 1 ? t('Guaranteed within 1 pack') : t('Guaranteed within {0} packs', packsUntilGuaranteed)}</p>
      <span className="pkst-meter mt-1.5">
        <span style={{ width: `${pityPercent}%` }} />
        <b>
          {pityCounter} / {LEGENDARY_PITY_THRESHOLD}
        </b>
      </span>
    </div>
  );

  if (activePack) {
    return (
      <div data-testid="shop-page" className="pk-stage flex flex-col">
        <div data-testid="shop-pack-opener-stage" className="flex flex-1 flex-col">
          <PackOpener
            cards={activePack.cards}
            packCount={activePack.packCount}
            pulledMeta={activePack.pulled}
            goldRefunded={activePack.goldRefunded}
            dustEarned={activePack.dustEarned}
            packTitle={
              activePack.packType === 'welcome'
                ? t('{0} Welcome Pack', starterOption?.displayLabel ?? t('Starter'))
                : activePack.packType === 'class'
                  ? t(
                      '{0} Class Pack',
                      getStarterClassOption(activePack.targetClass ?? selectedClassPack)?.displayLabel ??
                        t('Class'),
                    )
                  : t('Standard Pack')
            }
            doneLabel={t('Claim Cards')}
            burstDurationMs={burstDurationMs}
            partner={resolveAccountPartner(auth.account)}
            packArtUrl={activePack.packType === 'standard' ? '/scenes/pack-standard.webp' : undefined}
            onDone={handlePackDone}
            className="flex-1"
          />
          {refundMessage}
          <div className="pk-paper mx-auto my-3 flex w-[min(620px,94%)] shrink-0 items-center justify-between gap-6 px-6 py-3 [&>:last-child]:w-[300px] max-sm:gap-4 max-sm:px-4 max-sm:[&>:last-child]:w-[210px]">
            {goldBalance}
            {pityMeter}
          </div>
        </div>
      </div>
    );
  }

  return (
    <div data-testid="shop-page" className="pk-stage flex flex-col gap-3 px-4 pb-4 pt-5">
      {error && (
        <div role="alert" data-testid="shop-error" className="pk-message pk-message--error">
          <span>{error}</span>
          <button
            type="button"
            onClick={() => {
              matchAudio.playUiClick();
              setError(null);
            }}
            className="pk-link"
          >{t('Dismiss')}</button>
        </div>
      )}
      {refundMessage}
      {lastPackNotice && (
        <div role="status" data-testid="pack-claimed-notice" className="pk-message pk-message--good">
          {lastPackNotice}
        </div>
      )}

      <div className="mx-auto grid w-full max-w-[1280px] flex-1 grid-cols-1 gap-5 lg:min-h-0 lg:grid-cols-[minmax(0,1fr)_360px]">
        <div className="pk-panel flex flex-col items-center px-4 pb-6 lg:min-h-0">
          <h2 className="pk-heading">{t('Pack Shop')}</h2>
          <div className="pk-scroll grid w-full flex-1 grid-cols-1 items-start gap-6 pt-4 md:grid-cols-3">
            <section data-testid="welcome-packs-banner" className="flex flex-col items-center gap-3 text-center">
              <div className="pkst-shelf">
                <img src="/scenes/pack.webp" alt={t('Welcome Pack')} data-sold-out={welcomePacksRemaining === 0} />
                <span data-testid="welcome-packs-remaining" className="pkst-shelf__tag">
                  {welcomePacksRemaining} / 8
                </span>
              </div>
              <h3 className="pk-title text-[24px] leading-none">{t('Welcome Pack')}</h3>
              <p className="min-h-[44px] max-w-[260px] text-[16px] font-semibold leading-tight text-[#f3dcae]">
                {welcomePacksRemaining > 0
                  ? t('5 {0} and Neutral cards. All 8 packs make a full deck.', starterOption?.displayLabel ?? starterClassSlug)
                  : t('All opened. Your first deck is ready to build.')}
              </p>
              {welcomePacksRemaining > 0 ? (
                <>
                  <button
                    type="button"
                    data-testid="open-welcome-pack-button"
                    disabled={!canOpenWelcome || isLoading}
                    onClick={() => void handleOpenPack('welcome')}
                    className="pk-btn min-w-[200px] text-[19px]"
                  >
                    {isOpening ? t('Opening...') : t('Open for Free')}
                  </button>
                  {welcomePacksRemaining >= 2 && (
                    <button
                      type="button"
                      data-testid="open-all-welcome-packs-button"
                      disabled={!canOpenWelcome || isLoading}
                      onClick={() => void handleOpenBulkPacks('welcome', welcomePacksRemaining)}
                      className="pk-btn pk-btn--stone pk-btn--small min-w-[200px]"
                    >
                      {isOpening ? t('Opening...') : t('Open All ({0})', welcomePacksRemaining)}
                    </button>
                  )}
                </>
              ) : (
                onNavigateToDeckBuilder && (
                  <button
                    type="button"
                    data-testid="welcome-done-deckbuilder-button"
                    onClick={() => {
                      matchAudio.playUiSelect();
                      onNavigateToDeckBuilder();
                    }}
                    className="pk-btn min-w-[200px] text-[19px]"
                  >{t('Build a Deck')}</button>
                )
              )}
            </section>

            <section data-testid="standard-pack-card" className="flex flex-col items-center gap-3 text-center">
              <div className="pkst-shelf">
                <img src="/scenes/pack-standard.webp" alt={t('Standard Pack')} />
                <span className="pkst-shelf__tag">
                  <span className="pk-coin" aria-hidden="true" /> {PACK_COST_GOLD}
                </span>
              </div>
              <h3 className="pk-title text-[24px] leading-none">{t('Standard Pack')}</h3>
              <p className="min-h-[44px] max-w-[260px] text-[16px] font-semibold leading-tight text-[#f3dcae]">
                {gold < PACK_COST_GOLD ? (
                  <span data-testid="insufficient-gold-hint">{t('{0} more gold needed. Earn it from matches and quests.', PACK_COST_GOLD - gold)}</span>
                ) : (
                  t('5 cards from every class + Pocket Dust.')
                )}
              </p>
              <button
                type="button"
                data-testid="buy-standard-pack-button"
                disabled={!canBuyStandard || isLoading}
                onClick={() => void handleOpenPack('standard')}
                className="pk-btn min-w-[200px] text-[19px]"
              >
                {isOpening ? t('Opening...') : t('Buy for {0} G', PACK_COST_GOLD)}
              </button>
              {maxAffordableStandard >= 2 && (
                <div data-testid="standard-bulk-controls" className="pk-bulk-box">
                  <div className="pk-bulk-stepper">
                    <button
                      type="button"
                      data-testid="standard-bulk-dec"
                      aria-label={t('Decrease pack count')}
                      disabled={effectiveStandardBulk <= 2 || isOpening || isLoading}
                      onClick={() => {
                        matchAudio.playUiClick();
                        setStandardBulkChoice(Math.max(2, effectiveStandardBulk - 1));
                      }}
                      className="pk-bulk-step-btn"
                    >
                      −
                    </button>
                    <span data-testid="standard-bulk-count" className="pk-bulk-count">
                      {t('{0} packs', effectiveStandardBulk)}
                    </span>
                    <button
                      type="button"
                      data-testid="standard-bulk-inc"
                      aria-label={t('Increase pack count')}
                      disabled={effectiveStandardBulk >= maxAffordableStandard || isOpening || isLoading}
                      onClick={() => {
                        matchAudio.playUiClick();
                        setStandardBulkChoice(
                          Math.min(maxAffordableStandard, effectiveStandardBulk + 1),
                        );
                      }}
                      className="pk-bulk-step-btn"
                    >
                      +
                    </button>
                    <button
                      type="button"
                      data-testid="standard-bulk-max"
                      disabled={effectiveStandardBulk === maxAffordableStandard || isOpening || isLoading}
                      onClick={() => {
                        matchAudio.playUiClick();
                        setStandardBulkChoice(maxAffordableStandard);
                      }}
                      className="pk-bulk-max-btn"
                    >
                      {t('Max')}
                    </button>
                  </div>
                  <button
                    type="button"
                    data-testid="bulk-standard-pack-button"
                    disabled={!canBuyStandard || isLoading}
                    onClick={() => void handleOpenBulkPacks('standard', effectiveStandardBulk)}
                    className="pk-btn pk-btn--stone pk-btn--small min-w-[200px]"
                  >
                    {isOpening
                      ? t('Opening...')
                      : t(
                          'Open {0} ({1} G)',
                          effectiveStandardBulk,
                          effectiveStandardBulk * PACK_COST_GOLD,
                        )}
                  </button>
                </div>
              )}
            </section>

            <section data-testid="class-pack-card" className="flex flex-col items-center gap-3 text-center">
              <div className="pkst-shelf">
                <img src="/scenes/pack.webp" alt={t('Class Pack')} />
                <span className="pkst-shelf__tag">
                  {selectedClassTickets > 0 ? (
                    t('Free ×{0}', selectedClassTickets)
                  ) : (
                    <>
                      <span className="pk-coin" aria-hidden="true" /> {CLASS_PACK_COST_GOLD}
                    </>
                  )}
                </span>
              </div>
              <h3 className="pk-title text-[24px] leading-none">{t('Class Pack')}</h3>
              <select
                aria-label={t('Select Class Pack')}
                data-testid="class-pack-selector"
                value={selectedClassPack}
                onChange={(e) => {
                  matchAudio.playUiSelect();
                  setSelectedClassPack(e.target.value);
                  setClassBulkChoice(null);
                }}
                className="pk-input !py-1 max-w-[210px] text-center text-[15px]"
              >
                {STARTER_CLASS_OPTIONS.map((opt) => {
                  const freeCount = classPackTickets[opt.slug] ?? 0;
                  return (
                    <option key={opt.slug} value={opt.slug}>
                      {opt.displayLabel}
                      {freeCount > 0 ? ` (${t('Free ×{0}', freeCount)})` : ''}
                    </option>
                  );
                })}
              </select>
              <p className="min-h-[36px] max-w-[260px] text-[15px] font-semibold leading-tight text-[#f3dcae]">
                {t('5 {0} & Neutral cards. Earn free packs from Gym Leaders!', selectedClassOption?.displayLabel ?? selectedClassPack)}
              </p>
              <button
                type="button"
                data-testid="buy-class-pack-button"
                disabled={!canBuyClassPack || isLoading}
                onClick={() => void handleOpenPack('class')}
                className="pk-btn min-w-[200px] text-[19px]"
              >
                {isOpening
                  ? t('Opening...')
                  : selectedClassTickets > 0
                    ? t('Open Free Ticket')
                    : t('Buy for {0} G', CLASS_PACK_COST_GOLD)}
              </button>
              {maxAffordableClass >= 2 && (
                <div data-testid="class-bulk-controls" className="pk-bulk-box">
                  <div className="pk-bulk-stepper">
                    <button
                      type="button"
                      data-testid="class-bulk-dec"
                      aria-label={t('Decrease pack count')}
                      disabled={effectiveClassBulk <= 2 || isOpening || isLoading}
                      onClick={() => {
                        matchAudio.playUiClick();
                        setClassBulkChoice(Math.max(2, effectiveClassBulk - 1));
                      }}
                      className="pk-bulk-step-btn"
                    >
                      −
                    </button>
                    <span data-testid="class-bulk-count" className="pk-bulk-count">
                      {t('{0} packs', effectiveClassBulk)}
                    </span>
                    <button
                      type="button"
                      data-testid="class-bulk-inc"
                      aria-label={t('Increase pack count')}
                      disabled={effectiveClassBulk >= maxAffordableClass || isOpening || isLoading}
                      onClick={() => {
                        matchAudio.playUiClick();
                        setClassBulkChoice(Math.min(maxAffordableClass, effectiveClassBulk + 1));
                      }}
                      className="pk-bulk-step-btn"
                    >
                      +
                    </button>
                    <button
                      type="button"
                      data-testid="class-bulk-max"
                      disabled={effectiveClassBulk === maxAffordableClass || isOpening || isLoading}
                      onClick={() => {
                        matchAudio.playUiClick();
                        setClassBulkChoice(maxAffordableClass);
                      }}
                      className="pk-bulk-max-btn"
                    >
                      {t('Max')}
                    </button>
                  </div>
                  <button
                    type="button"
                    data-testid="bulk-class-pack-button"
                    disabled={!canBuyClassPack || isLoading}
                    onClick={() => void handleOpenBulkPacks('class', effectiveClassBulk)}
                    className="pk-btn pk-btn--stone pk-btn--small min-w-[200px]"
                  >
                    {isOpening
                      ? t('Opening...')
                      : classBulkGoldCost === 0
                        ? t('Open {0} Free', effectiveClassBulk)
                        : t('Open {0} ({1} G)', effectiveClassBulk, classBulkGoldCost)}
                  </button>
                  {classBulkFreeUsed > 0 && classBulkGoldCost > 0 && (
                    <span data-testid="class-bulk-mix-hint" className="text-[13px] font-semibold text-[#f3dcae]">
                      {t('Using {0} free ticket(s) + {1} G', classBulkFreeUsed, classBulkGoldCost)}
                    </span>
                  )}
                </div>
              )}
            </section>
          </div>
        </div>

        <aside className="pk-paper pk-scroll flex flex-col gap-4 overflow-y-auto px-6 py-5">
          {goldBalance}

          <div>
            <div className="flex items-center justify-between gap-2">
              <h3 className="font-[family-name:var(--pk-display)] text-[21px]">{t('Quests')}</h3>
              {onNavigateToQuests && (
                <button
                  type="button"
                  data-testid="shop-view-all-quests"
                  onClick={() => {
                    matchAudio.playUiSelect();
                    onNavigateToQuests();
                  }}
                  className="pk-link text-[14px] font-bold"
                >
                  {t('View All Quests')}
                </button>
              )}
            </div>
            {quests.length === 0 ? (
              <p className="text-[17px] font-semibold leading-snug">{t('Play matches to finish quests and earn gold.')}</p>
            ) : (
              <ul className="mt-1 flex flex-col gap-2.5">
                {quests.map((q) => (
                  <li key={q.id} className="text-[16px] font-semibold leading-tight">
                    <span className="flex justify-between gap-2">
                      <span>{serverText(q.description)}</span>
                      <span className="shrink-0 font-[family-name:var(--pk-display)] text-[#8a5108]">+{q.reward_gold} G</span>
                    </span>
                    <span className="pkst-meter mt-1">
                      <span style={{ width: `${Math.min(100, (q.progress / q.target_count) * 100)}%` }} />
                      <b>
                        {q.progress} / {q.target_count}
                      </b>
                    </span>
                  </li>
                ))}
              </ul>
            )}

            {challengeQuests.length > 0 && (
              <div className="mt-3 border-t border-[#c5a16a] pt-2.5">
                <h4 className="font-[family-name:var(--pk-display)] text-[18px] text-[#5e3107]">
                  {t('Challenge Quests')}
                </h4>
                <ul className="mt-1.5 flex flex-col gap-2.5">
                  {challengeQuests.map((q) => (
                    <li key={q.id} data-testid={`challenge-quest-${q.id}`} className="text-[15px] font-semibold leading-tight">
                      <div className="flex items-start justify-between gap-2">
                        <span>{serverText(q.description)}</span>
                        <button
                          type="button"
                          data-testid={`reroll-quest-${q.id}`}
                          disabled={rerollingQuestId === q.id}
                          onClick={() => void handleRerollQuest(q.id)}
                          className="pk-link shrink-0 text-[13px]"
                        >
                          {t('Reroll')}
                        </button>
                      </div>
                      <div className="flex items-center justify-between text-[13px] font-bold text-[#7c4d0f]">
                        <span>+{q.reward_gold}G · +{q.reward_dust ?? 0} {t('Dust')}</span>
                      </div>
                      <span className="pkst-meter mt-1">
                        <span style={{ width: `${Math.min(100, (q.progress / q.target_count) * 100)}%` }} />
                        <b>
                          {q.progress} / {q.target_count}
                        </b>
                      </span>
                    </li>
                  ))}
                </ul>
              </div>
            )}
          </div>

          {pityMeter}

          <details data-testid="shop-pack-rates" className="text-[16px] font-semibold leading-snug">
            <summary className="cursor-pointer font-[family-name:var(--pk-display)] text-[21px] font-normal">
              {t('Drop rates')}
            </summary>
            <table className="mt-1 w-full text-right tabular-nums">
              <thead>
                <tr>
                  <th className="text-left">{t('Rarity')}</th>
                  <th>{t('Per card')}</th>
                  <th>{t('Golden share')}</th>
                </tr>
              </thead>
              <tbody>
                {PACK_RATES.map(({ rarity, chance, golden }) => (
                  <tr key={rarity}>
                    <td className="text-left">{t(rarity)}</td>
                    <td>{chance}%</td>
                    <td>{golden}%</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <p className="mt-1.5">
              {t('Rates before the guarantees: every pack has at least one Rare or better. Cards you still need come before extra copies.')}
            </p>
          </details>

          <div data-testid="shop-owned-summary" className="mt-auto">
            <p className="text-[17px] font-semibold leading-tight">{t('You own {0} cards ({1} different, {2} golden).', ownedSummary.totalCopies, ownedSummary.uniqueCards, ownedSummary.goldenCopies)}</p>
            {onNavigateToDeckBuilder && (
              <button
                type="button"
                data-testid="shop-to-deckbuilder-button"
                onClick={() => {
                  matchAudio.playUiSelect();
                  onNavigateToDeckBuilder();
                }}
                className="pk-btn pk-btn--stone mt-3 w-full"
              >{t('View Collection')}</button>
            )}
          </div>
        </aside>
      </div>
    </div>
  );
};

export default ShopPage;
