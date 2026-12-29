import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { prefersReducedMotion } from '../fx/FxSurface';
import type { ActiveMatchState } from '../state/matchClient';

export interface MatchDirector {
  /** Plays what must be seen before the board changes. Returns milliseconds to hold the old board. */
  before: (prev: ActiveMatchState, next: ActiveMatchState) => number;
  /** Runs once the new board is on screen. Returns milliseconds before the next update may play. */
  after: (prev: ActiveMatchState, next: ActiveMatchState) => number;
}

export type BattleSpeedMultiplier = 1 | 2 | 4;

/**
 * The server resolves a whole enemy turn within a few milliseconds. This queues those updates
 * and shows them one at a time, so every attack and card can be followed.
 */
export function useMatchPlayback(
  live: ActiveMatchState,
  director: MatchDirector,
  speedMultiplier: BattleSpeedMultiplier = 1,
) {
  const [shown, setShown] = useState(live);
  const shownRef = useRef(live);
  const seenRef = useRef(live);
  const queueRef = useRef<ActiveMatchState[]>([]);
  const timerRef = useRef<number | null>(null);
  const afterRef = useRef<{ prev: ActiveMatchState; next: ActiveMatchState } | null>(null);
  const directorRef = useRef(director);
  directorRef.current = director;
  const speedRef = useRef<BattleSpeedMultiplier>(speedMultiplier);
  speedRef.current = speedMultiplier;

  const commit = useCallback((next: ActiveMatchState) => {
    afterRef.current = { prev: shownRef.current, next };
    shownRef.current = next;
    setShown(next);
  }, []);

  const pace = useCallback((ms: number) => {
    if (ms <= 0) return 0;
    const speed = speedRef.current;
    if (speed >= 4) return Math.min(40, Math.round(ms / 4));
    const queueScaled =
      queueRef.current.length > 5 ? ms * 0.5 : queueRef.current.length > 2 ? ms * 0.75 : ms;
    return Math.round(queueScaled / speed);
  }, []);

  const advance = useCallback(() => {
    timerRef.current = null;
    const next = queueRef.current.shift();
    if (!next) return;
    const hold = pace(directorRef.current.before(shownRef.current, next));
    if (hold <= 0) {
      commit(next);
    } else {
      timerRef.current = window.setTimeout(() => commit(next), hold);
    }
  }, [commit, pace]);

  useLayoutEffect(() => {
    const matchChanged = live.matchId !== shownRef.current.matchId;
    const reconnected =
      (live.reconnectSeq ?? 0) !== (shownRef.current.reconnectSeq ?? 0);
    const conceded = live.ended?.reason === 'concede' && !shownRef.current.ended;
    if (live === seenRef.current) {
      if (shownRef.current !== live && timerRef.current === null && afterRef.current === null) {
        queueRef.current = [];
        shownRef.current = live;
        setShown(live);
      }
      return;
    }
    seenRef.current = live;
    if (
      matchChanged ||
      reconnected ||
      conceded ||
      prefersReducedMotion() ||
      document.hidden
    ) {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
      timerRef.current = null;
      queueRef.current = [];
      if (matchChanged || reconnected || document.hidden) {
        afterRef.current = null;
        shownRef.current = live;
        setShown(live);
      } else {
        commit(live);
      }
      return;
    }
    queueRef.current.push(live);
    if (timerRef.current === null && afterRef.current === null) advance();
  }, [advance, commit, live]);

  useLayoutEffect(() => {
    const step = afterRef.current;
    if (!step || step.next !== shown) return;
    afterRef.current = null;
    const rest =
      prefersReducedMotion() || document.hidden
        ? 0
        : pace(directorRef.current.after(step.prev, step.next));
    if (rest <= 0) {
      advance();
    } else {
      timerRef.current = window.setTimeout(advance, rest);
    }
  }, [advance, pace, shown]);

  useEffect(
    () => () => {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
      timerRef.current = null;
    },
    [],
  );

  return { shown, isCurrent: shown === live };
}
