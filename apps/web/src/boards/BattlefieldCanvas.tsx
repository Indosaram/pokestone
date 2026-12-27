import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  BOARD_SLOTS,
  BoardManager,
  MAX_ACTIVE_RIGS,
  type BoardPerfMetrics,
  type SlotOccupant,
  type ToyTriggerEvent,
} from './boardManager';
import { getBoardTheme, type BoardThemeConfig, type BoardThemeId } from './boardThemes';

export interface BattlefieldCanvasProps {
  themeId: BoardThemeId;
  occupants?: SlotOccupant[];
  showPerfHud?: boolean;
  onTogglePerfHud?: () => void;
  onToyTriggered?: (event: ToyTriggerEvent) => void;
  onPerfUpdate?: (metrics: BoardPerfMetrics) => void;
  className?: string;
}

function TabletopFallback2D({
  theme,
  occupants,
  onTriggerToy,
  lastToyFeedback,
  contextLostReason,
}: {
  theme: BoardThemeConfig;
  occupants: SlotOccupant[];
  onTriggerToy: (toyId: string) => void;
  lastToyFeedback: string | null;
  contextLostReason: string;
}) {
  const occupantBySlot = useMemo(() => {
    const map = new Map<string, SlotOccupant>();
    for (const occ of occupants) {
      map.set(occ.slotId, occ);
    }
    return map;
  }, [occupants]);

  const opponentMinions = BOARD_SLOTS.filter((s) => s.side === 'opponent' && s.kind === 'minion');
  const playerMinions = BOARD_SLOTS.filter((s) => s.side === 'player' && s.kind === 'minion');
  const opponentHero = occupantBySlot.get('opponent-hero');
  const playerHero = occupantBySlot.get('player-hero');

  return (
    <div
      data-testid="battlefield-2d-fallback"
      data-theme-id={theme.id}
      className="relative h-full w-full overflow-hidden rounded-xl select-none"
      style={{
        backgroundColor: theme.palette.frameWood,
        boxShadow: 'inset 0 0 0 6px rgba(25, 16, 10, 0.55)',
      }}
    >
      <svg
        viewBox="0 0 1280 720"
        className="h-full w-full"
        role="img"
        aria-label={`${theme.name} 2D tabletop battlefield`}
      >
        <defs>
          <linearGradient id={`wood-${theme.id}`} x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stopColor={theme.palette.frameWood} />
            <stop offset="100%" stopColor={theme.palette.backdrop} />
          </linearGradient>
          <radialGradient id={`stone-${theme.id}`} cx="50%" cy="48%" r="65%">
            <stop offset="0%" stopColor={theme.palette.surfacePrimary} />
            <stop offset="100%" stopColor={theme.palette.surfaceSecondary} />
          </radialGradient>
        </defs>

        {/* Outer carved wooden frame */}
        <rect x="0" y="0" width="1280" height="720" fill={`url(#wood-${theme.id})`} />
        <rect
          x="26"
          y="22"
          width="1228"
          height="676"
          rx="18"
          fill={`url(#stone-${theme.id})`}
          stroke={theme.palette.trimMetal}
          strokeWidth="8"
        />

        {/* Brass corner brackets */}
        {[
          [18, 14],
          [1202, 14],
          [18, 646],
          [1202, 646],
        ].map(([bx, by], i) => (
          <rect
            key={i}
            x={bx}
            y={by}
            width="60"
            height="60"
            rx="8"
            fill={theme.palette.trimMetal}
            stroke="#3d2b18"
            strokeWidth="3"
          />
        ))}

        {/* Center arena brass divider & Pokeball medallion */}
        <line
          x1="48"
          y1="360"
          x2="1232"
          y2="360"
          stroke={theme.palette.trimMetal}
          strokeWidth="7"
          strokeOpacity="0.85"
        />
        <circle
          cx="640"
          cy="360"
          r="46"
          fill={theme.palette.pedestalStone}
          stroke={theme.palette.trimMetal}
          strokeWidth="8"
        />
        <circle cx="640" cy="360" r="18" fill={theme.palette.inlayAccent} />

        {/* Opponent Hero Pedestal (top center) */}
        <g transform="translate(640, 108)">
          <circle
            r="56"
            fill={theme.palette.pedestalStone}
            stroke={theme.palette.trimMetal}
            strokeWidth="6"
          />
          <text
            y="6"
            textAnchor="middle"
            fill="#2f241c"
            fontSize="14"
            fontWeight="700"
            fontFamily="Georgia, serif"
          >
            {opponentHero ? opponentHero.name : 'Opponent'}
          </text>
        </g>

        {/* Player Hero Pedestal (bottom center) */}
        <g transform="translate(640, 612)">
          <circle
            r="56"
            fill={theme.palette.pedestalStone}
            stroke={theme.palette.trimMetal}
            strokeWidth="6"
          />
          <text
            y="6"
            textAnchor="middle"
            fill="#2f241c"
            fontSize="14"
            fontWeight="700"
            fontFamily="Georgia, serif"
          >
            {playerHero ? playerHero.name : 'Player'}
          </text>
        </g>

        {/* 7 Opponent Minion Slots */}
        {opponentMinions.map((slot, idx) => {
          const cx = 232 + idx * 136;
          const occ = occupantBySlot.get(slot.id);
          return (
            <g key={slot.id} transform={`translate(${cx}, 252)`}>
              <circle
                r="42"
                fill={theme.palette.slotBase}
                stroke={theme.palette.trimMetal}
                strokeWidth="4"
              />
              {occ && (
                <circle
                  r="24"
                  fill={occ.finish === 'golden' ? '#e5b94c' : theme.palette.inlayAccent}
                  stroke="#3b2817"
                  strokeWidth="3"
                />
              )}
            </g>
          );
        })}

        {/* 7 Player Minion Slots */}
        {playerMinions.map((slot, idx) => {
          const cx = 232 + idx * 136;
          const occ = occupantBySlot.get(slot.id);
          return (
            <g key={slot.id} transform={`translate(${cx}, 468)`}>
              <circle
                r="42"
                fill={theme.palette.slotBase}
                stroke={theme.palette.trimMetal}
                strokeWidth="4"
              />
              {occ && (
                <circle
                  r="24"
                  fill={occ.finish === 'golden' ? '#e5b94c' : theme.palette.inlayAccent}
                  stroke="#3b2817"
                  strokeWidth="3"
                />
              )}
            </g>
          );
        })}
      </svg>

      {/* 2D fallback clickable corner toys */}
      {theme.toys.map((toy) => {
        const isTopLeft = toy.corner === 'top-left';
        return (
          <button
            key={toy.id}
            type="button"
            data-testid={`toy-btn-${toy.id}`}
            onClick={() => onTriggerToy(toy.id)}
            className={`absolute z-10 rounded-full border-2 px-3 py-1.5 text-xs font-semibold shadow-md transition-transform active:scale-95 ${
              isTopLeft ? 'left-5 top-5' : 'bottom-5 right-5'
            }`}
            style={{
              backgroundColor: theme.palette.pedestalStone,
              borderColor: theme.palette.trimMetal,
              color: '#2e2219',
            }}
          >
            {toy.name}
          </button>
        );
      })}

      {/* Subtle parchment status ribbon */}
      <div
        className="pointer-events-none absolute left-1/2 top-3 -translate-x-1/2 rounded-full border px-3 py-0.5 text-[11px] font-medium shadow"
        style={{
          backgroundColor: 'rgba(244, 236, 222, 0.92)',
          borderColor: theme.palette.trimMetal,
          color: '#3a2b1e',
        }}
      >
        2D Tabletop Mode ({contextLostReason}) — {theme.name}
      </div>

      {lastToyFeedback && (
        <div
          data-testid="toy-feedback"
          className="pointer-events-none absolute bottom-3 left-1/2 -translate-x-1/2 rounded-full border px-3 py-1 text-xs font-semibold shadow"
          style={{
            backgroundColor: 'rgba(247, 238, 221, 0.94)',
            borderColor: theme.palette.trimMetal,
            color: '#3a2a1a',
          }}
        >
          {lastToyFeedback}
        </div>
      )}
    </div>
  );
}

const EMPTY_OCCUPANTS: SlotOccupant[] = [];

export const BattlefieldCanvas: React.FC<BattlefieldCanvasProps> = ({
  themeId,
  occupants = EMPTY_OCCUPANTS,
  showPerfHud = true,
  onTogglePerfHud,
  onToyTriggered,
  onPerfUpdate,
  className = '',
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const managerRef = useRef<BoardManager | null>(null);
  const rafRef = useRef<number | null>(null);

  const [isFallback2D, setIsFallback2D] = useState(false);
  const [fallbackReason, setFallbackReason] = useState<string>('WebGL2 Fallback');
  const [internalHudOpen, setInternalHudOpen] = useState(showPerfHud);
  const [toyCounts, setToyCounts] = useState<Record<string, number>>({});
  const [lastToyFeedback, setLastToyFeedback] = useState<string | null>(null);
  const [perf, setPerf] = useState<BoardPerfMetrics>({
    fps: 60,
    drawCalls: 0,
    activeRigs: 0,
    geometries: 0,
    textures: 0,
    trackedGeometries: 0,
    trackedTextures: 0,
    boardSwitchCount: 0,
    activeThemeId: themeId,
  });

  const theme = useMemo(() => getBoardTheme(themeId), [themeId]);

  useEffect(() => {
    setInternalHudOpen(showPerfHud);
  }, [showPerfHud]);

  const handleToyEvent = useCallback(
    (event: ToyTriggerEvent) => {
      setToyCounts((prev) => ({
        ...prev,
        [event.toyId]: (prev[event.toyId] ?? 0) + 1,
      }));
      setLastToyFeedback(`${event.toyName} activated (#${event.triggerCount})`);
      onToyTriggered?.(event);
    },
    [onToyTriggered],
  );

  // Initialize single shared WebGL2 canvas + BoardManager once on mount
  useEffect(() => {
    const canvas = canvasRef.current;
    const container = containerRef.current;
    if (!canvas || !container) return;

    const rect = container.getBoundingClientRect();
    const width = Math.max(320, Math.round(rect.width || 1280));
    const height = Math.max(180, Math.round(rect.height || 720));

    const manager = new BoardManager({
      canvas,
      initialThemeId: themeId,
      width,
      height,
      onToyTriggered: handleToyEvent,
    });
    managerRef.current = manager;

    if (!manager.renderer) {
      setIsFallback2D(true);
      setFallbackReason('WebGL2 unavailable');
    } else {
      setIsFallback2D(false);
      // Render initial frame synchronously so drawCalls are populated immediately
      manager.step(performance.now());
    }
    setPerf(manager.getPerfMetrics());

    const handleContextLost = (event: Event) => {
      event.preventDefault();
      setIsFallback2D(true);
      setFallbackReason('webglcontextlost');
      if (rafRef.current !== null) {
        cancelAnimationFrame(rafRef.current);
        rafRef.current = null;
      }
    };

    const handleContextRestored = () => {
      const currentRect = container.getBoundingClientRect();
      const restored = manager.attachRenderer(
        canvas,
        Math.max(320, Math.round(currentRect.width || 1280)),
        Math.max(180, Math.round(currentRect.height || 720)),
      );
      if (restored) {
        setIsFallback2D(false);
        manager.switchBoard(manager.getActiveTheme().id);
        startLoop();
      }
    };

    canvas.addEventListener('webglcontextlost', handleContextLost, false);
    canvas.addEventListener('webglcontextrestored', handleContextRestored, false);

    let lastHudUpdate = 0;
    const tick = (now: number) => {
      manager.step(now);
      if (now - lastHudUpdate >= 250) {
        lastHudUpdate = now;
        const metrics = manager.getPerfMetrics();
        setPerf(metrics);
        onPerfUpdate?.(metrics);
      }
      rafRef.current = requestAnimationFrame(tick);
    };

    const startLoop = () => {
      if (rafRef.current !== null) {
        cancelAnimationFrame(rafRef.current);
      }
      if (manager.renderer) {
        rafRef.current = requestAnimationFrame(tick);
      }
    };

    startLoop();

    const handleResize = () => {
      const nextRect = container.getBoundingClientRect();
      if (nextRect.width > 0 && nextRect.height > 0) {
        manager.resize(Math.round(nextRect.width), Math.round(nextRect.height));
      }
    };

    let resizeObserver: ResizeObserver | null = null;
    if (typeof ResizeObserver !== 'undefined') {
      resizeObserver = new ResizeObserver(handleResize);
      resizeObserver.observe(container);
    }
    window.addEventListener('resize', handleResize);

    return () => {
      if (rafRef.current !== null) {
        cancelAnimationFrame(rafRef.current);
        rafRef.current = null;
      }
      canvas.removeEventListener('webglcontextlost', handleContextLost, false);
      canvas.removeEventListener('webglcontextrestored', handleContextRestored, false);
      window.removeEventListener('resize', handleResize);
      resizeObserver?.disconnect();
      manager.dispose();
      managerRef.current = null;
    };
    // Intentionally mount once so we keep strictly ONE shared WebGL2 canvas across board switches
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Switch board theme cleanly with explicit GPU disposal
  useEffect(() => {
    const manager = managerRef.current;
    if (!manager) return;
    if (manager.getActiveTheme().id !== themeId) {
      manager.switchBoard(themeId);
      const metrics = manager.getPerfMetrics();
      setPerf(metrics);
      onPerfUpdate?.(metrics);
    }
  }, [themeId, onPerfUpdate]);

  // Sync slot occupants (up to 16 active rigs: 14 minions + 2 heroes)
  useEffect(() => {
    const manager = managerRef.current;
    if (!manager) return;
    let cancelled = false;

    const sync = async () => {
      manager.clearAllOccupants();
      for (const occ of occupants.slice(0, MAX_ACTIVE_RIGS)) {
        if (cancelled) return;
        await manager.setSlotOccupant(occ.slotId, occ);
      }
      if (!cancelled) {
        const metrics = manager.getPerfMetrics();
        setPerf(metrics);
        onPerfUpdate?.(metrics);
      }
    };

    void sync();
    return () => {
      cancelled = true;
    };
  }, [occupants, onPerfUpdate]);

  const handleCanvasClick = useCallback((event: React.MouseEvent<HTMLCanvasElement>) => {
    const manager = managerRef.current;
    const canvas = canvasRef.current;
    if (!manager || !canvas) return;
    const rect = canvas.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const ndcX = ((event.clientX - rect.left) / rect.width) * 2 - 1;
    const ndcY = -((event.clientY - rect.top) / rect.height) * 2 + 1;
    manager.handlePointerClick(ndcX, ndcY);
  }, []);

  const triggerToyById = useCallback(
    (toyId: string) => {
      const manager = managerRef.current;
      if (manager) {
        const triggered = manager.triggerToy(toyId);
        if (triggered) return;
      }
      const toy = theme.toys.find((t) => t.id === toyId);
      if (toy) {
        const nextCount = (toyCounts[toyId] ?? 0) + 1;
        handleToyEvent({
          boardId: theme.id,
          toyId: toy.id,
          toyName: toy.name,
          triggerCount: nextCount,
        });
      }
    },
    [handleToyEvent, theme.id, theme.toys, toyCounts],
  );

  const handleToggleHud = useCallback(() => {
    if (onTogglePerfHud) {
      onTogglePerfHud();
    } else {
      setInternalHudOpen((prev) => !prev);
    }
  }, [onTogglePerfHud]);

  const hudVisible = onTogglePerfHud ? showPerfHud : internalHudOpen;

  return (
    <div
      ref={containerRef}
      data-testid="battlefield-stage"
      data-theme-id={theme.id}
      className={`relative aspect-video w-full overflow-hidden rounded-2xl border-4 shadow-2xl ${className}`}
      style={{
        borderColor: theme.palette.trimMetal,
        backgroundColor: theme.palette.backdrop,
      }}
    >
      {/* Single shared WebGL2 canvas (hidden visually only when 2D fallback is active) */}
      <canvas
        ref={canvasRef}
        data-testid="battlefield-webgl-canvas"
        onClick={handleCanvasClick}
        className={`block h-full w-full cursor-pointer ${isFallback2D ? 'hidden' : ''}`}
      />

      {/* Tactile 2D SVG/CSS tabletop fallback when webglcontextlost or WebGL2 unavailable */}
      {isFallback2D && (
        <div className="absolute inset-0">
          <TabletopFallback2D
            theme={theme}
            occupants={occupants}
            onTriggerToy={triggerToyById}
            lastToyFeedback={lastToyFeedback}
            contextLostReason={fallbackReason}
          />
        </div>
      )}

      {/* Corner Toy Interactive Brass Plaques (for 3D mode accessibility & crisp corner affordance) */}
      {!isFallback2D &&
        theme.toys.map((toy) => {
          const isTopLeft = toy.corner === 'top-left';
          const count = toyCounts[toy.id] ?? 0;
          return (
            <button
              key={toy.id}
              type="button"
              data-testid={`toy-btn-${toy.id}`}
              title={toy.interactionLabel}
              onClick={() => triggerToyById(toy.id)}
              className={`absolute z-10 flex items-center gap-1.5 rounded-full border-2 px-3 py-1 text-xs font-semibold shadow-md transition hover:brightness-105 active:scale-95 ${
                isTopLeft ? 'left-3.5 top-3.5' : 'bottom-3.5 right-3.5'
              }`}
              style={{
                backgroundColor: 'rgba(244, 234, 214, 0.92)',
                borderColor: theme.palette.trimMetal,
                color: '#342417',
              }}
            >
              <span
                className="inline-block h-2.5 w-2.5 rounded-full border border-stone-800/40"
                style={{ backgroundColor: toy.accentColor }}
              />
              <span>{toy.name}</span>
              {count > 0 && (
                <span className="rounded-full bg-amber-900/15 px-1.5 text-[10px] font-bold text-amber-950">
                  ×{count}
                </span>
              )}
            </button>
          );
        })}

      {/* Warm parchment toast on toy click */}
      {!isFallback2D && lastToyFeedback && (
        <div
          data-testid="toy-feedback"
          className="pointer-events-none absolute bottom-3.5 left-1/2 z-10 -translate-x-1/2 rounded-full border-2 px-3.5 py-1 text-xs font-semibold shadow-md"
          style={{
            backgroundColor: 'rgba(248, 239, 222, 0.94)',
            borderColor: theme.palette.trimMetal,
            color: '#3a2718',
          }}
        >
          {lastToyFeedback}
        </div>
      )}

      {/* Subtle carved-brass Perf HUD Toggle & Gauge */}
      <div className="absolute right-3.5 top-3.5 z-20 flex flex-col items-end gap-1.5">
        <button
          type="button"
          data-testid="perf-hud-toggle"
          onClick={handleToggleHud}
          className="rounded-full border-2 px-2.5 py-0.5 text-[11px] font-semibold tracking-wide shadow"
          style={{
            backgroundColor: 'rgba(68, 49, 34, 0.9)',
            borderColor: theme.palette.trimMetal,
            color: '#f5e8cf',
          }}
        >
          {hudVisible ? 'Hide Perf HUD' : 'Show Perf HUD'}
        </button>

        {hudVisible && (
          <div
            data-testid="perf-hud"
            data-board-id={perf.activeThemeId}
            data-fps={perf.fps}
            data-draw-calls={perf.drawCalls}
            data-active-rigs={perf.activeRigs}
            data-geometries={perf.geometries}
            data-textures={perf.textures}
            className="rounded-lg border-2 px-3 py-2 text-[11px] leading-tight shadow-lg"
            style={{
              backgroundColor: 'rgba(46, 34, 24, 0.88)',
              borderColor: theme.palette.trimMetal,
              color: '#f4e7ce',
              fontVariantNumeric: 'tabular-nums',
            }}
          >
            <div className="mb-1 flex items-center justify-between gap-4 border-b border-amber-200/20 pb-1 font-bold text-amber-200">
              <span>{theme.name}</span>
              <span>{isFallback2D ? '2D' : 'WebGL2'}</span>
            </div>
            <div className="grid grid-cols-2 gap-x-4 gap-y-0.5">
              <span>FPS:</span>
              <span className="text-right font-semibold">{perf.fps}</span>
              <span>Draw Calls:</span>
              <span className="text-right font-semibold">{perf.drawCalls} / 100</span>
              <span>Active Rigs:</span>
              <span className="text-right font-semibold">
                {perf.activeRigs} / {MAX_ACTIVE_RIGS}
              </span>
              <span>Geometries:</span>
              <span className="text-right font-semibold">{perf.geometries}</span>
              <span>Textures:</span>
              <span className="text-right font-semibold">{perf.textures}</span>
            </div>
          </div>
        )}
      </div>
    </div>
  );
};

export default BattlefieldCanvas;
