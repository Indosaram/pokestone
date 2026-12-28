import { getAssetsByDexId, moveArtwork } from '../assets/manifest';
import { getCatalogCard, type CatalogCard } from '../state/collectionApi';
import { GameIcon } from './GameIcon';

export interface CardRowFaceProps {
  cardId: string;
  card: CatalogCard | undefined;
  count: number;
  golden?: boolean;
}

/** Inside of a `.pk-deck-row`: cost, name and copies printed over the card's art. */
export function CardRowFace({ cardId, card, count, golden = false }: CardRowFaceProps) {
  return (
    <>
      {card && (
        <img
          src={
            card.kind === 'Minion'
              ? getAssetsByDexId(card.dexId).officialArtworkRegular
              : moveArtwork(card.cardId)
          }
          alt=""
          className="absolute right-3 top-1/2 h-[72px] -translate-y-1/2 object-contain [mask-image:linear-gradient(90deg,transparent,#000_55%)]"
        />
      )}
      <span className="pk-mana-hex relative ml-1 h-[31px] w-[28px] text-[17px]">{card?.cost ?? '?'}</span>
      <span
        className={`pk-title relative min-w-0 flex-1 truncate px-2 text-[15px] ${golden ? '!text-[#ffdd72]' : ''}`}
      >
        {card?.name ?? cardId}
      </span>
      {golden && <GameIcon name="star" className="relative mr-1 h-4 w-4 text-[#ffdd72]" />}
      <span className="pk-gold-text relative flex h-full w-8 shrink-0 items-center justify-center bg-[#1c0f06]/80 text-[17px]">
        {count}
      </span>
    </>
  );
}

export interface CardRowListProps {
  cardIds: readonly string[];
  /** Adds stats and rules text under each name, for screens where the player picks between cards. */
  detailed?: boolean;
  className?: string;
}

/** Read-only card list, one row per card, cheapest first. */
export function CardRowList({ cardIds, detailed = false, className = '' }: CardRowListProps) {
  const counts = new Map<string, number>();
  for (const id of cardIds) counts.set(id, (counts.get(id) ?? 0) + 1);
  const rows = [...counts]
    .map(([cardId, count]) => ({ cardId, count, card: getCatalogCard(cardId) }))
    .sort((a, b) => (a.card?.cost ?? 0) - (b.card?.cost ?? 0));

  return (
    <ul className={`grid gap-x-6 gap-y-0.5 ${className}`}>
      {rows.map((row) => (
        <li key={row.cardId} className="pk-list-row">
          <span className="pk-list-row__cost">{row.card?.cost ?? '?'}</span>
          <span className="min-w-0 truncate">{row.card?.name ?? row.cardId}</span>
          {row.count > 1 && <span className="pk-list-row__count">×{row.count}</span>}
          {detailed && row.card && (
            <>
              {row.card.kind === 'Minion' && (
                <span className="pk-list-row__count">
                  {row.card.attack}/{row.card.health}
                </span>
              )}
              {row.card.text && <p className="pk-list-row__text">{row.card.text}</p>}
            </>
          )}
        </li>
      ))}
    </ul>
  );
}
