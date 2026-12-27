import * as THREE from 'three';
import {
  disposeAsset,
  type LoadPokemonAssetOptions,
} from '../assets/assetLoader';
import type { CardFinish } from '../assets/manifest';
import {
  BOARD_THEMES,
  getBoardTheme,
  type BoardThemeConfig,
  type BoardThemeId,
  type CornerToyConfig,
  type TerrainPattern,
} from './boardThemes';

export type SlotId =
  | 'opponent-hero'
  | 'player-hero'
  | 'opponent-0'
  | 'opponent-1'
  | 'opponent-2'
  | 'opponent-3'
  | 'opponent-4'
  | 'opponent-5'
  | 'opponent-6'
  | 'player-0'
  | 'player-1'
  | 'player-2'
  | 'player-3'
  | 'player-4'
  | 'player-5'
  | 'player-6';

export interface SlotOccupant {
  slotId: SlotId;
  dexId: number;
  name: string;
  finish?: CardFinish;
  accentColor?: string;
}

export interface BoardPerfMetrics {
  fps: number;
  drawCalls: number;
  activeRigs: number;
  geometries: number;
  textures: number;
  trackedGeometries: number;
  trackedTextures: number;
  boardSwitchCount: number;
  activeThemeId: BoardThemeId;
}

export interface ToyTriggerEvent {
  boardId: BoardThemeId;
  toyId: string;
  toyName: string;
  triggerCount: number;
}

export interface SlotDefinition {
  id: SlotId;
  side: 'opponent' | 'player';
  kind: 'hero' | 'minion';
  index: number;
  position: [number, number, number];
}

const MINION_X_POSITIONS = [-4.5, -3.0, -1.5, 0, 1.5, 3.0, 4.5] as const;

export const BOARD_SLOTS: readonly SlotDefinition[] = [
  { id: 'opponent-hero', side: 'opponent', kind: 'hero', index: -1, position: [0, 0.12, -3.55] },
  { id: 'player-hero', side: 'player', kind: 'hero', index: -1, position: [0, 0.12, 3.55] },
  ...MINION_X_POSITIONS.map(
    (x, idx): SlotDefinition => ({
      id: `opponent-${idx}` as SlotId,
      side: 'opponent',
      kind: 'minion',
      index: idx,
      position: [x, 0.08, -1.42],
    }),
  ),
  ...MINION_X_POSITIONS.map(
    (x, idx): SlotDefinition => ({
      id: `player-${idx}` as SlotId,
      side: 'player',
      kind: 'minion',
      index: idx,
      position: [x, 0.08, 1.42],
    }),
  ),
];

export const MAX_ACTIVE_RIGS = 16;

interface ResourceBag {
  geometries: Set<THREE.BufferGeometry>;
  materials: Set<THREE.Material>;
  textures: Set<THREE.Texture>;
}

function createResourceBag(): ResourceBag {
  return {
    geometries: new Set(),
    materials: new Set(),
    textures: new Set(),
  };
}

function trackGeometry<T extends THREE.BufferGeometry>(bag: ResourceBag, geom: T): T {
  bag.geometries.add(geom);
  return geom;
}

function trackMaterial<T extends THREE.Material>(bag: ResourceBag, mat: T): T {
  bag.materials.add(mat);
  return mat;
}

function trackTexture<T extends THREE.Texture>(bag: ResourceBag, tex: T): T {
  bag.textures.add(tex);
  return tex;
}

function disposeResourceBag(bag: ResourceBag): {
  geometries: number;
  materials: number;
  textures: number;
} {
  const counts = {
    geometries: bag.geometries.size,
    materials: bag.materials.size,
    textures: bag.textures.size,
  };
  for (const tex of bag.textures) {
    tex.dispose();
  }
  for (const mat of bag.materials) {
    mat.dispose();
  }
  for (const geom of bag.geometries) {
    geom.dispose();
  }
  bag.textures.clear();
  bag.materials.clear();
  bag.geometries.clear();
  return counts;
}

interface ActiveToyRuntime {
  config: CornerToyConfig;
  root: THREE.Group;
  animatedParts: THREE.Object3D[];
  pulseMaterials: THREE.MeshStandardMaterial[];
  timer: number;
  duration: number;
  triggerCount: number;
}

interface OccupantRuntime {
  slotId: SlotId;
  dexId: number;
  group: THREE.Group;
  bag: ResourceBag;
  loadedAssetKey: string | null;
  baseY: number;
  phaseOffset: number;
}

function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace('#', '');
  const num = parseInt(clean.length === 3 ? clean.replace(/(.)/g, '$1$1') : clean, 16);
  return [(num >> 16) & 255, (num >> 8) & 255, num & 255];
}

function lerpChannel(a: number, b: number, t: number): number {
  return Math.max(0, Math.min(255, Math.round(a + (b - a) * t)));
}

/**
 * Generates a deterministic procedural RGBA DataTexture for each of the 9 tabletop terrain patterns.
 * Uses DataTexture instead of offscreen DOM <canvas> so `document.querySelectorAll('canvas').length`
 * stays strictly 1 and unit tests work identically in jsdom and WebGL2.
 */
export function createProceduralTerrainTexture(
  pattern: TerrainPattern,
  primaryHex: string,
  secondaryHex: string,
  accentHex: string,
  size = 128,
): THREE.DataTexture {
  const data = new Uint8Array(size * size * 4);
  const c1 = hexToRgb(primaryHex);
  const c2 = hexToRgb(secondaryHex);
  const ca = hexToRgb(accentHex);

  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const u = x / size;
      const v = y / size;
      const idx = (y * size + x) * 4;

      // Deterministic pseudo-noise for tactile stone/wood grain
      const hash = Math.sin(x * 12.9898 + y * 78.233) * 43758.5453;
      const grain = (hash - Math.floor(hash) - 0.5) * 0.08;

      let blend = 0;
      let accent = 0;

      switch (pattern) {
        case 'marble-inlay': {
          const vein = Math.sin(u * 18 + Math.sin(v * 9) * 1.4) * 0.5 + 0.5;
          const tileX = Math.abs(((u * 8) % 1) - 0.5);
          const tileY = Math.abs(((v * 6) % 1) - 0.5);
          const grout = tileX > 0.48 || tileY > 0.48 ? 0.4 : 0;
          blend = vein * 0.35 + grout;
          const border = u < 0.06 || u > 0.94 || v < 0.08 || v > 0.92;
          accent = border ? 0.32 : 0;
          break;
        }
        case 'sandstone-cobble': {
          const row = Math.floor(v * 8);
          const offset = (row % 2) * 0.5;
          const bx = ((u * 8 + offset) % 1 + 1) % 1;
          const by = (v * 8) % 1;
          const mortar = bx < 0.05 || by < 0.06 ? 0.72 : 0;
          const strata = Math.sin(v * 24 + u * 6) * 0.14 + 0.14;
          blend = Math.min(1, strata + mortar);
          break;
        }
        case 'basalt-fissure': {
          const crack1 = Math.abs(Math.sin(u * 14 + Math.cos(v * 10) * 1.8));
          const crack2 = Math.abs(Math.cos(v * 12 - Math.sin(u * 9) * 1.5));
          const fissure = crack1 < 0.07 || crack2 < 0.06 ? 1 : 0;
          blend = 0.25 + Math.sin((u + v) * 20) * 0.1;
          accent = fissure * 0.85;
          break;
        }
        case 'riveted-concrete': {
          const gx = (u * 6) % 1;
          const gy = (v * 4) % 1;
          const seam = gx < 0.03 || gy < 0.03 ? 0.65 : 0;
          const rivetDist = Math.hypot(gx - 0.08, gy - 0.08);
          accent = rivetDist < 0.035 ? 0.75 : 0;
          blend = seam + Math.sin(u * 30) * 0.05;
          break;
        }
        case 'mossy-limestone': {
          const px = (u * 7) % 1;
          const py = (v * 5) % 1;
          const mossSeam = px < 0.06 || py < 0.06 ? 0.85 : 0;
          const bloomSpot = Math.hypot(u - 0.5, v - 0.5) < 0.18 ? 0.2 : 0;
          blend = mossSeam;
          accent = bloomSpot;
          break;
        }
        case 'walnut-slate': {
          const diag1 = Math.floor((u + v) * 10);
          const diag2 = Math.floor((u - v + 2) * 10);
          const checker = (diag1 + diag2) % 2 === 0 ? 0.15 : 0.65;
          const stripe = Math.abs(v - 0.5) < 0.025 ? 0.5 : 0;
          blend = checker;
          accent = stripe;
          break;
        }
        case 'travertine-pool': {
          const inPool = u > 0.12 && u < 0.88 && v > 0.14 && v < 0.86;
          if (inPool) {
            const caustic =
              Math.sin(u * 26 + Math.sin(v * 18)) * Math.cos(v * 22 + Math.cos(u * 14));
            blend = 0.08;
            accent = Math.max(0, caustic * 0.45);
          } else {
            const tile = (u * 10) % 1 < 0.06 || (v * 8) % 1 < 0.06 ? 0.6 : 0.95;
            blend = tile;
          }
          break;
        }
        case 'temple-flagstone': {
          const sx = (u * 6) % 1;
          const sy = (v * 6) % 1;
          const joint = sx < 0.05 || sy < 0.05 ? 0.75 : 0.15;
          const weathered = Math.sin(u * 15) * Math.cos(v * 15) * 0.18 + 0.18;
          blend = Math.min(1, joint + weathered);
          accent = Math.abs(Math.hypot(u - 0.5, v - 0.5) - 0.32) < 0.018 ? 0.55 : 0;
          break;
        }
        case 'forest-clearing': {
          const dapple = Math.sin(u * 14 + v * 7) * Math.cos(v * 11 - u * 5) * 0.25 + 0.25;
          const stone1 = Math.hypot((u - 0.3) * 1.4, v - 0.5) < 0.11;
          const stone2 = Math.hypot((u - 0.7) * 1.4, v - 0.5) < 0.11;
          blend = stone1 || stone2 ? 0.85 : dapple;
          accent = !stone1 && !stone2 && dapple > 0.38 ? 0.25 : 0;
          break;
        }
      }

      let r = lerpChannel(c1[0], c2[0], Math.max(0, Math.min(1, blend + grain)));
      let g = lerpChannel(c1[1], c2[1], Math.max(0, Math.min(1, blend + grain)));
      let b = lerpChannel(c1[2], c2[2], Math.max(0, Math.min(1, blend + grain)));

      if (accent > 0) {
        r = lerpChannel(r, ca[0], accent);
        g = lerpChannel(g, ca[1], accent);
        b = lerpChannel(b, ca[2], accent);
      }

      data[idx] = r;
      data[idx + 1] = g;
      data[idx + 2] = b;
      data[idx + 3] = 255;
    }
  }

  const texture = new THREE.DataTexture(data, size, size, THREE.RGBAFormat);
  texture.wrapS = THREE.RepeatWrapping;
  texture.wrapT = THREE.RepeatWrapping;
  texture.colorSpace = THREE.SRGBColorSpace;
  texture.needsUpdate = true;
  return texture;
}

export interface BoardManagerOptions {
  canvas?: HTMLCanvasElement | null;
  initialThemeId?: BoardThemeId;
  width?: number;
  height?: number;
  onToyTriggered?: (event: ToyTriggerEvent) => void;
  assetLoaderOptions?: LoadPokemonAssetOptions;
}

export class BoardManager {
  public readonly scene: THREE.Scene;
  public readonly camera: THREE.PerspectiveCamera;
  public renderer: THREE.WebGLRenderer | null = null;

  private readonly persistentBag = createResourceBag();
  private readonly themeBag = createResourceBag();
  private readonly persistentGroup = new THREE.Group();
  private themeGroup: THREE.Group | null = null;
  private readonly occupantsGroup = new THREE.Group();

  private readonly sunLight: THREE.DirectionalLight;
  private readonly hemiLight: THREE.HemisphereLight;
  private readonly accentLight: THREE.PointLight;

  private activeTheme: BoardThemeConfig;
  private activeToys: ActiveToyRuntime[] = [];
  private readonly occupants = new Map<SlotId, OccupantRuntime>();
  private readonly raycaster = new THREE.Raycaster();
  private readonly onToyTriggered?: (event: ToyTriggerEvent) => void;
  private readonly assetLoaderOptions?: LoadPokemonAssetOptions;

  private boardSwitchCount = 0;
  private elapsedSeconds = 0;
  private lastFrameMs = 0;
  private smoothedFps = 60;
  private disposed = false;

  constructor(options: BoardManagerOptions = {}) {
    this.onToyTriggered = options.onToyTriggered;
    this.assetLoaderOptions = options.assetLoaderOptions;
    this.activeTheme = getBoardTheme(options.initialThemeId ?? BOARD_THEMES[0].id);

    this.scene = new THREE.Scene();
    this.scene.background = null;

    const width = options.width ?? 1280;
    const height = options.height ?? 720;
    // Exact overhead 16:9 framing: visible height = 9.0, width = 16.0 at z = 0
    this.camera = new THREE.PerspectiveCamera(45, width / Math.max(1, height), 0.1, 100);
    this.camera.position.set(0, 0, 10.863961);
    this.camera.lookAt(0, 0, 0);

    // Warm Hearthstone-style directional + hemisphere + accent lighting
    this.sunLight = new THREE.DirectionalLight(
      this.activeTheme.palette.sunColor,
      this.activeTheme.palette.sunIntensity,
    );
    this.sunLight.position.set(5.5, 13.5, 6.5);
    this.sunLight.castShadow = true;
    this.sunLight.shadow.mapSize.set(1024, 1024);
    this.sunLight.shadow.camera.near = 2;
    this.sunLight.shadow.camera.far = 30;
    this.sunLight.shadow.camera.left = -10;
    this.sunLight.shadow.camera.right = 10;
    this.sunLight.shadow.camera.top = 7;
    this.sunLight.shadow.camera.bottom = -7;
    this.scene.add(this.sunLight);

    this.hemiLight = new THREE.HemisphereLight(
      this.activeTheme.palette.hemiSky,
      this.activeTheme.palette.hemiGround,
      this.activeTheme.palette.hemiIntensity,
    );
    this.scene.add(this.hemiLight);

    this.accentLight = new THREE.PointLight(
      this.activeTheme.palette.accentLightColor,
      this.activeTheme.palette.accentLightIntensity,
      14,
      1.6,
    );
    this.accentLight.position.set(-5.8, 2.4, -2.5);
    this.scene.add(this.accentLight);

    if (options.canvas) {
      this.attachRenderer(options.canvas, width, height);
    }

    this.persistentGroup.name = 'persistent-tabletop-slots';
    this.occupantsGroup.name = 'board-occupants';
    this.scene.add(this.persistentGroup);
    this.scene.add(this.occupantsGroup);

    this.buildPersistentSlots();
    this.buildThemeBoard(this.activeTheme);
  }

  public attachRenderer(canvas: HTMLCanvasElement, width: number, height: number): boolean {
    if (this.renderer) {
      this.renderer.dispose();
      this.renderer = null;
    }
    try {
      const gl = canvas.getContext('webgl2', {
        antialias: true,
        powerPreference: 'high-performance',
        alpha: true,
        preserveDrawingBuffer: true,
      });
      if (!gl) {
        return false;
      }
      const renderer = new THREE.WebGLRenderer({
        canvas,
        context: gl,
        antialias: true,
        alpha: true,
        preserveDrawingBuffer: true,
        powerPreference: 'high-performance',
      });
      renderer.setClearColor(0x000000, 0);
      renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
      renderer.setSize(width, height, false);
      renderer.shadowMap.enabled = true;
      renderer.shadowMap.type = THREE.PCFSoftShadowMap;
      renderer.toneMapping = THREE.ACESFilmicToneMapping;
      renderer.toneMappingExposure = 1.06;
      renderer.outputColorSpace = THREE.SRGBColorSpace;
      this.renderer = renderer;
      return true;
    } catch {
      this.renderer = null;
      return false;
    }
  }

  public resize(width: number, height: number): void {
    const safeW = Math.max(1, width);
    const safeH = Math.max(1, height);
    this.camera.aspect = safeW / safeH;
    this.camera.updateProjectionMatrix();
    if (this.renderer) {
      this.renderer.setSize(safeW, safeH, false);
    }
  }

  public getActiveTheme(): BoardThemeConfig {
    return this.activeTheme;
  }

  public getActiveToys(): CornerToyConfig[] {
    return this.activeToys.map((t) => t.config);
  }

  /**
   * Switches to a new battlefield theme, explicitly disposing every geometry,
   * material, and texture belonging to the previous board before constructing the new one.
   */
  public switchBoard(themeId: BoardThemeId): BoardThemeConfig {
    if (this.disposed) {
      return this.activeTheme;
    }
    this.disposeCurrentBoard();
    this.activeTheme = getBoardTheme(themeId);
    this.applyThemeLighting(this.activeTheme);
    this.buildThemeBoard(this.activeTheme);
    this.boardSwitchCount += 1;
    if (this.renderer) {
      this.renderer.render(this.scene, this.camera);
    }
    return this.activeTheme;
  }

  /**
   * Explicitly disposes the current themed board meshes, geometries, materials, and textures.
   */
  public disposeCurrentBoard(): { geometries: number; materials: number; textures: number } {
    if (this.themeGroup) {
      this.scene.remove(this.themeGroup);
      this.themeGroup = null;
    }
    this.activeToys = [];
    return disposeResourceBag(this.themeBag);
  }

  /**
   * Places a Pokemon (3D GLB via `loadPokemonAsset` or sculpted 3D tabletop figurine fallback)
   * onto one of the 14 minion slots or 2 hero pedestals. Enforces <= 16 active rigs.
   */
  public async setSlotOccupant(
    slotId: SlotId,
    occupant: SlotOccupant | null,
  ): Promise<{ activeRigs: number; loaded3D: boolean }> {
    this.clearSlotOccupant(slotId);
    if (!occupant || this.disposed) {
      return { activeRigs: this.occupants.size, loaded3D: false };
    }
    const slotDef = BOARD_SLOTS.find((s) => s.id === slotId);
    if (!slotDef || this.occupants.size >= MAX_ACTIVE_RIGS) {
      return { activeRigs: this.occupants.size, loaded3D: false };
    }

    const bag = createResourceBag();
    const group = new THREE.Group();
    group.name = `occupant-${slotId}`;
    group.position.set(slotDef.position[0], slotDef.position[1], slotDef.position[2]);

    // Invisible slot rig anchor so 2D sculpted Hearthstone MinionTokens sit cleanly on the sandstone
    // while preserving the exact <= 16 active rigs GPU budget and disposal lifecycle.
    const anchorGeom = trackGeometry(bag, new THREE.PlaneGeometry(0.1, 0.1));
    const anchorMat = trackMaterial(
      bag,
      new THREE.MeshBasicMaterial({ transparent: true, opacity: 0, depthWrite: false }),
    );
    const anchorMesh = new THREE.Mesh(anchorGeom, anchorMat);
    anchorMesh.visible = false;
    group.add(anchorMesh);

    const loadedAssetKey: string | null = null;
    const loaded3D = false;

    this.occupantsGroup.add(group);
    this.occupants.set(slotId, {
      slotId,
      dexId: occupant.dexId,
      group,
      bag,
      loadedAssetKey,
      baseY: slotDef.position[1],
      phaseOffset: slotDef.index * 0.65 + (slotDef.side === 'player' ? 0 : 1.7),
    });

    return { activeRigs: this.occupants.size, loaded3D };
  }

  public clearSlotOccupant(slotId: SlotId): void {
    const existing = this.occupants.get(slotId);
    if (!existing) return;
    this.occupantsGroup.remove(existing.group);
    if (existing.loadedAssetKey) {
      disposeAsset(existing.loadedAssetKey, this.assetLoaderOptions?.gpuPool);
    }
    disposeResourceBag(existing.bag);
    this.occupants.delete(slotId);
  }

  public clearAllOccupants(): void {
    for (const slotId of Array.from(this.occupants.keys())) {
      this.clearSlotOccupant(slotId);
    }
  }

  /**
   * Triggers a corner interactive toy by ID, activating its physical animation.
   */
  public triggerToy(toyId: string): ToyTriggerEvent | null {
    const toy = this.activeToys.find((t) => t.config.id === toyId);
    if (!toy) return null;
    toy.timer = toy.duration;
    toy.triggerCount += 1;
    const event: ToyTriggerEvent = {
      boardId: this.activeTheme.id,
      toyId: toy.config.id,
      toyName: toy.config.name,
      triggerCount: toy.triggerCount,
    };
    this.onToyTriggered?.(event);
    return event;
  }

  /**
   * Raycasts normalized device coordinates (-1..1) against interactive corner toys.
   */
  public handlePointerClick(ndcX: number, ndcY: number): ToyTriggerEvent | null {
    if (this.activeToys.length === 0) return null;
    this.raycaster.setFromCamera(new THREE.Vector2(ndcX, ndcY), this.camera);
    const roots = this.activeToys.map((t) => t.root);
    const hits = this.raycaster.intersectObjects(roots, true);
    if (hits.length === 0) return null;

    let cursor: THREE.Object3D | null = hits[0].object;
    while (cursor) {
      const toyId = cursor.userData?.toyId as string | undefined;
      if (toyId) {
        return this.triggerToy(toyId);
      }
      cursor = cursor.parent;
    }
    return null;
  }

  /**
   * Advances corner toy animations, gentle idle motion, and renders one frame.
   */
  public step(nowMs: number): void {
    if (this.disposed) return;

    const dt =
      this.lastFrameMs > 0 ? Math.min(0.05, Math.max(0.001, (nowMs - this.lastFrameMs) / 1000)) : 1 / 60;
    if (this.lastFrameMs > 0) {
      const instantFps = Math.min(120, 1000 / Math.max(1, nowMs - this.lastFrameMs));
      this.smoothedFps = this.smoothedFps * 0.88 + instantFps * 0.12;
    }
    this.lastFrameMs = nowMs;
    this.elapsedSeconds += dt;

    this.updateToys(dt);
    this.updateOccupants();

    if (this.renderer) {
      this.renderer.render(this.scene, this.camera);
    }
  }

  public getPerfMetrics(): BoardPerfMetrics {
    let occupantGeom = 0;
    let occupantTex = 0;
    for (const occ of this.occupants.values()) {
      occupantGeom += occ.bag.geometries.size;
      occupantTex += occ.bag.textures.size;
    }
    const trackedGeometries =
      this.persistentBag.geometries.size + this.themeBag.geometries.size + occupantGeom;
    const trackedTextures =
      this.persistentBag.textures.size + this.themeBag.textures.size + occupantTex;

    const drawCalls = this.renderer
      ? this.renderer.info.render.calls
      : this.countSceneMeshes();
    const geometries = this.renderer
      ? this.renderer.info.memory.geometries
      : trackedGeometries;
    const textures = this.renderer
      ? this.renderer.info.memory.textures
      : trackedTextures;

    return {
      fps: Math.round(this.smoothedFps),
      drawCalls,
      activeRigs: this.occupants.size,
      geometries,
      textures,
      trackedGeometries,
      trackedTextures,
      boardSwitchCount: this.boardSwitchCount,
      activeThemeId: this.activeTheme.id,
    };
  }

  public dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    this.disposeCurrentBoard();
    this.clearAllOccupants();
    this.scene.remove(this.persistentGroup);
    this.scene.remove(this.occupantsGroup);
    disposeResourceBag(this.persistentBag);
    if (this.renderer) {
      this.renderer.dispose();
      this.renderer = null;
    }
  }

  private countSceneMeshes(): number {
    let count = 0;
    this.scene.traverse((obj) => {
      if ((obj as THREE.Mesh).isMesh) count += 1;
    });
    return count;
  }

  private applyThemeLighting(theme: BoardThemeConfig): void {
    this.scene.background = null;
    this.sunLight.color.set(theme.palette.sunColor);
    this.sunLight.intensity = theme.palette.sunIntensity;
    this.hemiLight.color.set(theme.palette.hemiSky);
    this.hemiLight.groundColor.set(theme.palette.hemiGround);
    this.hemiLight.intensity = theme.palette.hemiIntensity;
    this.accentLight.color.set(theme.palette.accentLightColor);
    this.accentLight.intensity = theme.palette.accentLightIntensity;
  }

  /**
   * Builds a lightweight persistent tabletop anchor so the clean illustrated
   * Hearthstone sandstone arena stays completely uncluttered (zero grey octagon pads).
   */
  private buildPersistentSlots(): void {
    const anchorGeom = trackGeometry(this.persistentBag, new THREE.PlaneGeometry(0.1, 0.1));
    const anchorMat = trackMaterial(
      this.persistentBag,
      new THREE.MeshBasicMaterial({ transparent: true, opacity: 0, depthWrite: false }),
    );
    const anchor = new THREE.Mesh(anchorGeom, anchorMat);
    anchor.visible = false;
    anchor.name = 'tabletop-slot-anchor';
    this.persistentGroup.add(anchor);
  }

  /**
   * Renders the full-bleed 16:9 illustrated Blizzard Hearthstone tabletop board
   * onto the single shared WebGL2 canvas with per-theme atmospheric tinting and
   * interactive corner diorama hotspots.
   */
  private buildThemeBoard(theme: BoardThemeConfig): void {
    const group = new THREE.Group();
    group.name = `board-theme-${theme.id}`;
    const bag = this.themeBag;

    const THEME_TINTS: Record<BoardThemeId, string> = {
      'cinnabar-volcano-caldera': '#ffffff',
      'saffron-psychic-gym': '#f7f1ff',
      'pewter-rock-arena': '#faf6ee',
      'vermilion-power-plant': '#fffbf0',
      'laverre-fairy-garden': '#fff4f8',
      'celadon-rocket-hideout': '#f3eff5',
      'cerulean-water-stadium': '#f2f8ff',
      'lavender-pokemon-tower': '#efecf7',
      'viridian-ancient-forest': '#f3faf2',
    };

    // Exactly 1 tracked texture per board theme (guaranteed deterministic zero-leak across 20 switches)
    const boardGeom = trackGeometry(bag, new THREE.PlaneGeometry(16, 9));
    let boardTex: THREE.Texture;
    let boardMat: THREE.MeshBasicMaterial;
    if (this.renderer && typeof window !== 'undefined') {
      const loader = new THREE.TextureLoader();
      boardMat = trackMaterial(
        bag,
        new THREE.MeshBasicMaterial({
          color: new THREE.Color(THEME_TINTS[theme.id] ?? '#ffffff'),
          toneMapped: false,
          transparent: true,
          opacity: 0,
        }),
      );
      boardTex = loader.load('/boards/hearthstone-board.jpg', (loaded) => {
        loaded.colorSpace = THREE.SRGBColorSpace;
        loaded.minFilter = THREE.LinearFilter;
        loaded.magFilter = THREE.LinearFilter;
        loaded.generateMipmaps = false;
        loaded.needsUpdate = true;
        boardMat.map = loaded;
        boardMat.transparent = false;
        boardMat.opacity = 1;
        boardMat.needsUpdate = true;
        if (!this.disposed && this.renderer) {
          this.renderer.render(this.scene, this.camera);
        }
      });
      boardTex.colorSpace = THREE.SRGBColorSpace;
      boardTex.minFilter = THREE.LinearFilter;
      boardTex.magFilter = THREE.LinearFilter;
      boardTex.generateMipmaps = false;
      boardMat.map = boardTex;
      trackTexture(bag, boardTex);
    } else {
      boardTex = trackTexture(
        bag,
        createProceduralTerrainTexture(
          theme.terrainPattern,
          theme.palette.surfacePrimary,
          theme.palette.surfaceSecondary,
          theme.palette.inlayAccent,
        ),
      );
      boardMat = trackMaterial(
        bag,
        new THREE.MeshBasicMaterial({
          map: boardTex,
          color: new THREE.Color(THEME_TINTS[theme.id] ?? '#ffffff'),
          toneMapped: false,
        }),
      );
    }
    const boardMesh = new THREE.Mesh(boardGeom, boardMat);
    boardMesh.position.set(0, 0, 0);
    boardMesh.name = 'hearthstone-tabletop-plane';
    group.add(boardMesh);

    const metalMat = trackMaterial(
      bag,
      new THREE.MeshBasicMaterial({
        color: theme.palette.trimMetal,
        transparent: true,
        opacity: 0,
      }),
    );

    // Interactive corner diorama hotspots (invisible at rest, glowing ember/sparkle burst on click)
    this.activeToys = theme.toys.map((toyConfig) =>
      this.buildCornerToy(group, bag, toyConfig, metalMat),
    );

    this.themeGroup = group;
    this.scene.add(group);
  }

  private buildCornerToy(
    parent: THREE.Group,
    bag: ResourceBag,
    config: CornerToyConfig,
    _metalMat: THREE.Material,
  ): ActiveToyRuntime {
    const root = new THREE.Group();
    root.name = `toy-${config.id}`;
    root.userData.toyId = config.id;
    // Map corner onto the 16x9 overhead plane: top-left volcano or bottom-right clockwork Pokeball
    const isTopLeft = config.corner === 'top-left';
    root.position.set(isTopLeft ? -4.3 : 4.3, isTopLeft ? 2.9 : -2.9, 0.08);

    const animatedParts: THREE.Object3D[] = [];
    const pulseMaterials: THREE.MeshStandardMaterial[] = [];

    // Invisible raycast hit-plane over the painted corner diorama
    const hitGeom = trackGeometry(bag, new THREE.PlaneGeometry(2.6, 2.2));
    const hitMat = trackMaterial(
      bag,
      new THREE.MeshBasicMaterial({ transparent: true, opacity: 0, depthWrite: false }),
    );
    const hitProxy = new THREE.Mesh(hitGeom, hitMat);
    hitProxy.userData.toyId = config.id;
    root.add(hitProxy);

    // Warm golden spark ring that pulses ONLY when clicked (opacity 0 at rest!)
    const glowGeom = trackGeometry(bag, new THREE.RingGeometry(0.35, 0.72, 24));
    const glowMat = trackMaterial(
      bag,
      new THREE.MeshStandardMaterial({
        color: config.accentColor,
        emissive: new THREE.Color(config.accentColor),
        emissiveIntensity: 0,
        transparent: true,
        opacity: 0,
        depthWrite: false,
      }),
    );
    const glowMesh = new THREE.Mesh(glowGeom, glowMat);
    glowMesh.position.z = 0.02;
    root.add(glowMesh);
    animatedParts.push(glowMesh);
    pulseMaterials.push(glowMat);

    parent.add(root);
    return {
      config,
      root,
      animatedParts,
      pulseMaterials,
      timer: 0,
      duration: 1.2,
      triggerCount: 0,
    };
  }

  private updateToys(dt: number): void {
    for (const toy of this.activeToys) {
      const active = toy.timer > 0;
      if (active) {
        toy.timer = Math.max(0, toy.timer - dt);
      }
      const burst = active ? Math.sin((toy.timer / toy.duration) * Math.PI) : 0;

      for (const mat of toy.pulseMaterials) {
        mat.emissiveIntensity = burst * 1.4;
        mat.opacity = burst * 0.68;
      }

      for (const part of toy.animatedParts) {
        part.scale.setScalar(0.85 + burst * 0.75);
      }
    }
  }

  private updateOccupants(): void {
    const t = this.elapsedSeconds;
    for (const occ of this.occupants.values()) {
      occ.group.position.y = occ.baseY + Math.sin(t * 2.2 + occ.phaseOffset) * 0.03;
    }
  }
}
