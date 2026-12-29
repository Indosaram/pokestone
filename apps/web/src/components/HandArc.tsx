import React, { useEffect, useRef, useState } from 'react';
import { CardView, type CardViewData } from './CardView';
import { matchInputTelemetry, type GestureMeta } from '../state/inputTelemetry';

export interface ScreenPoint {
  x: number;
  y: number;
}

export interface HandCardEntry {
  instanceId: string;
  card: CardViewData;
  playable?: boolean;
  comboActive?: boolean;
  spellDamageBonus?: number;
  evolveReadyCost?: number;
}

export interface HandArcProps {
  cards: HandCardEntry[];
  selectedInstanceId?: string | null;
  draggingInstanceId?: string | null;
  /** Controlled instance ID currently shown in the parent's enlarged hover preview. */
  previewedInstanceId?: string | null;
  cardSize?: 'sm' | 'md' | 'lg';
  disableHover?: boolean;
  disableKeywordTooltip?: boolean;
  /** Keep hand slots stationary and hide the hovered slot while the parent renders an enlarged preview. */
  externalHoverPreview?: boolean;
  onCardClick?: (
    entry: HandCardEntry,
    gesture?: GestureMeta,
    e?: React.MouseEvent<HTMLDivElement>,
  ) => void;
  onCardHover?: (entry: HandCardEntry | null) => void;
  onDragStart?: (entry: HandCardEntry, origin: ScreenPoint) => boolean | void;
  onDragMove?: (entry: HandCardEntry, point: ScreenPoint) => void;
  onDragEnd?: (entry: HandCardEntry, point: ScreenPoint, gesture?: GestureMeta) => void;
  onDragCancel?: () => void;
  className?: string;
}

export const HandArc: React.FC<HandArcProps> = ({
  cards,
  selectedInstanceId = null,
  draggingInstanceId = null,
  previewedInstanceId,
  cardSize = 'sm',
  disableHover = false,
  disableKeywordTooltip = false,
  externalHoverPreview = false,
  onCardClick,
  onCardHover,
  onDragStart,
  onDragMove,
  onDragEnd,
  onDragCancel,
  className = '',
}) => {
  const [hoveredId, setHoveredId] = useState<string | null>(null);
  const hoveredIdRef = useRef<string | null>(null);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const suppressClickIdRef = useRef<string | null>(null);
  const suppressContextMenuRef = useRef(false);
  const activeDragRef = useRef<{
    pointerId: number;
    entry: HandCardEntry;
    sourceEl: HTMLElement | null;
    startPoint: ScreenPoint;
    started: boolean;
    startedAt: number;
    pointerSamples: number;
    pointerType: string;
    isTrusted: boolean;
  } | null>(null);

  useEffect(() => {
    if (disableHover || draggingInstanceId !== null || selectedInstanceId !== null) {
      hoveredIdRef.current = null;
      setHoveredId(null);
    }
  }, [disableHover, draggingInstanceId, selectedInstanceId]);

  useEffect(() => {
    const handlePointerMove = (e: PointerEvent) => {
      const current = activeDragRef.current;
      if (!current || (e.pointerId ?? 0) !== current.pointerId) return;
      current.pointerSamples += 1;
      current.isTrusted = current.isTrusted && e.isTrusted;
      const point = { x: e.clientX, y: e.clientY };
      const dist = Math.hypot(
        point.x - current.startPoint.x,
        point.y - current.startPoint.y,
      );
      if (!current.started && dist >= 8) {
        current.started = true;
        const accepted = onDragStart?.(current.entry, current.startPoint);
        if (accepted === false) {
          activeDragRef.current = null;
          return;
        }
      }
      if (current.started) {
        onDragMove?.(current.entry, point);
      }
    };

    const handlePointerUp = (e: PointerEvent) => {
      const current = activeDragRef.current;
      if (!current || (e.pointerId ?? 0) !== current.pointerId) return;
      activeDragRef.current = null;
      if (current.started) {
        if (
          e.type === 'pointerup' &&
          e.target instanceof Node &&
          current.sourceEl?.contains(e.target)
        ) {
          suppressClickIdRef.current = current.entry.instanceId;
        }
        if (e.type === 'pointercancel') {
          onDragCancel?.();
          return;
        }
        const gesture: GestureMeta = {
          input_mode: current.pointerType === 'touch' ? 'touch' : 'drag',
          gesture_ms: Math.max(1, Math.round(performance.now() - current.startedAt)),
          pointer_samples: current.pointerSamples,
          is_trusted: current.isTrusted && e.isTrusted,
        };
        matchInputTelemetry.recordGesture(gesture);
        onDragEnd?.(current.entry, { x: e.clientX, y: e.clientY }, gesture);
      }
    };

    const handleWindowPointerDown = (e: PointerEvent) => {
      if (
        hoveredIdRef.current !== null &&
        e.target instanceof Node &&
        !rootRef.current?.contains(e.target)
      ) {
        hoveredIdRef.current = null;
        setHoveredId(null);
        onCardHover?.(null);
      }
      if (e.button === 0) {
        suppressContextMenuRef.current = false;
        return;
      }
      if (e.button !== 2) return;
      const current = activeDragRef.current;
      if (!current) return;
      activeDragRef.current = null;
      if (current.started) {
        suppressContextMenuRef.current = true;
        e.preventDefault();
        onDragCancel?.();
      }
    };

    const handleContextMenu = (e: MouseEvent) => {
      if (suppressContextMenuRef.current) {
        suppressContextMenuRef.current = false;
        e.preventDefault();
        return;
      }
      const current = activeDragRef.current;
      if (!current) return;
      activeDragRef.current = null;
      if (current.started) {
        e.preventDefault();
        onDragCancel?.();
      }
    };

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      const current = activeDragRef.current;
      if (!current) return;
      activeDragRef.current = null;
      if (current.started) {
        onDragCancel?.();
      }
    };

    const handleBlur = () => {
      const current = activeDragRef.current;
      if (!current) return;
      activeDragRef.current = null;
      if (current.started) {
        onDragCancel?.();
      }
    };

    window.addEventListener('pointermove', handlePointerMove);
    window.addEventListener('pointerup', handlePointerUp);
    window.addEventListener('pointercancel', handlePointerUp);
    window.addEventListener('pointerdown', handleWindowPointerDown);
    window.addEventListener('contextmenu', handleContextMenu);
    window.addEventListener('keydown', handleKeyDown);
    window.addEventListener('blur', handleBlur);
    return () => {
      window.removeEventListener('pointermove', handlePointerMove);
      window.removeEventListener('pointerup', handlePointerUp);
      window.removeEventListener('pointercancel', handlePointerUp);
      window.removeEventListener('pointerdown', handleWindowPointerDown);
      window.removeEventListener('contextmenu', handleContextMenu);
      window.removeEventListener('keydown', handleKeyDown);
      window.removeEventListener('blur', handleBlur);
    };
  }, [onCardHover, onDragCancel, onDragEnd, onDragMove, onDragStart]);

  const count = cards.length;
  const maxSpreadDeg = Math.min(28, Math.max(8, count * 4.4));
  const overlapPx = count > 9 ? -93 : count > 8 ? -83 : count > 7 ? -71 : count > 6 ? -56 : count > 5 ? -46 : count > 3 ? -32 : -22;

  return (
    <div
      ref={rootRef}
      data-testid="hand-arc"
      className={[
        'pointer-events-none relative flex items-end justify-center px-3 select-none',
        className,
      ]
        .filter(Boolean)
        .join(' ')}
    >
      <div className="pointer-events-none relative flex items-end justify-center">
        {cards.map((entry, idx) => {
          const mid = (count - 1) / 2;
          const norm = count <= 1 ? 0 : (idx - mid) / Math.max(1, mid);
          const angleDeg = norm * (maxSpreadDeg / 2);
          const archDropPx = Math.round(norm * norm * (count > 5 ? 20 : 12));

          // Once a card is chosen or targeting is active nothing enlarges, so the hand never covers the board.
          const isHovered =
            !disableHover && hoveredId === entry.instanceId && selectedInstanceId === null;
          const isExternallyPreviewed =
            externalHoverPreview &&
            (previewedInstanceId !== undefined
              ? previewedInstanceId === entry.instanceId
              : isHovered);
          const isSelected = selectedInstanceId === entry.instanceId;
          const isDragging = draggingInstanceId === entry.instanceId;

          const transform = isHovered && !externalHoverPreview
            ? `translate3d(0, -92px, 0) rotate(0deg) scale3d(1.8, 1.8, 1)`
            : isSelected
              ? `translate3d(0, -56px, 0) rotate(0deg) scale3d(1.2, 1.2, 1)`
              : `translate3d(0, ${archDropPx}px, 0) rotate(${angleDeg.toFixed(2)}deg)`;

          return (
            <div
              key={entry.instanceId}
              data-testid={`hand-slot-${entry.instanceId}`}
              className="pointer-events-auto"
              style={{
                marginLeft: idx === 0 ? 0 : overlapPx,
                transform,
                zIndex: isHovered ? 80 : isSelected ? 65 : idx + 1,
                opacity: isDragging || isExternallyPreviewed ? 0 : 1,
                transformOrigin: 'bottom center',
                transition: 'transform 170ms cubic-bezier(0.22, 1, 0.36, 1), opacity 110ms ease',
              }}
            >
              <CardView
                card={entry.card}
                playable={entry.playable}
                comboActive={entry.comboActive}
                spellDamageBonus={entry.spellDamageBonus}
                evolveReadyCost={entry.evolveReadyCost}
                selected={isSelected}
                hoverable={false}
                disableKeywordTooltip={disableKeywordTooltip}
                size={cardSize}
                onClick={(_, e) => {
                  if (suppressClickIdRef.current === entry.instanceId) {
                    suppressClickIdRef.current = null;
                    e?.stopPropagation();
                    return;
                  }
                  const gesture: GestureMeta = {
                    input_mode: 'click',
                    gesture_ms: 1,
                    pointer_samples: 1,
                    is_trusted: e?.isTrusted ?? true,
                  };
                  matchInputTelemetry.recordGesture(gesture);
                  onCardClick?.(entry, gesture, e);
                }}
                onMouseEnter={() => {
                  hoveredIdRef.current = entry.instanceId;
                  setHoveredId(entry.instanceId);
                  onCardHover?.(entry);
                }}
                onMouseLeave={() => {
                  if (hoveredIdRef.current === entry.instanceId) {
                    hoveredIdRef.current = null;
                    onCardHover?.(null);
                  }
                  setHoveredId((prev) => (prev === entry.instanceId ? null : prev));
                }}
                onPointerDown={(_, e) => {
                  if (e.button !== 0) return;
                  suppressClickIdRef.current = null;
                  if (disableHover) return;
                  // A touch has no hover: holding a card down is how it is read.
                  hoveredIdRef.current = entry.instanceId;
                  setHoveredId(entry.instanceId);
                  onCardHover?.(entry);
                  if (!entry.playable) return;
                  const rect = e.currentTarget.getBoundingClientRect();
                  activeDragRef.current = {
                    pointerId: e.pointerId ?? 0,
                    entry,
                    sourceEl: e.currentTarget,
                    startPoint: {
                      x: rect.left + rect.width / 2,
                      y: rect.top + rect.height / 2,
                    },
                    started: false,
                    startedAt: performance.now(),
                    pointerSamples: 0,
                    pointerType: e.pointerType || 'mouse',
                    isTrusted: e.isTrusted,
                  };
                }}
              />
            </div>
          );
        })}
      </div>
    </div>
  );
};
