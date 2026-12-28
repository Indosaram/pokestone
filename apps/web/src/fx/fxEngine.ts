import * as THREE from 'three';

/** Shapes are drawn by the fragment shader, so they stay sharp at any size. */
export const FX_SHAPE = {
  glow: 0,
  streak: 1,
  ring: 2,
  smoke: 3,
  flame: 4,
  leaf: 5,
  star: 6,
  shard: 7,
  rays: 8,
  slash: 9,
  bolt: 10,
  bubble: 11,
  snow: 12,
  rune: 13,
} as const;

export type FxShape = keyof typeof FX_SHAPE;

export interface FxParticle {
  shape: FxShape;
  x: number;
  y: number;
  vx?: number;
  vy?: number;
  /** Downward acceleration in stage pixels per second squared. */
  gravity?: number;
  /** Share of velocity lost per second. */
  drag?: number;
  life: number;
  delay?: number;
  size: number;
  endSize?: number;
  /** Height relative to width. */
  stretch?: number;
  rot?: number;
  spin?: number;
  /** Turn the particle to face its direction of travel. */
  align?: boolean;
  color: string;
  endColor?: string;
  alpha?: number;
  /** 1 adds light, 0 paints over what is below. */
  additive?: number;
  /** Share of life spent fading in. */
  fadeIn?: number;
}

interface LiveParticle {
  shape: number;
  x: number;
  y: number;
  vx: number;
  vy: number;
  gravity: number;
  drag: number;
  age: number;
  life: number;
  size: number;
  endSize: number;
  stretch: number;
  rot: number;
  spin: number;
  align: boolean;
  from: THREE.Color;
  to: THREE.Color;
  alpha: number;
  additive: number;
  fadeIn: number;
  seed: number;
}

/** Called every frame until it returns false. */
export type FxEmitter = (age: number, dt: number) => boolean;

const MAX_PARTICLES = 2600;

const VERTEX = /* glsl */ `
precision highp float;
in vec3 position;
in vec4 aBox;
in vec4 aColor;
in vec4 aMisc;
in float aRot;
uniform vec2 uStage;
out vec2 vUv;
out vec4 vColor;
flat out vec4 vMisc;
void main() {
  vUv = position.xy;
  vColor = aColor;
  vMisc = aMisc;
  vec2 p = position.xy * aBox.zw * 0.5;
  float c = cos(aRot);
  float s = sin(aRot);
  p = vec2(p.x * c - p.y * s, p.x * s + p.y * c) + aBox.xy;
  gl_Position = vec4(p.x / uStage.x * 2.0 - 1.0, 1.0 - p.y / uStage.y * 2.0, 0.0, 1.0);
}`;

const FRAGMENT = /* glsl */ `
precision highp float;
in vec2 vUv;
in vec4 vColor;
flat in vec4 vMisc;
out vec4 outColor;

float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float noise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y);
}
float fbm(vec2 p) {
  float v = 0.0;
  float a = 0.5;
  for (int i = 0; i < 4; i++) { v += a * noise(p); p = p * 2.03 + 11.7; a *= 0.5; }
  return v;
}

void main() {
  int shape = int(vMisc.x + 0.5);
  float additive = vMisc.y;
  float seed = vMisc.z;
  float t = vMisc.w;
  vec2 p = vUv;
  float r = length(p);
  float ang = atan(p.y, p.x);
  float m = 0.0;
  float hot = 0.0;

  if (shape == 0) {
    m = pow(max(0.0, 1.0 - r), 2.4);
    hot = pow(max(0.0, 1.0 - r * 2.0), 2.0);
  } else if (shape == 1) {
    float w = max(0.0, 1.0 - abs(p.y));
    float l = smoothstep(1.0, 0.1, abs(p.x));
    m = pow(w, 2.2) * l;
    hot = pow(w, 7.0) * l;
  } else if (shape == 2) {
    float edge = 0.84 + 0.05 * fbm(vec2(ang * 2.5 + seed, t * 4.0));
    float width = mix(0.2, 0.05, t);
    m = smoothstep(width, 0.0, abs(r - edge)) * step(r, 1.0);
    m += smoothstep(edge, edge * 0.45, r) * 0.0 + smoothstep(0.35, edge, r) * step(r, edge) * 0.24;
    hot = smoothstep(width * 0.35, 0.0, abs(r - edge));
  } else if (shape == 3) {
    float n = fbm(p * 1.9 + seed * 17.0 + vec2(0.0, t * 0.7));
    m = smoothstep(0.24, 0.72, n + (1.0 - r) * 0.55 - 0.18 - t * 0.2) * smoothstep(1.0, 0.45, r);
  } else if (shape == 4) {
    vec2 q = vec2(p.x * (1.25 + 0.55 * p.y), p.y);
    float n = fbm(vec2(p.x * 2.4 + seed * 9.0, p.y * 1.6 - t * 3.2));
    float d = 1.0 - length(q * vec2(1.15, 0.86)) + (n - 0.5) * 0.75;
    m = smoothstep(0.08, 0.5, d) * smoothstep(1.0, 0.7, r);
    hot = smoothstep(0.42, 0.95, d);
  } else if (shape == 5) {
    float w = 0.5 * (1.0 - p.x * p.x);
    float d = abs(p.y) - w;
    m = smoothstep(0.05, -0.02, d);
    hot = smoothstep(0.07, 0.0, abs(p.y)) * 0.35 * m;
  } else if (shape == 6) {
    float d = pow(abs(p.x), 0.5) + pow(abs(p.y), 0.5);
    m = smoothstep(1.0, 0.55, d) + pow(max(0.0, 1.0 - r), 4.0) * 0.6;
    hot = smoothstep(0.62, 0.2, d);
  } else if (shape == 7) {
    float a = seed * 6.283;
    float d = max(max(dot(p, vec2(cos(a), sin(a))), dot(p, vec2(cos(a + 2.3), sin(a + 2.3)))), dot(p, vec2(cos(a + 4.0), sin(a + 4.0))));
    m = smoothstep(0.5, 0.44, d);
    hot = smoothstep(0.5, 0.4, d) * step(0.3, d) * 0.3 + step(p.x * cos(a) + p.y, 0.0) * 0.2;
  } else if (shape == 8) {
    float n = noise(vec2(ang * 3.6 + seed * 20.0 + 4.0, seed)) * 0.6 + noise(vec2(ang * 9.0 + t, 3.0 + seed)) * 0.4;
    float seam = smoothstep(3.14159, 2.9, abs(ang));
    m = smoothstep(0.42, 0.85, n) * pow(max(0.0, 1.0 - r), 1.35) * seam;
    m += pow(max(0.0, 1.0 - r), 5.0) * 0.8;
  } else if (shape == 9) {
    float body = smoothstep(1.0, 0.95, r) * smoothstep(0.52 + 0.4 * abs(ang) / 1.9, 0.95, length(p + vec2(0.12, 0.0)));
    float sweep = smoothstep(1.7, 0.6, abs(ang));
    m = body * sweep;
    hot = m * smoothstep(0.84, 0.97, r);
  } else if (shape == 10) {
    float k = floor(t * 7.0) * 3.7 + seed * 40.0;
    float path = (noise(vec2(p.x * 3.4 + k, k)) - 0.5) * 1.15 + (noise(vec2(p.x * 12.0 + k, k * 2.0)) - 0.5) * 0.42;
    path *= 1.0 - p.x * p.x;
    float d = abs(p.y - path);
    m = 0.035 / (d + 0.035) * smoothstep(1.0, 0.86, abs(p.x)) * smoothstep(1.0, 0.6, abs(p.y));
    m = smoothstep(0.1, 1.0, m);
    hot = smoothstep(0.07, 0.0, d);
  } else if (shape == 11) {
    m = smoothstep(0.13, 0.0, abs(r - 0.82)) * 0.8 + smoothstep(0.9, 0.0, r) * 0.14;
    hot = smoothstep(0.24, 0.05, length(p - vec2(-0.34, -0.36)));
    m += hot;
  } else if (shape == 12) {
    float a = mod(ang + 0.5236, 1.0472) - 0.5236;
    vec2 q = r * vec2(cos(a), sin(a));
    m = smoothstep(0.09, 0.02, abs(q.y)) * step(q.x, 0.92);
    m += smoothstep(0.07, 0.01, abs(abs(q.y) - (q.x - 0.5) * 0.9)) * step(0.5, q.x) * step(q.x, 0.78);
    m = min(1.0, m) * smoothstep(1.0, 0.86, r);
    hot = m * 0.45;
  } else {
    float ring = smoothstep(0.022, 0.0, abs(r - 0.95)) + smoothstep(0.016, 0.0, abs(r - 0.8)) + smoothstep(0.016, 0.0, abs(r - 0.34));
    float ticks = step(0.83, r) * step(r, 0.91) * step(0.5, fract(ang * 3.8197 + 0.25));
    float a = mod(ang, 2.0944) - 1.0472;
    float tri = smoothstep(0.018, 0.0, abs(r * cos(a) - 0.4)) * step(r, 0.8);
    float b = mod(ang + 1.0472, 2.0944) - 1.0472;
    tri += smoothstep(0.018, 0.0, abs(r * cos(b) - 0.4)) * step(r, 0.8);
    m = min(1.0, ring + ticks * 0.65 + tri) + pow(max(0.0, 1.0 - r), 2.0) * 0.35;
    hot = ring * 0.35;
  }

  float alpha = clamp(m, 0.0, 1.0) * vColor.a;
  if (alpha < 0.003) discard;
  vec3 rgb = mix(vColor.rgb, vec3(1.0, 0.98, 0.92), clamp(hot, 0.0, 1.0) * 0.85);
  outColor = vec4(rgb * alpha, alpha * (1.0 - additive));
}`;

/**
 * One draw call of shader-drawn particles in stage pixels. Output is premultiplied, so a
 * particle can add light to the DOM below the canvas instead of only covering it.
 */
/**
 * Clear alpha for a see-through effects canvas. Glows add light without adding alpha, and Safari
 * drops every pixel whose alpha is exactly 0, so the canvas keeps one invisible step of it.
 */
export const FX_CLEAR_ALPHA = 1 / 255;

export class FxEngine {
  public readonly mesh: THREE.Mesh<THREE.InstancedBufferGeometry, THREE.RawShaderMaterial>;
  private readonly live: LiveParticle[] = [];
  private emitters: Array<{ age: number; run: FxEmitter }> = [];
  private readonly box = new Float32Array(MAX_PARTICLES * 4);
  private readonly color = new Float32Array(MAX_PARTICLES * 4);
  private readonly misc = new Float32Array(MAX_PARTICLES * 4);
  private readonly rot = new Float32Array(MAX_PARTICLES);
  private readonly buffers: THREE.InstancedBufferAttribute[];
  private readonly tint = new THREE.Color();

  constructor(
    public width = 1280,
    public height = 720,
  ) {
    const geometry = new THREE.InstancedBufferGeometry();
    geometry.setAttribute(
      'position',
      new THREE.BufferAttribute(new Float32Array([-1, -1, 0, 1, -1, 0, 1, 1, 0, -1, 1, 0]), 3),
    );
    geometry.setIndex([0, 1, 2, 0, 2, 3]);
    const instanced = (name: string, array: Float32Array, size: number) => {
      const attribute = new THREE.InstancedBufferAttribute(array, size);
      attribute.setUsage(THREE.DynamicDrawUsage);
      geometry.setAttribute(name, attribute);
      return attribute;
    };
    this.buffers = [
      instanced('aBox', this.box, 4),
      instanced('aColor', this.color, 4),
      instanced('aMisc', this.misc, 4),
      instanced('aRot', this.rot, 1),
    ];
    geometry.instanceCount = 0;
    const material = new THREE.RawShaderMaterial({
      glslVersion: THREE.GLSL3,
      vertexShader: VERTEX,
      fragmentShader: FRAGMENT,
      uniforms: { uStage: { value: new THREE.Vector2(width, height) } },
      transparent: true,
      depthTest: false,
      depthWrite: false,
      side: THREE.DoubleSide,
      blending: THREE.CustomBlending,
      blendEquation: THREE.AddEquation,
      blendSrc: THREE.OneFactor,
      blendDst: THREE.OneMinusSrcAlphaFactor,
      blendSrcAlpha: THREE.OneFactor,
      blendDstAlpha: THREE.OneMinusSrcAlphaFactor,
    });
    this.mesh = new THREE.Mesh(geometry, material);
    this.mesh.frustumCulled = false;
    this.mesh.renderOrder = 999;
  }

  resize(width: number, height: number): void {
    this.width = width;
    this.height = height;
    (this.mesh.material.uniforms.uStage.value as THREE.Vector2).set(width, height);
  }

  emit(p: FxParticle): void {
    if (this.live.length >= MAX_PARTICLES) return;
    const from = new THREE.Color().setStyle(p.color, THREE.LinearSRGBColorSpace);
    this.live.push({
      shape: FX_SHAPE[p.shape],
      x: p.x,
      y: p.y,
      vx: p.vx ?? 0,
      vy: p.vy ?? 0,
      gravity: p.gravity ?? 0,
      drag: p.drag ?? 0,
      age: -(p.delay ?? 0),
      life: p.life,
      size: p.size,
      endSize: p.endSize ?? p.size,
      stretch: p.stretch ?? 1,
      rot: p.rot ?? 0,
      spin: p.spin ?? 0,
      align: p.align ?? false,
      from,
      to: p.endColor ? new THREE.Color().setStyle(p.endColor, THREE.LinearSRGBColorSpace) : from,
      alpha: p.alpha ?? 1,
      additive: p.additive ?? 1,
      fadeIn: p.fadeIn ?? 0.08,
      seed: Math.random(),
    });
  }

  addEmitter(run: FxEmitter): void {
    this.emitters.push({ age: 0, run });
  }

  clear(): void {
    this.live.length = 0;
    this.emitters = [];
  }

  update(dt: number): void {
    const running = this.emitters;
    this.emitters = [];
    for (const emitter of running) {
      emitter.age += dt;
      if (emitter.run(emitter.age, dt)) this.emitters.push(emitter);
    }

    let kept = 0;
    let drawn = 0;
    for (const p of this.live) {
      p.age += dt;
      if (p.age >= p.life) continue;
      this.live[kept] = p;
      kept += 1;
      if (p.age < 0) continue;

      const keep = Math.max(0, 1 - p.drag * dt);
      p.vx *= keep;
      p.vy = p.vy * keep + p.gravity * dt;
      p.x += p.vx * dt;
      p.y += p.vy * dt;
      p.rot += p.spin * dt;

      const t = p.age / p.life;
      const grow = 1 - (1 - t) * (1 - t);
      const size = p.size + (p.endSize - p.size) * grow;
      const fade = Math.min(1, t / Math.max(0.001, p.fadeIn)) * Math.min(1, (1 - t) * 2.2);
      this.tint.copy(p.from).lerp(p.to, t);
      const i4 = drawn * 4;
      this.box[i4] = p.x;
      this.box[i4 + 1] = p.y;
      this.box[i4 + 2] = size;
      this.box[i4 + 3] = size * p.stretch;
      this.color[i4] = this.tint.r;
      this.color[i4 + 1] = this.tint.g;
      this.color[i4 + 2] = this.tint.b;
      this.color[i4 + 3] = p.alpha * fade;
      this.misc[i4] = p.shape;
      this.misc[i4 + 1] = p.additive;
      this.misc[i4 + 2] = p.seed;
      this.misc[i4 + 3] = t;
      this.rot[drawn] = p.align ? Math.atan2(p.vy, p.vx) : p.rot;
      drawn += 1;
    }
    this.live.length = kept;
    this.mesh.geometry.instanceCount = drawn;
    this.mesh.visible = drawn > 0;
    for (const buffer of this.buffers) {
      buffer.clearUpdateRanges();
      buffer.addUpdateRange(0, drawn * buffer.itemSize);
      buffer.needsUpdate = true;
    }
  }

  dispose(): void {
    this.clear();
    this.mesh.geometry.dispose();
    this.mesh.material.dispose();
  }
}
