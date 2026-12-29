import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  BoardManager,
  MAX_ACTIVE_RIGS,
  type BoardPerfMetrics,
  type SlotOccupant,
  type ToyTriggerEvent,
} from './boardManager';
import type { FxEngine } from '../fx/fxEngine';
import { getBoardArtUrl, getBoardTheme, type BoardThemeConfig, type BoardThemeId } from './boardThemes';

export interface BattlefieldCanvasProps {
  themeId: BoardThemeId;
  occupants?: SlotOccupant[];
  showPerfHud?: boolean;
  hideChrome?: boolean;
  onTogglePerfHud?: () => void;
  onToyTriggered?: (event: ToyTriggerEvent) => void;
  onPerfUpdate?: (metrics: BoardPerfMetrics) => void;
  /** Lays the canvas above the table pieces so its effects light them, and hands out the engine. */
  onFxReady?: (fx: FxEngine) => void;
  className?: string;
}

function TabletopFallback2D({
  theme,
  occupants,
  hideChrome = false,
  onTriggerToy,
  lastToyFeedback,
  contextLostReason,
}: {
  theme: BoardThemeConfig;
  occupants: SlotOccupant[];
  hideChrome?: boolean;
  onTriggerToy: (toyId: string) => void;
  lastToyFeedback: string | null;
  contextLostReason: string;
}) {
  void occupants;

  return (
    <div
      data-testid="battlefield-2d-fallback"
      data-theme-id={theme.id}
      className="relative h-full w-full overflow-hidden select-none bg-[#172838]"
    >
      <img
        src={getBoardArtUrl(theme.id)}
        alt={`${theme.name} 2D tabletop battlefield`}
        draggable={false}
        className="h-full w-full object-cover"
      />

      {/* 2D fallback clickable corner diorama hotspots */}
      {theme.toys.map((toy) => {
        const isTopLeft = toy.corner === 'top-left';
        return (
          <button
            key={toy.id}
            type="button"
            data-testid={`toy-btn-${toy.id}`}
            title={toy.interactionLabel}
            aria-label={toy.name}
            onClick={() => onTriggerToy(toy.id)}
            className={
              hideChrome
                ? `absolute z-10 h-24 w-28 cursor-pointer rounded-2xl border border-transparent bg-transparent transition hover:bg-amber-200/10 active:scale-95 ${
                    isTopLeft ? 'left-[13%] top-[3%]' : 'bottom-[12%] right-[13%]'
                  }`
                : `absolute z-10 rounded-full border-2 px-3 py-1.5 text-xs font-semibold shadow-md transition-transform active:scale-95 ${
                    isTopLeft ? 'left-5 top-5' : 'bottom-5 right-5'
                  }`
            }
            style={
              hideChrome
                ? undefined
                : {
                    backgroundColor: theme.palette.pedestalStone,
                    borderColor: theme.palette.trimMetal,
                    color: '#2e2219',
                  }
            }
          >
            {hideChrome ? <span className="sr-only">{toy.name}</span> : toy.name}
          </button>
        );
      })}

      {!hideChrome && (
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
      )}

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
  hideChrome = false,
  onTogglePerfHud,
  onToyTriggered,
  onPerfUpdate,
  onFxReady,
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

    const width = Math.max(320, container.clientWidth || 1280);
    const height = Math.max(180, container.clientHeight || 720);

    const manager = new BoardManager({
      canvas,
      initialThemeId: themeId,
      width,
      height,
      effectsOnly: onFxReady !== undefined,
      onToyTriggered: handleToyEvent,
    });
    managerRef.current = manager;
    if (manager.renderer) onFxReady?.(manager.fx);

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
      const restored = manager.attachRenderer(
        canvas,
        Math.max(320, container.clientWidth || 1280),
        Math.max(180, container.clientHeight || 720),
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
      if (container.clientWidth > 0 && container.clientHeight > 0) {
        manager.resize(container.clientWidth, container.clientHeight);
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
      const renderer = manager.renderer;
      manager.dispose();
      managerRef.current = null;
      if (renderer) {
        queueMicrotask(() => {
          if (!canvas.isConnected) {
            renderer.forceContextLoss();
          }
        });
      }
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
    if (canvas.clientWidth <= 0 || canvas.clientHeight <= 0) return;
    const ndcX = (event.nativeEvent.offsetX / canvas.clientWidth) * 2 - 1;
    const ndcY = -(event.nativeEvent.offsetY / canvas.clientHeight) * 2 + 1;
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
      className={
        hideChrome
          ? `relative aspect-video w-full overflow-hidden ${className}`
          : `relative aspect-video w-full overflow-hidden rounded-2xl border-4 shadow-2xl ${className}`
      }
      style={{
        borderColor: hideChrome ? undefined : theme.palette.trimMetal,
        backgroundColor: '#142230',
        backgroundImage: `url('${getBoardArtUrl(theme.id)}')`,
        backgroundSize: 'cover',
        backgroundPosition: 'center',
      }}
    >
      {/* Single shared WebGL2 canvas (hidden visually only when 2D fallback is active) */}
      <canvas
        ref={canvasRef}
        data-testid="battlefield-webgl-canvas"
        onClick={handleCanvasClick}
        className={`block h-full w-full ${onFxReady ? 'pointer-events-none absolute inset-0 z-[45]' : 'cursor-pointer'} ${isFallback2D ? 'hidden' : ''}`}
      />

      {/* Tactile 2D tabletop fallback when webglcontextlost or WebGL2 unavailable */}
      {isFallback2D && (
        <div className="absolute inset-0">
          <TabletopFallback2D
            theme={theme}
            occupants={occupants}
            hideChrome={hideChrome}
            onTriggerToy={triggerToyById}
            lastToyFeedback={lastToyFeedback}
            contextLostReason={fallbackReason}
          />
        </div>
      )}

      {/* Corner Toy Interactive Hotspots (transparent over painted dioramas in match view, brass plaques in standalone gallery) */}
      {!isFallback2D &&
        theme.toys.map((toy) => {
          const isTopLeft = toy.corner === 'top-left';
          const count = toyCounts[toy.id] ?? 0;
          if (hideChrome) {
            return (
              <button
                key={toy.id}
                type="button"
                data-testid={`toy-btn-${toy.id}`}
                title={toy.interactionLabel}
                aria-label={toy.name}
                onClick={() => triggerToyById(toy.id)}
                className={`absolute z-10 h-24 w-28 cursor-pointer rounded-2xl border border-transparent bg-transparent transition hover:bg-amber-200/10 active:scale-95 ${
                  isTopLeft ? 'left-[13%] top-[3%]' : 'bottom-[12%] right-[13%]'
                }`}
              >
                <span className="sr-only">{toy.name}</span>
              </button>
            );
          }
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
      {(!hideChrome || hudVisible) && (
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
      )}
    </div>
  );
};

export default BattlefieldCanvas;
