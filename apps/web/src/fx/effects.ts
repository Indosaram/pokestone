import type { PokemonType } from '../assets/manifest';
import type { BoardThemeId } from '../boards/boardThemes';
import type { FxEngine, FxParticle, FxShape } from './fxEngine';

export interface FxPoint {
  x: number;
  y: number;
}

interface ElementStyle {
  core: string;
  main: string;
  deep: string;
  /** Particles thrown out by a hit. */
  debris: FxShape;
  /** Flying debris falls (positive) or rises (negative). */
  gravity: number;
}

const ELEMENTS: Record<PokemonType, ElementStyle> = {
  Normal: { core: '#fff6df', main: '#e8c88e', deep: '#8a6a44', debris: 'star', gravity: 260 },
  Fire: { core: '#ffe9a0', main: '#ff7a1c', deep: '#c22405', debris: 'flame', gravity: -240 },
  Water: { core: '#d6f6ff', main: '#2ea2ff', deep: '#0a4fc0', debris: 'bubble', gravity: 420 },
  Grass: { core: '#eaffb0', main: '#5fd13a', deep: '#1d7a22', debris: 'leaf', gravity: 170 },
  Electric: { core: '#fffbd0', main: '#ffd21f', deep: '#e08a00', debris: 'streak', gravity: 0 },
  Ice: { core: '#ffffff', main: '#8fe4ff', deep: '#3593d8', debris: 'snow', gravity: 130 },
  Fighting: { core: '#ffe2c4', main: '#ff6a3a', deep: '#a3200e', debris: 'star', gravity: 260 },
  Poison: { core: '#f3c4ff', main: '#b13fe0', deep: '#5a1488', debris: 'bubble', gravity: -170 },
  Ground: { core: '#ffe9b8', main: '#d79a45', deep: '#7b4a1a', debris: 'shard', gravity: 620 },
  Flying: { core: '#ffffff', main: '#a9d0ff', deep: '#5a82e0', debris: 'leaf', gravity: 60 },
  Psychic: { core: '#ffe0f4', main: '#ff4fb0', deep: '#9a1ec0', debris: 'glow', gravity: 0 },
  Bug: { core: '#f4ffb0', main: '#b0d820', deep: '#5a8010', debris: 'leaf', gravity: 170 },
  Rock: { core: '#ffeec0', main: '#c0a05a', deep: '#6a5128', debris: 'shard', gravity: 700 },
  Ghost: { core: '#dcd0ff', main: '#7a5cff', deep: '#33188c', debris: 'flame', gravity: -190 },
  Dragon: { core: '#d8dcff', main: '#5a6cff', deep: '#3a16c8', debris: 'flame', gravity: -120 },
  Dark: { core: '#ffb8c8', main: '#c02050', deep: '#34102c', debris: 'shard', gravity: 240 },
  Steel: { core: '#ffffff', main: '#b9d2e6', deep: '#5a7890', debris: 'shard', gravity: 520 },
  Fairy: { core: '#fff0fa', main: '#ff9ad6', deep: '#d04a9c', debris: 'star', gravity: 70 },
};

const TAU = Math.PI * 2;
const rand = (min: number, max: number) => min + Math.random() * (max - min);

function spray(
  fx: FxEngine,
  count: number,
  at: FxPoint,
  speed: [number, number],
  make: (angle: number) => Omit<FxParticle, 'x' | 'y' | 'vx' | 'vy'>,
  arc: [number, number] = [0, TAU],
): void {
  for (let i = 0; i < count; i += 1) {
    const angle = rand(arc[0], arc[1]);
    const v = rand(speed[0], speed[1]);
    fx.emit({ x: at.x, y: at.y, vx: Math.cos(angle) * v, vy: Math.sin(angle) * v, ...make(angle) });
  }
}

/** A hit: flash, shock ring, sparks and element debris. Power 1 is a light tap, 3 is a finisher. */
export function impact(fx: FxEngine, at: FxPoint, type: PokemonType, power = 1): void {
  const el = ELEMENTS[type];
  const k = Math.min(3, Math.max(0.7, power));
  fx.emit({ shape: 'glow', ...at, life: 0.3, size: 120 * k, endSize: 230 * k, color: el.main, endColor: el.deep, alpha: 0.85, fadeIn: 0.02 });
  fx.emit({ shape: 'rays', ...at, life: 0.4, size: 150 * k, endSize: 300 * k, rot: rand(0, TAU), color: el.core, endColor: el.main, alpha: 0.75, fadeIn: 0.02 });
  fx.emit({ shape: 'ring', ...at, life: 0.42, size: 40, endSize: 210 * k, color: el.main, alpha: 0.8, fadeIn: 0.02 });
  spray(fx, Math.round(16 * k), at, [240, 760 * Math.sqrt(k)], () => ({
    shape: 'streak', align: true, drag: 4.2, gravity: 260, life: rand(0.25, 0.6), size: rand(26, 62), endSize: 8, stretch: 0.13, color: el.core, endColor: el.main,
  }));
  spray(fx, Math.round(13 * k), at, [90, 420], () => ({
    shape: el.debris, drag: 2.2, gravity: el.gravity, life: rand(0.45, 1), size: rand(13, 32), endSize: 5, rot: rand(0, TAU), spin: rand(-7, 7), color: el.main, endColor: el.deep, additive: el.debris === 'shard' || el.debris === 'leaf' ? 0.15 : 0.9,
  }));
  spray(fx, 5, at, [20, 90], () => ({
    shape: 'smoke', drag: 1.4, gravity: -40, life: rand(0.7, 1.2), size: 60 * k, endSize: 150 * k, rot: rand(0, TAU), color: el.deep, alpha: 0.32, additive: 0.7,
  }));
  SIGNATURES[type](fx, at, k, el);
}

type Signature = (fx: FxEngine, at: FxPoint, k: number, el: ElementStyle) => void;

/** Particles that circle a point while moving from one radius to another. */
function swirl(
  fx: FxEngine,
  at: FxPoint,
  seconds: number,
  radius: [number, number],
  arms: number,
  turns: number,
  make: () => Omit<FxParticle, 'x' | 'y'>,
): void {
  const start = rand(0, TAU);
  fx.addEmitter((age) => {
    const f = Math.min(1, age / seconds);
    for (let arm = 0; arm < arms; arm += 1) {
      const a = start + (arm / arms) * TAU + f * turns * TAU;
      const d = radius[0] + (radius[1] - radius[0]) * f;
      fx.emit({ x: at.x + Math.cos(a) * d, y: at.y + Math.sin(a) * d, rot: a, ...make() });
    }
    return f < 1;
  });
}

function claws(fx: FxEngine, at: FxPoint, k: number, angle: number, count: number, look: Pick<FxParticle, 'color' | 'endColor' | 'additive'>): void {
  for (let i = 0; i < count; i += 1) {
    const offset = (i - (count - 1) / 2) * 30 * k;
    fx.emit({
      shape: 'streak', x: at.x + Math.cos(angle + Math.PI / 2) * offset, y: at.y + Math.sin(angle + Math.PI / 2) * offset, delay: i * 0.05, life: 0.42, size: 60, endSize: 230 * k, stretch: 0.13, rot: angle, fadeIn: 0.02, ...look,
    });
  }
}

/** What makes a hit of each type recognisable at a glance, on top of the shared flash and sparks. */
const SIGNATURES: Record<PokemonType, Signature> = {
  Normal: (fx, at, k, el) => {
    fx.emit({ shape: 'star', ...at, life: 0.35, size: 90, endSize: 260 * k, rot: rand(0, TAU), color: el.core, endColor: el.main });
  },
  Fire: (fx, at, k, el) => {
    fx.addEmitter((age) => {
      for (let i = 0; i < 2; i += 1) {
        fx.emit({ shape: 'flame', x: at.x + rand(-34, 34) * k, y: at.y + 44, vx: rand(-24, 24), vy: rand(-420, -220) * Math.sqrt(k), drag: 0.8, life: rand(0.35, 0.7), size: rand(60, 100) * Math.sqrt(k), endSize: 16, rot: rand(-0.3, 0.3), color: el.main, endColor: el.deep, alpha: 0.5, additive: 0.75 });
      }
      return age < 0.32;
    });
  },
  Water: (fx, at, k, el) => {
    fx.emit({ shape: 'ring', x: at.x, y: at.y + 30, life: 0.6, size: 60, endSize: 320 * k, stretch: 0.36, color: el.core, endColor: el.main });
    spray(fx, Math.round(30 * k), { x: at.x, y: at.y + 24 }, [260, 640], () => ({
      shape: 'bubble', gravity: 1300, life: rand(0.5, 0.95), size: rand(10, 34), endSize: 6, color: el.core, endColor: el.main,
    }), [-Math.PI * 0.8, -Math.PI * 0.2]);
  },
  Grass: (fx, at, k, el) => {
    swirl(fx, at, 0.5, [20, 110 * k], 3, 1.4, () => ({
      shape: 'leaf', life: rand(0.35, 0.6), size: rand(26, 44), endSize: 10, spin: 9, color: el.main, endColor: el.deep, additive: 0.1,
    }));
  },
  Electric: (fx, at, k, el) => {
    for (let i = 0; i < 3; i += 1) {
      fx.emit({ shape: 'bolt', x: at.x + rand(-14, 14), y: at.y - 190, life: 0.2, delay: i * 0.08, size: 420, stretch: 0.3, rot: Math.PI / 2, color: el.main, fadeIn: 0.01 });
    }
    for (let i = 0; i < 5; i += 1) {
      const a = rand(0, TAU);
      fx.emit({ shape: 'bolt', x: at.x + Math.cos(a) * 62, y: at.y + Math.sin(a) * 62, life: rand(0.16, 0.34), delay: rand(0, 0.14), size: 170 * Math.sqrt(k), stretch: 0.5, rot: a, color: el.main });
    }
  },
  Ice: (fx, at, k, el) => {
    for (let i = 0; i < 9; i += 1) {
      const a = (i / 9) * TAU + rand(-0.15, 0.15);
      fx.emit({ shape: 'streak', x: at.x + Math.cos(a) * 46 * k, y: at.y + Math.sin(a) * 46 * k, life: 0.75, size: 24, endSize: rand(90, 140) * k, stretch: 0.26, rot: a, color: '#ffffff', endColor: el.main, additive: 0.35, fadeIn: 0.02 });
    }
    fx.emit({ shape: 'snow', ...at, life: 0.8, size: 60, endSize: 210 * k, spin: 0.7, color: '#ffffff', endColor: el.main });
  },
  Fighting: (fx, at, k, el) => {
    for (let i = 0; i < 3; i += 1) {
      const p = { x: at.x + [-34, 32, 0][i] * k, y: at.y + [-20, 14, -4][i] * k };
      fx.emit({ shape: 'star', ...p, delay: i * 0.09, life: 0.24, size: 60, endSize: 190 * k, rot: rand(0, TAU), color: el.core, endColor: el.main, fadeIn: 0.01 });
      fx.emit({ shape: 'ring', ...p, delay: i * 0.09, life: 0.26, size: 20, endSize: 150 * k, color: el.main });
    }
  },
  Poison: (fx, at, k, el) => {
    spray(fx, Math.round(9 * k), at, [20, 90], () => ({
      shape: 'smoke', gravity: -60, drag: 1, life: rand(0.7, 1.2), size: 70, endSize: 170 * k, rot: rand(0, TAU), color: el.main, endColor: el.deep, alpha: 0.6, additive: 0.2,
    }));
    for (let i = 0; i < 16; i += 1) {
      fx.emit({ shape: 'bubble', x: at.x + rand(-60, 60) * k, y: at.y + rand(0, 50), vy: rand(-170, -60), delay: rand(0, 0.35), life: rand(0.4, 0.8), size: 8, endSize: rand(22, 46), color: el.core, endColor: el.main });
    }
  },
  Ground: (fx, at, k, el) => {
    const y = at.y + 46;
    fx.emit({ shape: 'ring', x: at.x, y, life: 0.55, size: 80, endSize: 420 * k, stretch: 0.3, color: el.core, endColor: el.deep });
    for (let i = -4; i <= 4; i += 1) {
      fx.emit({ shape: 'shard', x: at.x + i * 24 * k, y, vx: i * 26, vy: rand(-560, -330) * Math.sqrt(k), gravity: 1500, delay: Math.abs(i) * 0.03, life: 0.75, size: rand(26, 48), endSize: 16, spin: rand(-8, 8), color: el.main, endColor: el.deep, additive: 0 });
      fx.emit({ shape: 'smoke', x: at.x + i * 24 * k, y, vy: rand(-110, -40), delay: Math.abs(i) * 0.03, life: 0.8, size: 40, endSize: 120, rot: rand(0, TAU), color: el.main, alpha: 0.55, additive: 0 });
    }
  },
  Flying: (fx, at, k, el) => {
    for (let i = 0; i < 4; i += 1) {
      fx.emit({ shape: 'slash', ...at, delay: i * 0.07, life: 0.32, size: 90, endSize: 260 * k, rot: (i * TAU) / 4 + 0.4, spin: 5, color: '#ffffff', endColor: el.main, fadeIn: 0.02 });
    }
  },
  Psychic: (fx, at, k, el) => {
    for (let i = 0; i < 4; i += 1) {
      fx.emit({ shape: 'ring', ...at, delay: i * 0.09, life: 0.5, size: 270 * k, endSize: 20, color: el.main, endColor: el.core, fadeIn: 0.3 });
    }
    fx.emit({ shape: 'rune', ...at, life: 0.7, size: 60, endSize: 210 * k, spin: -5, color: el.main });
  },
  Bug: (fx, at, k, el) => {
    swirl(fx, at, 0.55, [130 * k, 10], 5, 0.9, () => ({
      shape: 'glow', vx: rand(-60, 60), vy: rand(-60, 60), life: 0.22, size: rand(14, 28), endSize: 5, color: el.core, endColor: el.main,
    }));
  },
  Rock: (fx, at, k, el) => {
    for (let i = 0; i < Math.round(14 * k); i += 1) {
      fx.emit({ shape: 'shard', x: at.x + rand(-60, 60) * k, y: at.y - rand(190, 280), vy: rand(300, 520), gravity: 1900, delay: rand(0, 0.12), life: 0.4, size: rand(24, 52), endSize: 24, stretch: rand(0.7, 1.2), rot: rand(0, TAU), spin: rand(-6, 6), color: el.deep, endColor: '#3c2c14', additive: 0, fadeIn: 0.02 });
    }
    spray(fx, Math.round(8 * k), { x: at.x, y: at.y + 30 }, [80, 260], () => ({
      shape: 'smoke', drag: 2.6, delay: 0.22, life: rand(0.5, 0.9), size: 40, endSize: rand(90, 140), rot: rand(0, TAU), color: el.main, endColor: el.deep, alpha: 0.6, additive: 0,
    }));
  },
  Ghost: (fx, at, k, el) => {
    fx.emit({ shape: 'smoke', ...at, life: 0.9, size: 250 * k, endSize: 90, spin: 1.5, color: '#1b0b44', alpha: 0.85, additive: 0 });
    swirl(fx, at, 0.6, [100 * k, 26], 4, 0.8, () => ({
      shape: 'flame', vy: -50, life: 0.34, size: 52, endSize: 12, spin: 0, color: el.main, endColor: el.deep, alpha: 0.32,
    }));
  },
  Dragon: (fx, at, k, el) => {
    swirl(fx, at, 0.5, [8, 130 * k], 2, 1.6, () => ({
      shape: 'flame', life: rand(0.3, 0.5), size: 74, endSize: 16, color: el.main, endColor: el.deep, alpha: 0.32,
    }));
    claws(fx, at, k, -0.8, 3, { color: el.core, endColor: el.main });
  },
  Dark: (fx, at, k, el) => {
    fx.emit({ shape: 'smoke', ...at, life: 0.8, size: 110, endSize: 270 * k, color: '#12040f', alpha: 0.9, additive: 0 });
    claws(fx, at, k, 0.9, 4, { color: el.core, endColor: el.main });
  },
  Steel: (fx, at, k, el) => {
    claws(fx, at, k, 0.78, 1, { color: '#ffffff', endColor: el.main });
    claws(fx, at, k, -0.78, 1, { color: '#ffffff', endColor: el.main });
    spray(fx, Math.round(18 * k), at, [300, 800], () => ({
      shape: 'streak', align: true, gravity: 900, drag: 1.2, life: rand(0.35, 0.7), size: rand(20, 46), endSize: 4, stretch: 0.1, color: '#fff4c0', endColor: '#ff9a2a',
    }));
  },
  Fairy: (fx, at, k, el) => {
    for (let i = 0; i < 12; i += 1) {
      const a = (i / 12) * TAU;
      fx.emit({ shape: 'star', ...at, vx: Math.cos(a) * 330 * k, vy: Math.sin(a) * 330 * k, drag: 3, life: 0.8, size: 34, endSize: 12, spin: 4, color: el.core, endColor: el.main });
    }
    for (let i = 0; i < 14; i += 1) {
      fx.emit({ shape: 'star', x: at.x + rand(-80, 80) * k, y: at.y - rand(20, 100), vy: rand(60, 150), delay: rand(0.05, 0.4), life: rand(0.4, 0.8), size: rand(10, 24), endSize: 3, color: '#ffffff', endColor: el.main });
    }
  },
};

export function slash(fx: FxEngine, at: FxPoint, angle: number, type: PokemonType, power = 1): void {
  const el = ELEMENTS[type];
  const size = 120 + 40 * power;
  fx.emit({ shape: 'slash', ...at, life: 0.28, size: size * 0.7, endSize: size * 1.25, rot: angle, spin: 2.4, color: el.core, endColor: el.main, fadeIn: 0.02 });
}

/** Distinct status-condition burst used when Burn / Toxic / Paralyze / Sleep / Confuse / Freeze lands or triggers. */
export function statusPulse(
  fx: FxEngine,
  at: FxPoint,
  status: 'Burn' | 'Toxic' | 'Paralyze' | 'Sleep' | 'Freeze' | 'Confuse',
): void {
  switch (status) {
    case 'Burn':
      fx.emit({ shape: 'ring', ...at, life: 0.42, size: 30, endSize: 165, color: '#ff8a2a', endColor: '#c22405' });
      spray(fx, 10, at, [60, 200], () => ({
        shape: 'flame', gravity: -240, drag: 1.8, life: rand(0.35, 0.65), size: rand(24, 46), endSize: 6, color: '#ffbe55', endColor: '#d42c0c',
      }));
      break;
    case 'Toxic':
      fx.emit({ shape: 'ring', ...at, life: 0.48, size: 32, endSize: 170, color: '#c45cff', endColor: '#5a1488' });
      spray(fx, 12, at, [40, 170], () => ({
        shape: 'bubble', gravity: -160, drag: 1.5, life: rand(0.4, 0.8), size: rand(12, 28), endSize: 4, color: '#f3c4ff', endColor: '#9f2ce0',
      }));
      break;
    case 'Paralyze':
      fx.emit({ shape: 'ring', ...at, life: 0.34, size: 28, endSize: 160, color: '#ffe84d', endColor: '#d48a00' });
      for (let i = 0; i < 4; i += 1) {
        const a = (i / 4) * TAU + rand(-0.3, 0.3);
        fx.emit({ shape: 'bolt', x: at.x + Math.cos(a) * 44, y: at.y + Math.sin(a) * 44, life: 0.24, delay: i * 0.04, size: 120, stretch: 0.45, rot: a, color: '#fff37a', endColor: '#f5b800' });
      }
      break;
    case 'Sleep':
      fx.emit({ shape: 'ring', ...at, life: 0.55, size: 120, endSize: 34, color: '#a89cff', endColor: '#4c3aa8' });
      spray(fx, 8, at, [25, 95], () => ({
        shape: 'glow', gravity: -50, drag: 1.2, life: rand(0.5, 0.9), size: rand(16, 30), endSize: 4, color: '#d8d0ff', endColor: '#5b44b8',
      }));
      break;
    case 'Confuse':
      swirl(fx, at, 0.45, [48, 22], 3, 1.2, () => ({
        shape: 'star', life: 0.32, size: 22, endSize: 6, spin: 7, color: '#ffd4f0', endColor: '#e0489e',
      }));
      break;
    case 'Freeze':
      fx.emit({ shape: 'snow', ...at, life: 0.55, size: 46, endSize: 160, spin: 0.6, color: '#ffffff', endColor: '#8fe4ff' });
      break;
  }
}

/** Throws an element bolt along an arc. It lands after `seconds`. */
export function projectile(
  fx: FxEngine,
  from: FxPoint,
  to: FxPoint,
  type: PokemonType,
  seconds: number,
  boosted = false,
): void {
  const el = ELEMENTS[type];
  const distance = Math.hypot(to.x - from.x, to.y - from.y);
  const bend = distance * rand(0.1, 0.22) * (Math.random() < 0.5 ? -1 : 1);
  const normal = { x: -(to.y - from.y) / Math.max(1, distance), y: (to.x - from.x) / Math.max(1, distance) };
  const mid = { x: (from.x + to.x) / 2 + normal.x * bend, y: (from.y + to.y) / 2 + normal.y * bend };
  let last = from;
  fx.emit({ shape: 'ring', ...from, life: 0.3, size: 30, endSize: boosted ? 165 : 130, color: boosted ? '#86d8ff' : el.main });
  if (type === 'Electric') {
    const a = Math.atan2(to.y - from.y, to.x - from.x);
    for (let i = 0; i < 4; i += 1) {
      fx.emit({ shape: 'bolt', x: (from.x + to.x) / 2, y: (from.y + to.y) / 2, life: 0.24, delay: seconds * 0.45 + i * 0.05, size: distance * 1.04, stretch: 0.34, rot: a, color: el.main });
    }
  }
  fx.addEmitter((age) => {
    const raw = Math.min(1, age / seconds);
    const t = raw * raw * (3 - 2 * raw);
    const x = (1 - t) * (1 - t) * from.x + 2 * (1 - t) * t * mid.x + t * t * to.x;
    const y = (1 - t) * (1 - t) * from.y + 2 * (1 - t) * t * mid.y + t * t * to.y;
    const heading = Math.atan2(y - last.y, x - last.x);
    fx.emit({ shape: 'glow', x, y, life: 0.12, size: boosted ? 155 : 120, endSize: boosted ? 78 : 60, color: el.main, fadeIn: 0.01 });
    fx.emit({ shape: 'glow', x, y, life: 0.1, size: boosted ? 72 : 54, endSize: 30, color: boosted ? '#e4f8ff' : el.core, fadeIn: 0.01 });
    if (boosted && Math.random() < 0.72) {
      fx.emit({
        shape: 'star',
        x: x + rand(-18, 18),
        y: y + rand(-18, 18),
        vx: -Math.cos(heading) * rand(30, 110) + rand(-40, 40),
        vy: -Math.sin(heading) * rand(30, 110) + rand(-40, 40),
        life: rand(0.28, 0.56),
        size: rand(16, 30),
        endSize: 4,
        rot: rand(0, TAU),
        spin: rand(-6, 6),
        color: '#c4f0ff',
        endColor: '#8d68ff',
      });
    }
    const steps = Math.max(1, Math.ceil(Math.hypot(x - last.x, y - last.y) / 13));
    for (let i = 0; i < steps; i += 1) {
      const f = i / steps;
      fx.emit({
        shape: i % 2 ? el.debris : 'glow',
        x: last.x + (x - last.x) * f + rand(-7, 7),
        y: last.y + (y - last.y) * f + rand(-7, 7),
        vx: -Math.cos(heading) * rand(20, 120) + rand(-50, 50),
        vy: -Math.sin(heading) * rand(20, 120) + rand(-50, 50),
        gravity: el.gravity * 0.3,
        life: rand(0.25, 0.6),
        size: rand(18, 42),
        endSize: 4,
        rot: rand(0, TAU),
        spin: rand(-6, 6),
        color: el.main,
        endColor: el.deep,
        additive: 0.9,
      });
    }
    last = { x, y };
    return raw < 1;
  });
}

/** A minion lands: magic circle, dust, element sparks. Big minions hit harder. */
export function summon(fx: FxEngine, at: FxPoint, type: PokemonType, power = 1): void {
  const el = ELEMENTS[type];
  const foot = { x: at.x, y: at.y + 48 };
  fx.emit({ shape: 'rune', ...at, life: 0.8, size: 110, endSize: 185 + 35 * power, spin: 1.7, color: el.main, alpha: 0.55 });
  fx.emit({ shape: 'glow', ...at, life: 0.5, size: 260 * power, endSize: 130, color: el.main, fadeIn: 0.03 });
  fx.emit({ shape: 'ring', ...foot, life: 0.5, size: 50, endSize: 290 * power, stretch: 0.42, color: '#ffe9bd' });
  for (const side of [-1, 1]) {
    spray(fx, Math.round(7 * power), { x: foot.x + side * 26, y: foot.y }, [90, 330], () => ({
      shape: 'smoke', drag: 3, life: rand(0.5, 0.95), size: 34, endSize: rand(70, 120), rot: rand(0, TAU), color: '#d9bf94', alpha: 0.5, additive: 0,
    }), side < 0 ? [Math.PI * 0.94, Math.PI * 1.16] : [-Math.PI * 0.16, Math.PI * 0.06]);
  }
  spray(fx, Math.round(18 * power), at, [80, 380], () => ({
    shape: el.debris, drag: 2.4, gravity: el.gravity * 0.6 - 60, life: rand(0.5, 1.1), size: rand(12, 27), endSize: 3, rot: rand(0, TAU), spin: rand(-6, 6), color: el.main, endColor: el.deep, additive: 0.7,
  }));
  if (power > 1.4) {
    fx.emit({ shape: 'rays', ...at, life: 1.1, size: 300, endSize: 640, spin: 0.5, color: '#ffd98a', endColor: el.main, alpha: 0.9 });
  }
}

/** Pre-evolution light gather: inward streaks, spinning type rune, and rising white core. */
export function evolveCharge(fx: FxEngine, at: FxPoint, type: PokemonType, seconds = 0.56): void {
  const el = ELEMENTS[type];
  fx.emit({ shape: 'rune', ...at, life: seconds + 0.16, size: 220, endSize: 95, spin: 4.2, color: '#9dffdc', endColor: el.main, fadeIn: 0.14 });
  fx.emit({ shape: 'ring', ...at, life: seconds, size: 260, endSize: 46, color: '#ffffff', endColor: '#8dffcf', fadeIn: 0.25 });
  fx.addEmitter((age) => {
    const f = Math.min(1, age / seconds);
    for (let i = 0; i < 4; i += 1) {
      const a = rand(0, TAU);
      const d = rand(120, 235) * (1 - f * 0.45);
      const life = rand(0.18, 0.32);
      fx.emit({
        shape: 'streak',
        align: true,
        x: at.x + Math.cos(a) * d,
        y: at.y + Math.sin(a) * d,
        vx: (-Math.cos(a) * d) / life,
        vy: (-Math.sin(a) * d) / life,
        life,
        size: rand(34, 72),
        endSize: 8,
        stretch: 0.11,
        color: '#ffffff',
        endColor: i % 2 === 0 ? '#7affd0' : el.main,
      });
    }
    fx.emit({
      shape: 'glow',
      ...at,
      life: 0.1,
      size: 90 + 230 * f * f,
      color: '#ffffff',
      endColor: '#a8ffdf',
      alpha: 0.35 + 0.55 * f,
      fadeIn: 0.01,
    });
    return age < seconds;
  });
}

/** A minion evolves: blinding white starburst, emerald-gold & type shockwaves, and rising stars. */
export function evolve(fx: FxEngine, at: FxPoint, type: PokemonType): void {
  const el = ELEMENTS[type];
  fx.emit({ shape: 'glow', ...at, life: 0.65, size: 220, endSize: 480, color: '#ffffff', endColor: '#a8ffda', alpha: 0.95, fadeIn: 0.02 });
  fx.emit({ shape: 'rays', ...at, life: 1.15, size: 240, endSize: 640, spin: 1.5, color: '#fffbe0', endColor: el.main, alpha: 0.92, fadeIn: 0.03 });
  fx.emit({ shape: 'rune', ...at, life: 0.95, size: 120, endSize: 310, spin: -2.2, color: '#8dffcf', endColor: el.main, alpha: 0.8 });
  for (const [delay, color, endSize] of [
    [0, '#ffffff', 360],
    [0.11, '#72ffd0', 320],
    [0.24, el.main, 290],
  ] as const) {
    fx.emit({ shape: 'ring', ...at, delay, life: 0.62, size: 46, endSize, color, endColor: el.main, fadeIn: 0.02 });
  }
  spray(fx, 28, at, [180, 620], () => ({
    shape: 'streak', align: true, drag: 3, life: rand(0.32, 0.72), size: rand(36, 86), endSize: 6, stretch: 0.1, color: '#ffffff', endColor: '#ffe48a',
  }));
  spray(fx, 40, at, [130, 560], () => ({
    shape: el.debris, drag: 2.4, gravity: -110, delay: rand(0, 0.22), life: rand(0.65, 1.3), size: rand(14, 30), endSize: 3, rot: rand(0, TAU), spin: rand(-7, 7), color: el.main, endColor: el.deep, additive: 0.75,
  }));
  for (let i = 0; i < 22; i += 1) {
    fx.emit({
      shape: 'star',
      x: at.x + rand(-68, 68),
      y: at.y + rand(-24, 52),
      vx: rand(-36, 36),
      vy: rand(-220, -90),
      delay: rand(0, 0.35),
      life: rand(0.55, 1.05),
      size: rand(12, 28),
      endSize: 3,
      rot: rand(0, TAU),
      spin: rand(-5, 5),
      color: '#fffbe0',
      endColor: i % 2 === 0 ? '#6effc8' : '#ffd254',
    });
  }
}

/** An ongoing ability answers: a short pulse on its minion. */
export function abilityPulse(fx: FxEngine, at: FxPoint, type: PokemonType): void {
  const el = ELEMENTS[type];
  fx.emit({ shape: 'rune', ...at, life: 0.6, size: 90, endSize: 160, spin: 2.2, color: el.main, alpha: 0.8 });
  fx.emit({ shape: 'glow', ...at, life: 0.4, size: 170, endSize: 90, color: '#ffe9bd', fadeIn: 0.04 });
}

/** A Spell Damage minion enters play or evolves: arcane sapphire-violet seal and rising star motes. */
export function spellPowerSummon(fx: FxEngine, at: FxPoint, amount = 1): void {
  const k = Math.min(2.2, 0.9 + amount * 0.35);
  fx.emit({ shape: 'rune', ...at, life: 0.85, size: 96, endSize: 195 * k, spin: 2.4, color: '#78d2ff', endColor: '#9668ff', alpha: 0.82 });
  fx.emit({ shape: 'ring', ...at, life: 0.55, size: 42, endSize: 170 * k, color: '#a8e8ff', endColor: '#8c64ff' });
  for (let i = 0; i < Math.round(10 * k); i += 1) {
    fx.emit({
      shape: 'star',
      x: at.x + rand(-42, 42),
      y: at.y + rand(-24, 38),
      vx: rand(-24, 24),
      vy: rand(-150, -60),
      delay: rand(0, 0.25),
      life: rand(0.45, 0.9),
      size: rand(12, 24),
      endSize: 3,
      rot: rand(0, TAU),
      spin: rand(-5, 5),
      color: '#e4f8ff',
      endColor: '#8d68ff',
    });
  }
}

/** A Spell Damage minion resonates while empowering a spell or damaging secret. */
export function spellPowerPulse(fx: FxEngine, at: FxPoint, amount = 1): void {
  const k = Math.min(2, 0.9 + amount * 0.3);
  fx.emit({ shape: 'rune', ...at, life: 0.65, size: 84, endSize: 175 * k, spin: -2.8, color: '#7ad4ff', endColor: '#a272ff', alpha: 0.9 });
  fx.emit({ shape: 'glow', ...at, life: 0.45, size: 165 * k, endSize: 85, color: '#a8e4ff', endColor: '#7a5cff', fadeIn: 0.03 });
  spray(fx, Math.round(10 * k), at, [70, 230], () => ({
    shape: 'star',
    drag: 2.6,
    gravity: -90,
    life: rand(0.35, 0.72),
    size: rand(14, 26),
    endSize: 4,
    rot: rand(0, TAU),
    spin: rand(-6, 6),
    color: '#e8faff',
    endColor: '#8f6bff',
  }));
}

/** Streams arcane sapphire-violet energy from a Spell Damage minion into the caster's spell origin. */
export function spellPowerLink(fx: FxEngine, from: FxPoint, to: FxPoint, seconds = 0.34): void {
  const distance = Math.hypot(to.x - from.x, to.y - from.y);
  if (distance < 24) return;
  const bend = distance * 0.16 * (from.x < to.x ? -1 : 1);
  const normal = { x: -(to.y - from.y) / distance, y: (to.x - from.x) / distance };
  const mid = { x: (from.x + to.x) / 2 + normal.x * bend, y: (from.y + to.y) / 2 + normal.y * bend };
  fx.addEmitter((age) => {
    const raw = Math.min(1, age / seconds);
    const t = raw * raw * (3 - 2 * raw);
    const x = (1 - t) * (1 - t) * from.x + 2 * (1 - t) * t * mid.x + t * t * to.x;
    const y = (1 - t) * (1 - t) * from.y + 2 * (1 - t) * t * mid.y + t * t * to.y;
    fx.emit({ shape: 'glow', x, y, life: 0.16, size: 62, endSize: 22, color: '#8ad8ff', endColor: '#8d68ff', fadeIn: 0.01 });
    fx.emit({
      shape: 'star',
      x: x + rand(-10, 10),
      y: y + rand(-10, 10),
      vx: rand(-30, 30),
      vy: rand(-45, 15),
      life: rand(0.22, 0.44),
      size: rand(14, 24),
      endSize: 3,
      rot: rand(0, TAU),
      spin: rand(-6, 6),
      color: '#e8faff',
      endColor: '#9c72ff',
    });
    return raw < 1;
  });
}

/** Supercharged arcane casting circle when Spell Damage amplifies a spell or secret. */
export function spellPowerCast(fx: FxEngine, at: FxPoint, type: PokemonType, bonus: number): void {
  const el = ELEMENTS[type];
  const k = Math.min(2.1, 1 + bonus * 0.25);
  fx.emit({ shape: 'rune', ...at, life: 0.82, size: 110, endSize: 250 * k, spin: 2.6, color: '#8ad8ff', endColor: '#9668ff', alpha: 0.92 });
  fx.emit({ shape: 'ring', ...at, life: 0.56, size: 46, endSize: 240 * k, color: '#d8f4ff', endColor: el.main });
  fx.emit({ shape: 'rays', ...at, life: 0.52, size: 130, endSize: 290 * k, rot: rand(0, TAU), color: '#a8e4ff', endColor: '#8a60ff', alpha: 0.72, fadeIn: 0.03 });
  spray(fx, Math.round(14 * k), at, [110, 340], () => ({
    shape: 'star',
    drag: 2.8,
    life: rand(0.32, 0.68),
    size: rand(14, 28),
    endSize: 4,
    rot: rand(0, TAU),
    spin: rand(-7, 7),
    color: '#eefbff',
    endColor: '#8d68ff',
  }));
}

/** Arcane star shockwave layered onto an amplified spell impact. */
export function spellPowerImpact(fx: FxEngine, at: FxPoint, bonus: number): void {
  const k = Math.min(2, 0.9 + bonus * 0.28);
  fx.emit({ shape: 'ring', ...at, life: 0.48, size: 36, endSize: 220 * k, color: '#9ee4ff', endColor: '#8f64ff', alpha: 0.85, fadeIn: 0.02 });
  spray(fx, Math.round(12 * k), at, [160, 460], () => ({
    shape: 'star',
    drag: 3,
    life: rand(0.32, 0.68),
    size: rand(16, 32),
    endSize: 4,
    rot: rand(0, TAU),
    spin: rand(-8, 8),
    color: '#eefbff',
    endColor: '#8f66ff',
  }));
}

/** Behind the portrait while a Legendary is announced. Lasts `seconds`. */
export function legendaryEntrance(fx: FxEngine, at: FxPoint, type: PokemonType, seconds: number): void {
  const el = ELEMENTS[type];
  fx.emit({ shape: 'rays', ...at, life: seconds, size: 700, endSize: 1300, spin: 0.35, color: '#fff0b8', endColor: el.main, fadeIn: 0.1 });
  fx.emit({ shape: 'rune', ...at, life: seconds, size: 480, endSize: 620, spin: 0.9, color: el.main, fadeIn: 0.15 });
  fx.emit({ shape: 'ring', ...at, life: 0.7, size: 80, endSize: 1400, color: '#ffe08a', endColor: el.main });
  fx.addEmitter((age) => {
    for (let i = 0; i < 4; i += 1) {
      const a = rand(0, TAU);
      fx.emit({ shape: i % 2 ? el.debris : 'star', x: at.x + Math.cos(a) * rand(170, 260), y: at.y + Math.sin(a) * rand(190, 260), vx: Math.cos(a) * 90, vy: Math.sin(a) * 90 - 60, life: rand(0.4, 0.9), size: rand(18, 46), endSize: 4, rot: a, spin: rand(-5, 5), color: el.core, endColor: el.main });
    }
    return age < seconds - 0.25;
  });
}

export function death(fx: FxEngine, at: FxPoint, type: PokemonType): void {
  const el = ELEMENTS[type];
  fx.emit({ shape: 'glow', ...at, life: 0.4, size: 220, endSize: 90, color: '#fff0cf', endColor: el.main });
  spray(fx, 26, at, [120, 480], () => ({
    shape: 'shard', drag: 1.5, gravity: 720, life: rand(0.5, 1.05), size: rand(12, 34), endSize: 8, rot: rand(0, TAU), spin: rand(-12, 12), color: Math.random() < 0.5 ? '#c79a52' : el.main, endColor: '#4b2c12', additive: 0,
  }));
  spray(fx, 9, at, [20, 110], () => ({
    shape: 'smoke', drag: 1, gravity: -90, life: rand(0.8, 1.4), size: 70, endSize: 170, rot: rand(0, TAU), color: el.deep, alpha: 0.55, additive: 0.1,
  }));
  for (let i = 0; i < 12; i += 1) {
    fx.emit({ shape: 'glow', x: at.x + rand(-34, 34), y: at.y + rand(-30, 40), vy: rand(-190, -70), vx: rand(-22, 22), delay: rand(0.05, 0.45), life: rand(0.6, 1.2), size: rand(14, 30), endSize: 4, color: el.core, endColor: el.main });
  }
}

export function heal(fx: FxEngine, at: FxPoint): void {
  fx.emit({ shape: 'rune', ...at, life: 0.9, size: 90, endSize: 190, spin: -1.4, color: '#8dff8a', alpha: 0.75 });
  fx.emit({ shape: 'glow', ...at, life: 0.8, size: 110, endSize: 230, color: '#8dff8a', alpha: 0.75 });
  for (let i = 0; i < 26; i += 1) {
    fx.emit({ shape: i % 3 ? 'glow' : 'star', x: at.x + rand(-50, 50), y: at.y + rand(0, 62), vy: rand(-170, -60), delay: rand(0, 0.4), life: rand(0.5, 1), size: rand(12, 30), endSize: 3, color: '#fdffc4', endColor: '#4fe07a' });
  }
}

export function shieldBreak(fx: FxEngine, at: FxPoint): void {
  fx.emit({ shape: 'ring', ...at, life: 0.45, size: 90, endSize: 230, stretch: 1.2, color: '#ffe27a' });
  fx.emit({ shape: 'glow', ...at, life: 0.35, size: 240, endSize: 140, color: '#fff3b8' });
  spray(fx, 30, at, [150, 460], () => ({
    shape: 'shard', drag: 2, gravity: 420, life: rand(0.45, 0.9), size: rand(14, 36), endSize: 5, rot: rand(0, TAU), spin: rand(-9, 9), color: '#ffe88f', endColor: '#d98e12', alpha: 0.85, additive: 0.5,
  }));
}

export function superEffective(fx: FxEngine, at: FxPoint, type: PokemonType): void {
  const el = ELEMENTS[type];
  impact(fx, at, type, 2.4);
  fx.emit({ shape: 'rays', ...at, life: 1.15, size: 420, endSize: 980, spin: 0.7, color: el.core, endColor: el.main });
  fx.emit({ shape: 'ring', ...at, life: 0.75, delay: 0.1, size: 80, endSize: 900, color: el.core, endColor: el.main });
  spray(fx, 34, at, [420, 1150], () => ({
    shape: 'streak', align: true, drag: 3, life: rand(0.4, 0.85), size: rand(60, 130), endSize: 14, stretch: 0.09, color: el.core, endColor: el.main,
  }));
}

/** The losing hero breaks apart. Lasts about 1.2 seconds. */
export function heroExplosion(fx: FxEngine, at: FxPoint, type: PokemonType): void {
  const el = ELEMENTS[type];
  fx.addEmitter((age) => {
    if (Math.random() < 0.6) {
      fx.emit({ shape: 'bolt', x: at.x + rand(-30, 30), y: at.y + rand(-30, 30), life: 0.14, size: 150, stretch: 0.6, rot: rand(0, TAU), color: '#ffd27a' });
      impact(fx, { x: at.x + rand(-46, 46), y: at.y + rand(-50, 50) }, 'Fire', 0.7);
    }
    return age < 0.55;
  });
  fx.addEmitter((age) => {
    if (age < 0.6) return true;
    fx.emit({ shape: 'glow', ...at, life: 0.7, size: 1500, endSize: 700, color: '#fff3cf', endColor: '#ff8a2a', fadeIn: 0.02 });
    superEffective(fx, at, 'Fire');
    death(fx, at, type);
    spray(fx, 70, at, [260, 1000], () => ({
      shape: 'shard', drag: 1.1, gravity: 850, life: rand(0.8, 1.7), size: rand(18, 52), endSize: 12, rot: rand(0, TAU), spin: rand(-12, 12), color: Math.random() < 0.6 ? '#dba94c' : el.main, endColor: '#50300f', additive: 0,
    }));
    return false;
  });
}

const PARTY = ['#ffd34d', '#ff5a4a', '#4db4ff', '#77e06a', '#ff8ed0', '#fff3c4'];

export function celebrate(fx: FxEngine): void {
  const cx = fx.width / 2;
  fx.emit({ shape: 'glow', x: cx, y: fx.height * 0.36, life: 1, size: 1300, endSize: 800, color: '#ffe7a0' });
  for (const x of [0, fx.width]) {
    const arc: [number, number] = x === 0 ? [-Math.PI * 0.44, -Math.PI * 0.2] : [-Math.PI * 0.8, -Math.PI * 0.56];
    spray(fx, 80, { x, y: fx.height }, [500, 1250], () => ({
      shape: Math.random() < 0.6 ? 'leaf' : 'shard', drag: 1.1, gravity: 620, delay: rand(0, 0.5), life: rand(2, 3.6), size: rand(14, 28), rot: rand(0, TAU), spin: rand(-9, 9), color: PARTY[Math.floor(rand(0, PARTY.length))], additive: 0,
    }), arc);
  }
  fx.addEmitter((age, dt) => {
    if (Math.random() < dt * 3) {
      const at = { x: rand(fx.width * 0.12, fx.width * 0.88), y: rand(fx.height * 0.1, fx.height * 0.45) };
      const color = PARTY[Math.floor(rand(0, PARTY.length))];
      fx.emit({ shape: 'glow', ...at, life: 0.4, size: 220, endSize: 120, color });
      spray(fx, 36, at, [150, 430], () => ({
        shape: 'streak', align: true, drag: 1.8, gravity: 190, life: rand(0.7, 1.3), size: rand(22, 40), endSize: 5, stretch: 0.16, color: '#fff6d8', endColor: color,
      }));
    }
    return age < 5;
  });
}

const RARITY_COLOR = { Common: '#f4ead2', Rare: '#3fa0ff', Epic: '#a65cff', Legendary: '#ffb31f' } as const;
export type FxRarity = keyof typeof RARITY_COLOR;

export function cardReveal(fx: FxEngine, at: FxPoint, rarity: FxRarity, golden: boolean): void {
  const color = RARITY_COLOR[rarity];
  const power = { Common: 0.7, Rare: 1, Epic: 1.4, Legendary: 2.2 }[rarity];
  fx.emit({ shape: 'glow', ...at, life: 0.6, size: 300 * power, endSize: 460 * power, stretch: 1.3, color, fadeIn: 0.03 });
  fx.emit({ shape: 'ring', ...at, life: 0.6, size: 120, endSize: 430 * power, color });
  if (rarity !== 'Common') {
    fx.emit({ shape: 'rays', ...at, life: 1 + power * 0.5, size: 300, endSize: 560 * power, spin: 0.45, color: '#fff3cf', endColor: color });
  }
  spray(fx, Math.round(20 * power), at, [160, 560 * Math.sqrt(power)], () => ({
    shape: Math.random() < 0.5 ? 'star' : 'streak', align: true, drag: 2.6, gravity: 120, life: rand(0.5, 1.2), size: rand(18, 44), endSize: 4, stretch: 0.6, color: '#fffbe6', endColor: color,
  }));
  if (golden || rarity === 'Legendary') {
    for (let i = 0; i < 40; i += 1) {
      fx.emit({ shape: 'star', x: at.x + rand(-120, 120), y: at.y + rand(-60, 190), vy: rand(-150, -40), delay: rand(0, 1.3), life: rand(0.6, 1.3), size: rand(14, 38), endSize: 3, color: '#fff6c8', endColor: '#ffbf2f' });
    }
  }
}

/** Energy pulled into a point, ending in a white-out after `seconds`. */
export function charge(fx: FxEngine, at: FxPoint, seconds: number): void {
  fx.emit({ shape: 'rune', ...at, life: seconds + 0.2, size: 420, endSize: 300, spin: 3, color: '#7cc8ff', fadeIn: 0.3 });
  fx.addEmitter((age) => {
    const near = age / seconds;
    for (let i = 0; i < 4; i += 1) {
      const a = rand(0, TAU);
      const d = rand(190, 380);
      const life = rand(0.25, 0.45);
      fx.emit({ shape: 'streak', align: true, x: at.x + Math.cos(a) * d, y: at.y + Math.sin(a) * d, vx: (-Math.cos(a) * d) / life, vy: (-Math.sin(a) * d) / life, life, size: rand(40, 90), endSize: 12, stretch: 0.1, color: '#c6ecff', endColor: '#ffe28a' });
    }
    fx.emit({ shape: 'glow', ...at, life: 0.1, size: 120 + 420 * near * near, color: '#ffe9ac', alpha: 0.3 + 0.5 * near, fadeIn: 0.01 });
    return age < seconds;
  });
}

export function packBurst(fx: FxEngine, at: FxPoint): void {
  fx.emit({ shape: 'glow', ...at, life: 0.65, size: 1700, endSize: 900, color: '#fff8df', endColor: '#ffc04a', fadeIn: 0.02 });
  fx.emit({ shape: 'rays', ...at, life: 1.3, size: 600, endSize: 1400, spin: 0.6, color: '#fff3c4', endColor: '#4fa8ff' });
  for (let i = 0; i < 3; i += 1) {
    fx.emit({ shape: 'ring', ...at, life: 0.7, delay: i * 0.1, size: 60, endSize: 1050 - i * 220, color: i % 2 ? '#7cc8ff' : '#ffe08a' });
  }
  spray(fx, 60, at, [300, 1300], () => ({
    shape: 'streak', align: true, drag: 2.4, life: rand(0.4, 0.9), size: rand(50, 130), endSize: 10, stretch: 0.09, color: '#fffbe6', endColor: '#ffbd3f',
  }));
  spray(fx, 46, at, [160, 720], () => ({
    shape: 'shard', drag: 1.4, gravity: 640, life: rand(0.8, 1.5), size: rand(14, 38), rot: rand(0, TAU), spin: rand(-12, 12), color: Math.random() < 0.5 ? '#c93c2c' : '#3569c4', endColor: '#e0ac45', additive: 0,
  }));
}

interface Ambience {
  color: string;
  shape: FxShape;
  rise: number;
}

const AMBIENCE: Record<BoardThemeId, Ambience> = {
  'saffron-psychic-gym': { color: '#d774ff', shape: 'glow', rise: -26 },
  'pewter-rock-arena': { color: '#ffd9a0', shape: 'glow', rise: -12 },
  'cinnabar-volcano-caldera': { color: '#ff8a2a', shape: 'glow', rise: -60 },
  'vermilion-power-plant': { color: '#ffe04a', shape: 'star', rise: -20 },
  'laverre-fairy-garden': { color: '#ffb0e4', shape: 'leaf', rise: 26 },
  'celadon-rocket-hideout': { color: '#ff6a5a', shape: 'glow', rise: -18 },
  'cerulean-water-stadium': { color: '#8fe0ff', shape: 'bubble', rise: -34 },
  'lavender-pokemon-tower': { color: '#a48cff', shape: 'flame', rise: -30 },
  'viridian-ancient-forest': { color: '#d6ff7a', shape: 'glow', rise: -14 },
};

/** Quiet life on the table edge. Runs until the engine is cleared. */
export function boardAmbience(fx: FxEngine, theme: BoardThemeId): void {
  const { color, shape, rise } = AMBIENCE[theme];
  fx.addEmitter((age, dt) => {
    if (Math.random() < dt * 11) {
      const left = Math.random() < 0.5;
      fx.emit({
        shape, x: left ? rand(190, 470) : rand(810, 1090), y: Math.random() < 0.5 ? rand(30, 220) : rand(500, 690), vx: rand(-12, 12), vy: rise + rand(-12, 12), life: rand(2.2, 4.6), size: rand(6, 17), endSize: 3, rot: rand(0, TAU), spin: rand(-1.4, 1.4), color, alpha: 0.8, additive: shape === 'leaf' ? 0.3 : 1, fadeIn: 0.3,
      });
    }
    if (Math.random() < dt * 1.5) {
      const top = Math.random() < 0.5;
      fx.emit({ shape: 'glow', x: top ? 330 : 960, y: top ? 110 : 600, life: 2.6, size: 260, endSize: 330, color, alpha: 0.2, fadeIn: 0.45 });
    }
    return age >= 0;
  });
}

/** Warm healing-station glow, wall sconces, and sunlit skylight dust in the Pokémon Center lounge. */
export function hallAmbience(fx: FxEngine): void {
  const place = (u: number, v: number): FxPoint => {
    const scale = Math.max(fx.width / 1344, fx.height / 756);
    return { x: fx.width / 2 + (u - 0.5) * 1344 * scale, y: fx.height / 2 + (v - 0.5) * 756 * scale };
  };
  const sconces: readonly [number, number][] = [
    [0.125, 0.455],
    [0.27, 0.525],
    [0.73, 0.525],
    [0.875, 0.455],
  ];
  fx.addEmitter((age, dt) => {
    // Gentle rose-gold healing sparkles rising from the left & right Pokéball healing bays
    if (Math.random() < dt * 11) {
      const side = Math.random() < 0.5 ? rand(0.135, 0.215) : rand(0.785, 0.865);
      const mote = place(side, rand(0.62, 0.69));
      fx.emit({
        shape: Math.random() < 0.35 ? 'star' : 'glow',
        ...mote,
        vx: rand(-12, 12),
        vy: rand(-58, -22),
        drag: 0.4,
        life: rand(2.2, 4.2),
        size: rand(7, 14),
        endSize: 2,
        color: '#ffe8ee',
        endColor: '#ff96b0',
        alpha: 0.65,
        fadeIn: 0.35,
      });
    }
    // Sunlit golden dust motes drifting softly beneath the central glass skylight
    if (Math.random() < dt * 9) {
      const sun = place(rand(0.32, 0.68), rand(0.06, 0.42));
      fx.emit({
        shape: 'glow',
        ...sun,
        vx: rand(-8, 8),
        vy: rand(4, 16),
        life: rand(4, 7.5),
        size: rand(4, 10),
        color: '#fff2c6',
        alpha: 0.45,
        fadeIn: 0.45,
      });
    }
    // Soft ambient breathing glow on both Pokéball healing bays & brass wall sconces
    if (Math.random() < dt * 4) {
      const bayX = Math.random() < 0.5 ? 0.175 : 0.825;
      fx.emit({
        shape: 'glow',
        ...place(bayX, 0.64),
        life: 1.4,
        size: rand(260, 360),
        color: '#ff9fb4',
        alpha: 0.22,
        fadeIn: 0.5,
      });
      const [sx, sy] = sconces[Math.floor(Math.random() * sconces.length)];
      fx.emit({
        shape: 'glow',
        ...place(sx, sy),
        life: 1.1,
        size: rand(150, 220),
        color: '#ffd98a',
        alpha: 0.22,
        fadeIn: 0.45,
      });
    }
    return age >= 0;
  });
}
