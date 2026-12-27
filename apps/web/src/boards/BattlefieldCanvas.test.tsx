import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { BattlefieldCanvas } from './BattlefieldCanvas';
import {
  BOARD_SLOTS,
  BoardManager,
  MAX_ACTIVE_RIGS,
  type SlotId,
  type ToyTriggerEvent,
} from './boardManager';
import { BOARD_THEMES, type BoardThemeId } from './boardThemes';

afterEach(() => {
  cleanup();
});

describe('boardThemes (9 themed Pokemon battlefields)', () => {
  it('defines all 9 distinct battlefields with unique IDs, terrain patterns, and >=2 corner toys each', () => {
    expect(BOARD_THEMES).toHaveLength(9);

    const ids = new Set(BOARD_THEMES.map((t) => t.id));
    const names = new Set(BOARD_THEMES.map((t) => t.name));
    const patterns = new Set(BOARD_THEMES.map((t) => t.terrainPattern));
    const toyIds = new Set<string>();

    expect(ids.size).toBe(9);
    expect(names.size).toBe(9);
    expect(patterns.size).toBe(9);

    const expectedIds: BoardThemeId[] = [
      'saffron-psychic-gym',
      'pewter-rock-arena',
      'cinnabar-volcano-caldera',
      'vermilion-power-plant',
      'laverre-fairy-garden',
      'celadon-rocket-hideout',
      'cerulean-water-stadium',
      'lavender-pokemon-tower',
      'viridian-ancient-forest',
    ];
    for (const id of expectedIds) {
      expect(ids.has(id)).toBe(true);
    }

    for (const theme of BOARD_THEMES) {
      expect(theme.toys.length).toBeGreaterThanOrEqual(2);
      for (const toy of theme.toys) {
        expect(toy.id.length).toBeGreaterThan(0);
        expect(toy.name.length).toBeGreaterThan(0);
        expect(toyIds.has(toy.id)).toBe(false);
        toyIds.add(toy.id);
      }
    }
    expect(toyIds.size).toBe(18);
  });

  it('defines 14 minion slots (7 player + 7 opponent) and 2 hero pedestals', () => {
    const playerMinions = BOARD_SLOTS.filter((s) => s.side === 'player' && s.kind === 'minion');
    const opponentMinions = BOARD_SLOTS.filter((s) => s.side === 'opponent' && s.kind === 'minion');
    const heroes = BOARD_SLOTS.filter((s) => s.kind === 'hero');

    expect(playerMinions).toHaveLength(7);
    expect(opponentMinions).toHaveLength(7);
    expect(heroes).toHaveLength(2);
    expect(BOARD_SLOTS).toHaveLength(MAX_ACTIVE_RIGS);
  });
});

describe('BoardManager GPU disposal & interactive corner toys', () => {
  it('returns GPU geometry and texture counts to exact baseline across 20 consecutive board switches (zero leak)', () => {
    const manager = new BoardManager({
      initialThemeId: BOARD_THEMES[0].id,
    });

    const baseline = manager.getPerfMetrics();
    expect(baseline.trackedGeometries).toBeGreaterThan(0);
    expect(baseline.trackedTextures).toBeGreaterThan(0);
    expect(baseline.drawCalls).toBeLessThanOrEqual(100);

    // Perform 20 consecutive board switches cycling through all 9 boards and ending back on board 0
    for (let i = 1; i <= 20; i++) {
      const nextTheme = i === 20 ? BOARD_THEMES[0] : BOARD_THEMES[i % BOARD_THEMES.length];
      manager.switchBoard(nextTheme.id);
      const metrics = manager.getPerfMetrics();
      expect(metrics.drawCalls).toBeLessThanOrEqual(100);
      expect(metrics.trackedTextures).toBe(baseline.trackedTextures);
    }

    const after20 = manager.getPerfMetrics();
    expect(after20.boardSwitchCount).toBe(20);
    expect(after20.activeThemeId).toBe(BOARD_THEMES[0].id);
    expect(after20.trackedGeometries).toBe(baseline.trackedGeometries);
    expect(after20.trackedTextures).toBe(baseline.trackedTextures);

    // Full dispose releases all geometries and textures to zero
    manager.dispose();
    const afterDispose = manager.getPerfMetrics();
    expect(afterDispose.trackedGeometries).toBe(0);
    expect(afterDispose.trackedTextures).toBe(0);
  });

  it('triggers all interactive corner toys on every board and fires callback', () => {
    const events: ToyTriggerEvent[] = [];
    const manager = new BoardManager({
      initialThemeId: BOARD_THEMES[0].id,
      onToyTriggered: (evt) => events.push(evt),
    });

    for (const theme of BOARD_THEMES) {
      manager.switchBoard(theme.id);
      const toys = manager.getActiveToys();
      expect(toys.length).toBeGreaterThanOrEqual(2);
      for (const toy of toys) {
        const res = manager.triggerToy(toy.id);
        expect(res).not.toBeNull();
        expect(res?.toyId).toBe(toy.id);
        expect(res?.boardId).toBe(theme.id);
      }
      manager.step(16.67);
    }

    expect(events).toHaveLength(18);
    manager.dispose();
  });

  it('supports up to 16 active rigs (14 minions + 2 heroes) within draw call budget', async () => {
    const manager = new BoardManager({
      initialThemeId: 'cinnabar-volcano-caldera',
      assetLoaderOptions: {
        activeMatch: true,
        fetchImpl: vi.fn(async () => new Response(null, { status: 404 })) as unknown as typeof fetch,
      },
    });

    for (let i = 0; i < BOARD_SLOTS.length; i++) {
      const slot = BOARD_SLOTS[i];
      await manager.setSlotOccupant(slot.id as SlotId, {
        slotId: slot.id as SlotId,
        dexId: 25,
        name: `Pokemon ${i}`,
        finish: i % 3 === 0 ? 'golden' : 'normal',
      });
    }

    const metrics = manager.getPerfMetrics();
    expect(metrics.activeRigs).toBe(16);
    expect(metrics.activeRigs).toBeLessThanOrEqual(MAX_ACTIVE_RIGS);
    expect(metrics.drawCalls).toBeLessThanOrEqual(100);

    manager.dispose();
  });
});

describe('BattlefieldCanvas component', () => {
  it('renders a single shared canvas, toggles Perf HUD, clicks corner toys, and handles webglcontextlost cleanly', () => {
    const onToyTriggered = vi.fn();
    const { container, rerender } = render(
      <BattlefieldCanvas
        themeId="saffron-psychic-gym"
        showPerfHud={true}
        onToyTriggered={onToyTriggered}
      />,
    );

    // Strictly 1 canvas element
    expect(container.querySelectorAll('canvas')).toHaveLength(1);
    expect(screen.getByTestId('perf-hud')).toBeTruthy();

    // Toggle Perf HUD off and back on
    fireEvent.click(screen.getByTestId('perf-hud-toggle'));
    expect(screen.queryByTestId('perf-hud')).toBeNull();
    fireEvent.click(screen.getByTestId('perf-hud-toggle'));
    expect(screen.getByTestId('perf-hud')).toBeTruthy();

    // Trigger a corner toy
    const toyBtn = screen.getByTestId('toy-btn-saffron-crystals');
    fireEvent.click(toyBtn);
    expect(onToyTriggered).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId('toy-feedback').textContent).toContain('Floating Psychic Crystals');

    // Switch board prop and verify still strictly 1 canvas
    rerender(
      <BattlefieldCanvas
        themeId="cinnabar-volcano-caldera"
        showPerfHud={true}
        onToyTriggered={onToyTriggered}
      />,
    );
    expect(container.querySelectorAll('canvas')).toHaveLength(1);
    expect(screen.getByTestId('toy-btn-cinnabar-volcano')).toBeTruthy();

    // Dispatch webglcontextlost and confirm 2D tabletop fallback renders without throwing
    const canvas = screen.getByTestId('battlefield-webgl-canvas');
    const lostEvent = new Event('webglcontextlost', { cancelable: true });
    expect(() => canvas.dispatchEvent(lostEvent)).not.toThrow();
    expect(screen.getByTestId('battlefield-2d-fallback')).toBeTruthy();
  });
});
