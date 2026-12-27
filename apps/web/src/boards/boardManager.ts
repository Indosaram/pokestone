import * as THREE from 'three';
import {
  disposeAsset,
  loadPokemonAsset,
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
    this.scene.background = new THREE.Color(this.activeTheme.palette.backdrop);

    const width = options.width ?? 1280;
    const height = options.height ?? 720;
    this.camera = new THREE.PerspectiveCamera(38, width / Math.max(1, height), 0.1, 100);
    this.camera.position.set(0, 12.6, 6.1);
    this.camera.lookAt(0, 0, 0.08);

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
        alpha: false,
      });
      if (!gl) {
        return false;
      }
      const renderer = new THREE.WebGLRenderer({
        canvas,
        context: gl,
        antialias: true,
        powerPreference: 'high-performance',
      });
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

    const isHero = slotDef.kind === 'hero';
    const isGolden = occupant.finish === 'golden';
    const ringColor = isGolden
      ? '#e6b84c'
      : occupant.accentColor ?? (slotDef.side === 'player' ? '#c89b46' : '#a85a48');

    // Tactile brass/stone token base shared for every occupant
    const baseRadius = isHero ? 0.62 : 0.44;
    const baseGeom = trackGeometry(
      bag,
      new THREE.CylinderGeometry(baseRadius, baseRadius * 1.08, 0.14, 18),
    );
    const baseMat = trackMaterial(
      bag,
      new THREE.MeshStandardMaterial({
        color: ringColor,
        roughness: isGolden ? 0.25 : 0.42,
        metalness: isGolden ? 0.85 : 0.55,
      }),
    );
    const baseMesh = new THREE.Mesh(baseGeom, baseMat);
    baseMesh.position.y = 0.07;
    baseMesh.castShadow = true;
    baseMesh.receiveShadow = true;
    group.add(baseMesh);

    let loadedAssetKey: string | null = null;
    let loaded3D = false;

    try {
      const asset = await loadPokemonAsset(occupant.dexId, {
        finish: occupant.finish ?? 'normal',
        activeMatch: true,
        ...this.assetLoaderOptions,
      });

      if (this.disposed) {
        if (asset.kind === '3d') {
          disposeAsset(asset.key, this.assetLoaderOptions?.gpuPool);
        }
        disposeResourceBag(bag);
        return { activeRigs: this.occupants.size, loaded3D: false };
      }

      if (asset.kind === '3d' && asset.model) {
        const clone = asset.model.clone(true);
        const box = new THREE.Box3().setFromObject(clone);
        const size = new THREE.Vector3();
        box.getSize(size);
        const maxDim = Math.max(size.x, size.y, size.z, 0.01);
        const targetHeight = isHero ? 1.1 : 0.78;
        const scale = targetHeight / maxDim;
        clone.scale.setScalar(scale);
        clone.position.y = 0.16;
        clone.rotation.y = slotDef.side === 'opponent' ? 0 : Math.PI;
        group.add(clone);
        loadedAssetKey = asset.key;
        loaded3D = true;
      }
    } catch {
      // Fall through cleanly to sculpted figurine token
    }

    if (!loaded3D) {
      // Sculpted carved-stone & brass Pokeball figurine token (tactile Hearthstone pawn)
      const figGeom = trackGeometry(
        bag,
        new THREE.SphereGeometry(isHero ? 0.36 : 0.26, 16, 12),
      );
      const figMat = trackMaterial(
        bag,
        new THREE.MeshStandardMaterial({
          color: isGolden ? '#f2c95c' : slotDef.side === 'player' ? '#d45a44' : '#5b6c8c',
          roughness: isGolden ? 0.22 : 0.45,
          metalness: isGolden ? 0.75 : 0.2,
        }),
      );
      const figMesh = new THREE.Mesh(figGeom, figMat);
      figMesh.position.y = isHero ? 0.48 : 0.36;
      figMesh.castShadow = true;
      group.add(figMesh);
    }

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
    this.scene.background = new THREE.Color(theme.palette.backdrop);
    this.sunLight.color.set(theme.palette.sunColor);
    this.sunLight.intensity = theme.palette.sunIntensity;
    this.hemiLight.color.set(theme.palette.hemiSky);
    this.hemiLight.groundColor.set(theme.palette.hemiGround);
    this.hemiLight.intensity = theme.palette.hemiIntensity;
    this.accentLight.color.set(theme.palette.accentLightColor);
    this.accentLight.intensity = theme.palette.accentLightIntensity;
  }

  /**
   * Builds the persistent Hearthstone-anatomy 14 minion slot rings + 2 hero pedestals
   * using InstancedMesh so all 14 minion pads & rims cost only 2 draw calls total.
   */
  private buildPersistentSlots(): void {
    const slotGeom = trackGeometry(this.persistentBag, new THREE.CylinderGeometry(0.56, 0.62, 0.08, 8));
    const slotRimGeom = trackGeometry(this.persistentBag, new THREE.TorusGeometry(0.57, 0.032, 6, 8));
    const heroGeom = trackGeometry(this.persistentBag, new THREE.CylinderGeometry(0.95, 1.08, 0.16, 24));
    const heroRimGeom = trackGeometry(this.persistentBag, new THREE.TorusGeometry(0.98, 0.055, 8, 24));

    const stoneMat = trackMaterial(
      this.persistentBag,
      new THREE.MeshStandardMaterial({
        color: '#b8aa96',
        roughness: 0.78,
        metalness: 0.08,
      }),
    );
    const brassMat = trackMaterial(
      this.persistentBag,
      new THREE.MeshStandardMaterial({
        color: '#c29848',
        roughness: 0.36,
        metalness: 0.72,
      }),
    );

    const minionSlots = BOARD_SLOTS.filter((s) => s.kind === 'minion');
    const heroSlots = BOARD_SLOTS.filter((s) => s.kind === 'hero');

    const padInstanced = new THREE.InstancedMesh(slotGeom, stoneMat, minionSlots.length);
    padInstanced.receiveShadow = true;
    padInstanced.name = 'minion-slot-pads';

    const rimInstanced = new THREE.InstancedMesh(slotRimGeom, brassMat, minionSlots.length);
    rimInstanced.name = 'minion-slot-rims';

    const dummy = new THREE.Object3D();
    minionSlots.forEach((slot, i) => {
      dummy.position.set(slot.position[0], 0.04, slot.position[2]);
      dummy.rotation.set(0, 0, 0);
      dummy.updateMatrix();
      padInstanced.setMatrixAt(i, dummy.matrix);

      dummy.position.set(slot.position[0], 0.085, slot.position[2]);
      dummy.rotation.set(Math.PI / 2, 0, 0);
      dummy.updateMatrix();
      rimInstanced.setMatrixAt(i, dummy.matrix);
    });
    padInstanced.instanceMatrix.needsUpdate = true;
    rimInstanced.instanceMatrix.needsUpdate = true;
    this.persistentGroup.add(padInstanced, rimInstanced);

    for (const slot of heroSlots) {
      const pad = new THREE.Mesh(heroGeom, stoneMat);
      pad.position.set(slot.position[0], 0.08, slot.position[2]);
      pad.receiveShadow = true;
      pad.castShadow = true;
      pad.name = `slot-pad-${slot.id}`;
      this.persistentGroup.add(pad);

      const rim = new THREE.Mesh(heroRimGeom, brassMat);
      rim.rotation.x = Math.PI / 2;
      rim.position.set(slot.position[0], 0.16, slot.position[2]);
      rim.name = `slot-rim-${slot.id}`;
      this.persistentGroup.add(rim);
    }
  }

  /**
   * Builds the active board's sculpted stone/wood/brass tabletop, terrain texture,
   * center Pokeball brass inlay, decorative side props, and 2 clickable corner toys.
   */
  private buildThemeBoard(theme: BoardThemeConfig): void {
    const group = new THREE.Group();
    group.name = `board-theme-${theme.id}`;
    const bag = this.themeBag;

    // 1. Procedural terrain texture on main 16:9 recessed stone arena
    const terrainTex = trackTexture(
      bag,
      createProceduralTerrainTexture(
        theme.terrainPattern,
        theme.palette.surfacePrimary,
        theme.palette.surfaceSecondary,
        theme.palette.inlayAccent,
      ),
    );

    const arenaGeom = trackGeometry(bag, new THREE.BoxGeometry(15.2, 0.32, 8.6));
    const arenaMat = trackMaterial(
      bag,
      new THREE.MeshStandardMaterial({
        map: terrainTex,
        roughness: 0.74,
        metalness: 0.08,
      }),
    );
    const arenaMesh = new THREE.Mesh(arenaGeom, arenaMat);
    arenaMesh.position.set(0, -0.16, 0);
    arenaMesh.receiveShadow = true;
    group.add(arenaMesh);

    // 2. Carved wooden outer tabletop rails (top, bottom, left, right)
    const woodMat = trackMaterial(
      bag,
      new THREE.MeshStandardMaterial({
        color: theme.palette.frameWood,
        roughness: 0.62,
        metalness: 0.08,
      }),
    );
    const metalMat = trackMaterial(
      bag,
      new THREE.MeshStandardMaterial({
        color: theme.palette.trimMetal,
        roughness: 0.34,
        metalness: 0.76,
      }),
    );
    const inlayMat = trackMaterial(
      bag,
      new THREE.MeshStandardMaterial({
        color: theme.palette.inlayAccent,
        roughness: 0.48,
        metalness: 0.35,
      }),
    );

    const horizRailGeom = trackGeometry(bag, new THREE.BoxGeometry(16.4, 0.52, 0.56));
    const vertRailGeom = trackGeometry(bag, new THREE.BoxGeometry(0.56, 0.52, 8.6));

    const topRail = new THREE.Mesh(horizRailGeom, woodMat);
    topRail.position.set(0, 0.08, -4.58);
    topRail.castShadow = true;
    topRail.receiveShadow = true;
    group.add(topRail);

    const bottomRail = new THREE.Mesh(horizRailGeom, woodMat);
    bottomRail.position.set(0, 0.08, 4.58);
    bottomRail.castShadow = true;
    bottomRail.receiveShadow = true;
    group.add(bottomRail);

    const leftRail = new THREE.Mesh(vertRailGeom, woodMat);
    leftRail.position.set(-7.92, 0.08, 0);
    leftRail.castShadow = true;
    leftRail.receiveShadow = true;
    group.add(leftRail);

    const rightRail = new THREE.Mesh(vertRailGeom, woodMat);
    rightRail.position.set(7.92, 0.08, 0);
    rightRail.castShadow = true;
    rightRail.receiveShadow = true;
    group.add(rightRail);

    // 4 hammered brass corner brackets
    const cornerBracketGeom = trackGeometry(bag, new THREE.BoxGeometry(0.86, 0.58, 0.86));
    const bracketCoords: [number, number][] = [
      [-7.86, -4.52],
      [7.86, -4.52],
      [-7.86, 4.52],
      [7.86, 4.52],
    ];
    for (const [bx, bz] of bracketCoords) {
      const bracket = new THREE.Mesh(cornerBracketGeom, metalMat);
      bracket.position.set(bx, 0.1, bz);
      bracket.castShadow = true;
      group.add(bracket);
    }

    // 3. Center arena divider bar + carved brass Pokeball medallion
    const dividerGeom = trackGeometry(bag, new THREE.BoxGeometry(14.8, 0.04, 0.14));
    const dividerMesh = new THREE.Mesh(dividerGeom, metalMat);
    dividerMesh.position.set(0, 0.02, 0);
    group.add(dividerMesh);

    const medOuterGeom = trackGeometry(bag, new THREE.TorusGeometry(0.82, 0.065, 10, 28));
    const medOuter = new THREE.Mesh(medOuterGeom, metalMat);
    medOuter.rotation.x = Math.PI / 2;
    medOuter.position.set(0, 0.04, 0);
    group.add(medOuter);

    const medCenterGeom = trackGeometry(bag, new THREE.CylinderGeometry(0.28, 0.3, 0.06, 18));
    const medCenter = new THREE.Mesh(medCenterGeom, inlayMat);
    medCenter.position.set(0, 0.04, 0);
    group.add(medCenter);

    // 4. Sculpted corner diorama plinths (all 4 corners) + decorative props in TR/BL
    const plinthGeom = trackGeometry(bag, new THREE.CylinderGeometry(1.18, 1.32, 0.24, 10));
    const plinthMat = trackMaterial(
      bag,
      new THREE.MeshStandardMaterial({
        color: theme.palette.pedestalStone,
        roughness: 0.72,
        metalness: 0.1,
      }),
    );

    const cornerCoords: [number, number][] = [
      [-6.6, -3.2],
      [6.6, 3.2],
      [6.6, -3.2],
      [-6.6, 3.2],
    ];
    for (const [cx, cz] of cornerCoords) {
      const plinth = new THREE.Mesh(plinthGeom, plinthMat);
      plinth.position.set(cx, 0.12, cz);
      plinth.receiveShadow = true;
      plinth.castShadow = true;
      group.add(plinth);
    }

    // Subtle sculpted decorative corner ornaments at top-right and bottom-left
    this.buildDecorativeCornerProps(group, bag, theme, metalMat, inlayMat);

    // 5. Build the 2 clickable Hearthstone-style interactive corner toys
    this.activeToys = theme.toys.map((toyConfig) =>
      this.buildCornerToy(group, bag, toyConfig, metalMat),
    );

    this.themeGroup = group;
    this.scene.add(group);
  }

  private buildDecorativeCornerProps(
    group: THREE.Group,
    bag: ResourceBag,
    theme: BoardThemeConfig,
    metalMat: THREE.MeshStandardMaterial,
    inlayMat: THREE.MeshStandardMaterial,
  ): void {
    // Top-right corner: themed stone pillar & brass brazier/banner finial
    const pillarGeom = trackGeometry(bag, new THREE.CylinderGeometry(0.28, 0.38, 0.9, 8));
    const pillarMat = trackMaterial(
      bag,
      new THREE.MeshStandardMaterial({
        color: theme.palette.surfaceSecondary,
        roughness: 0.75,
        metalness: 0.12,
      }),
    );
    const trPillar = new THREE.Mesh(pillarGeom, pillarMat);
    trPillar.position.set(6.6, 0.68, -3.2);
    trPillar.castShadow = true;
    group.add(trPillar);

    const finialGeom = trackGeometry(bag, new THREE.OctahedronGeometry(0.26, 0));
    const trFinial = new THREE.Mesh(finialGeom, inlayMat);
    trFinial.position.set(6.6, 1.32, -3.2);
    trFinial.castShadow = true;
    group.add(trFinial);

    // Bottom-left corner: carved stone milestone & brass emblem ring
    const stoneGeom = trackGeometry(bag, new THREE.DodecahedronGeometry(0.45, 0));
    const blStone = new THREE.Mesh(stoneGeom, pillarMat);
    blStone.position.set(-6.6, 0.56, 3.2);
    blStone.scale.set(1.1, 0.78, 1.0);
    blStone.castShadow = true;
    group.add(blStone);

    const ringGeom = trackGeometry(bag, new THREE.TorusGeometry(0.56, 0.045, 8, 18));
    const blRing = new THREE.Mesh(ringGeom, metalMat);
    blRing.rotation.x = Math.PI / 2;
    blRing.position.set(-6.6, 0.27, 3.2);
    group.add(blRing);
  }

  private buildCornerToy(
    parent: THREE.Group,
    bag: ResourceBag,
    config: CornerToyConfig,
    metalMat: THREE.MeshStandardMaterial,
  ): ActiveToyRuntime {
    const root = new THREE.Group();
    root.name = `toy-${config.id}`;
    root.userData.toyId = config.id;
    root.position.set(config.position[0], config.position[1], config.position[2]);

    const animatedParts: THREE.Object3D[] = [];
    const pulseMaterials: THREE.MeshStandardMaterial[] = [];

    const primaryMat = trackMaterial(
      bag,
      new THREE.MeshStandardMaterial({
        color: config.primaryColor,
        roughness: 0.45,
        metalness: 0.28,
      }),
    );
    const accentMat = trackMaterial(
      bag,
      new THREE.MeshStandardMaterial({
        color: config.accentColor,
        emissive: new THREE.Color(config.accentColor),
        emissiveIntensity: 0.14,
        roughness: 0.35,
        metalness: 0.45,
      }),
    );
    pulseMaterials.push(accentMat);

    // Invisible generous hit-cylinder so clicking the corner toy is effortless
    const hitGeom = trackGeometry(bag, new THREE.CylinderGeometry(1.05, 1.05, 1.8, 10));
    const hitMat = trackMaterial(
      bag,
      new THREE.MeshBasicMaterial({ transparent: true, opacity: 0, depthWrite: false }),
    );
    const hitProxy = new THREE.Mesh(hitGeom, hitMat);
    hitProxy.position.y = 0.85;
    hitProxy.userData.toyId = config.id;
    root.add(hitProxy);

    switch (config.kind) {
      case 'psychic-crystals': {
        const offsets: [number, number, number, number][] = [
          [0, 0.85, 0, 1.0],
          [-0.42, 0.55, 0.22, 0.62],
          [0.42, 0.6, -0.2, 0.68],
        ];
        const crystalGeom = trackGeometry(bag, new THREE.OctahedronGeometry(0.32, 0));
        for (const [cx, cy, cz, sc] of offsets) {
          const mesh = new THREE.Mesh(crystalGeom, accentMat);
          mesh.position.set(cx, cy, cz);
          mesh.scale.set(sc * 0.72, sc * 1.45, sc * 0.72);
          mesh.castShadow = true;
          root.add(mesh);
          animatedParts.push(mesh);
        }
        break;
      }
      case 'telekinetic-pendulum': {
        const ringGeom = trackGeometry(bag, new THREE.TorusGeometry(0.62, 0.055, 8, 22));
        const ring = new THREE.Mesh(ringGeom, metalMat);
        ring.position.y = 0.78;
        root.add(ring);
        animatedParts.push(ring);

        const orbGeom = trackGeometry(bag, new THREE.SphereGeometry(0.24, 14, 12));
        const orb = new THREE.Mesh(orbGeom, accentMat);
        orb.position.y = 0.78;
        root.add(orb);
        animatedParts.push(orb);
        break;
      }
      case 'boulder-cairn': {
        const rockGeom = trackGeometry(bag, new THREE.DodecahedronGeometry(0.36, 0));
        const stack: [number, number, number, number][] = [
          [-0.25, 0.28, 0.12, 1.0],
          [0.28, 0.25, -0.1, 0.92],
          [0, 0.72, 0, 0.78],
        ];
        for (const [rx, ry, rz, sc] of stack) {
          const rock = new THREE.Mesh(rockGeom, primaryMat);
          rock.position.set(rx, ry, rz);
          rock.scale.setScalar(sc);
          rock.castShadow = true;
          root.add(rock);
          animatedParts.push(rock);
        }
        break;
      }
      case 'rolling-pokeball': {
        const trackGeom = trackGeometry(bag, new THREE.TorusGeometry(0.68, 0.06, 6, 20));
        const track = new THREE.Mesh(trackGeom, metalMat);
        track.rotation.x = Math.PI / 2;
        track.position.y = 0.06;
        root.add(track);

        const ballGroup = new THREE.Group();
        ballGroup.position.set(0, 0.42, 0);
        const topGeom = trackGeometry(
          bag,
          new THREE.SphereGeometry(0.36, 16, 10, 0, Math.PI * 2, 0, Math.PI / 2),
        );
        const botGeom = trackGeometry(
          bag,
          new THREE.SphereGeometry(0.36, 16, 10, 0, Math.PI * 2, Math.PI / 2, Math.PI / 2),
        );
        const topHalf = new THREE.Mesh(topGeom, primaryMat);
        const botHalf = new THREE.Mesh(botGeom, accentMat);
        topHalf.castShadow = true;
        ballGroup.add(topHalf, botHalf);
        root.add(ballGroup);
        animatedParts.push(ballGroup);
        break;
      }
      case 'volcano-cone': {
        const coneGeom = trackGeometry(bag, new THREE.ConeGeometry(0.84, 1.05, 10, 1, false));
        const cone = new THREE.Mesh(coneGeom, primaryMat);
        cone.position.y = 0.52;
        cone.castShadow = true;
        root.add(cone);

        const emberGeom = trackGeometry(bag, new THREE.DodecahedronGeometry(0.18, 0));
        for (let i = 0; i < 3; i++) {
          const ember = new THREE.Mesh(emberGeom, accentMat);
          ember.position.set((i - 1) * 0.16, 0.96, (i % 2) * 0.12);
          root.add(ember);
          animatedParts.push(ember);
        }
        break;
      }
      case 'forge-brazier': {
        const bowlGeom = trackGeometry(bag, new THREE.CylinderGeometry(0.6, 0.36, 0.48, 10));
        const bowl = new THREE.Mesh(bowlGeom, metalMat);
        bowl.position.y = 0.32;
        bowl.castShadow = true;
        root.add(bowl);

        const flameGeom = trackGeometry(bag, new THREE.ConeGeometry(0.32, 0.72, 7));
        const flame = new THREE.Mesh(flameGeom, accentMat);
        flame.position.y = 0.76;
        root.add(flame);
        animatedParts.push(flame);
        break;
      }
      case 'tesla-coil': {
        const mastGeom = trackGeometry(bag, new THREE.CylinderGeometry(0.14, 0.24, 1.15, 10));
        const mast = new THREE.Mesh(mastGeom, primaryMat);
        mast.position.y = 0.58;
        mast.castShadow = true;
        root.add(mast);

        const coilGeom = trackGeometry(bag, new THREE.TorusGeometry(0.38, 0.06, 8, 18));
        const coil1 = new THREE.Mesh(coilGeom, accentMat);
        coil1.rotation.x = Math.PI / 2;
        coil1.position.y = 0.92;
        const coil2 = new THREE.Mesh(coilGeom, accentMat);
        coil2.rotation.x = Math.PI / 2;
        coil2.position.y = 1.16;
        coil2.scale.setScalar(0.8);
        root.add(coil1, coil2);
        animatedParts.push(coil1, coil2);
        break;
      }
      case 'dynamo-crank': {
        const boxGeom = trackGeometry(bag, new THREE.BoxGeometry(0.75, 0.52, 0.58));
        const housing = new THREE.Mesh(boxGeom, primaryMat);
        housing.position.y = 0.3;
        housing.castShadow = true;
        root.add(housing);

        const wheelGeom = trackGeometry(bag, new THREE.TorusGeometry(0.42, 0.075, 8, 18));
        const wheel = new THREE.Mesh(wheelGeom, metalMat);
        wheel.position.set(0, 0.68, 0.32);
        root.add(wheel);
        animatedParts.push(wheel);
        break;
      }
      case 'fairy-bloom': {
        const stemGeom = trackGeometry(bag, new THREE.CylinderGeometry(0.09, 0.14, 0.65, 8));
        const stem = new THREE.Mesh(stemGeom, metalMat);
        stem.position.y = 0.34;
        root.add(stem);

        const petalGeom = trackGeometry(bag, new THREE.ConeGeometry(0.24, 0.56, 6));
        for (let i = 0; i < 4; i++) {
          const angle = (i * Math.PI) / 2;
          const petal = new THREE.Mesh(petalGeom, primaryMat);
          petal.position.set(Math.cos(angle) * 0.22, 0.72, Math.sin(angle) * 0.22);
          petal.rotation.z = -Math.cos(angle) * 0.5;
          petal.rotation.x = Math.sin(angle) * 0.5;
          root.add(petal);
          animatedParts.push(petal);
        }
        const coreGeom = trackGeometry(bag, new THREE.SphereGeometry(0.18, 12, 10));
        const core = new THREE.Mesh(coreGeom, accentMat);
        core.position.y = 0.78;
        root.add(core);
        animatedParts.push(core);
        break;
      }
      case 'ribbon-gazebo': {
        const stalkGeom = trackGeometry(bag, new THREE.CylinderGeometry(0.18, 0.26, 0.65, 10));
        const stalk = new THREE.Mesh(stalkGeom, accentMat);
        stalk.position.y = 0.34;
        root.add(stalk);

        const capGeom = trackGeometry(bag, new THREE.ConeGeometry(0.68, 0.52, 12));
        const cap = new THREE.Mesh(capGeom, primaryMat);
        cap.position.y = 0.82;
        cap.castShadow = true;
        root.add(cap);
        animatedParts.push(cap);
        break;
      }
      case 'rocket-terminal': {
        const consoleGeom = trackGeometry(bag, new THREE.BoxGeometry(0.84, 0.78, 0.56));
        const consoleMesh = new THREE.Mesh(consoleGeom, primaryMat);
        consoleMesh.position.y = 0.42;
        consoleMesh.castShadow = true;
        root.add(consoleMesh);

        const leverGeom = trackGeometry(bag, new THREE.CylinderGeometry(0.05, 0.05, 0.5, 8));
        const lever = new THREE.Mesh(leverGeom, accentMat);
        lever.position.set(0.32, 0.9, 0);
        lever.rotation.z = -0.45;
        root.add(lever);
        animatedParts.push(lever);
        break;
      }
      case 'spin-tile-pad': {
        const plateGeom = trackGeometry(bag, new THREE.CylinderGeometry(0.72, 0.78, 0.14, 16));
        const plate = new THREE.Mesh(plateGeom, primaryMat);
        plate.position.y = 0.1;
        root.add(plate);

        const arrowGeom = trackGeometry(bag, new THREE.ConeGeometry(0.34, 0.75, 4));
        const arrow = new THREE.Mesh(arrowGeom, accentMat);
        arrow.rotation.x = Math.PI / 2;
        arrow.position.y = 0.24;
        root.add(arrow);
        animatedParts.push(arrow);
        break;
      }
      case 'water-fountain': {
        const basinGeom = trackGeometry(bag, new THREE.CylinderGeometry(0.76, 0.68, 0.34, 14));
        const basin = new THREE.Mesh(basinGeom, primaryMat);
        basin.position.y = 0.2;
        basin.castShadow = true;
        root.add(basin);

        const rippleGeom = trackGeometry(bag, new THREE.TorusGeometry(0.34, 0.04, 8, 20));
        const ripple = new THREE.Mesh(rippleGeom, accentMat);
        ripple.rotation.x = Math.PI / 2;
        ripple.position.y = 0.42;
        root.add(ripple);
        animatedParts.push(ripple);
        break;
      }
      case 'diving-buoy': {
        const ringGeom = trackGeometry(bag, new THREE.TorusGeometry(0.48, 0.16, 10, 18));
        const buoy = new THREE.Mesh(ringGeom, primaryMat);
        buoy.rotation.x = Math.PI / 2;
        buoy.position.y = 0.36;
        buoy.castShadow = true;
        root.add(buoy);
        animatedParts.push(buoy);

        const capGeom = trackGeometry(bag, new THREE.SphereGeometry(0.22, 12, 10));
        const cap = new THREE.Mesh(capGeom, accentMat);
        cap.position.y = 0.44;
        root.add(cap);
        animatedParts.push(cap);
        break;
      }
      case 'ghostly-lantern': {
        const postGeom = trackGeometry(bag, new THREE.CylinderGeometry(0.07, 0.11, 1.32, 8));
        const post = new THREE.Mesh(postGeom, primaryMat);
        post.position.set(-0.32, 0.68, 0);
        post.castShadow = true;
        root.add(post);

        const lanternGeom = trackGeometry(bag, new THREE.OctahedronGeometry(0.28, 0));
        const lantern = new THREE.Mesh(lanternGeom, accentMat);
        lantern.position.set(0.08, 0.96, 0);
        root.add(lantern);
        animatedParts.push(lantern);
        break;
      }
      case 'shrine-bell': {
        const bellGeom = trackGeometry(bag, new THREE.CylinderGeometry(0.22, 0.48, 0.68, 12));
        const bell = new THREE.Mesh(bellGeom, primaryMat);
        bell.position.y = 0.62;
        bell.castShadow = true;
        root.add(bell);
        animatedParts.push(bell);

        const clapperGeom = trackGeometry(bag, new THREE.SphereGeometry(0.14, 10, 8));
        const clapper = new THREE.Mesh(clapperGeom, accentMat);
        clapper.position.y = 0.28;
        root.add(clapper);
        animatedParts.push(clapper);
        break;
      }
      case 'ancient-oak': {
        const trunkGeom = trackGeometry(bag, new THREE.CylinderGeometry(0.18, 0.3, 0.72, 8));
        const trunk = new THREE.Mesh(trunkGeom, accentMat);
        trunk.position.y = 0.38;
        trunk.castShadow = true;
        root.add(trunk);

        const canopyGeom = trackGeometry(bag, new THREE.DodecahedronGeometry(0.62, 0));
        const canopy = new THREE.Mesh(canopyGeom, primaryMat);
        canopy.position.y = 1.05;
        canopy.castShadow = true;
        root.add(canopy);
        animatedParts.push(canopy);
        break;
      }
      case 'berry-stump': {
        const stumpGeom = trackGeometry(bag, new THREE.CylinderGeometry(0.52, 0.62, 0.46, 10));
        const stump = new THREE.Mesh(stumpGeom, primaryMat);
        stump.position.y = 0.25;
        stump.castShadow = true;
        root.add(stump);

        const berryGeom = trackGeometry(bag, new THREE.SphereGeometry(0.16, 10, 8));
        for (let i = 0; i < 3; i++) {
          const berry = new THREE.Mesh(berryGeom, accentMat);
          berry.position.set((i - 1) * 0.26, 0.58, i === 1 ? 0.18 : -0.14);
          root.add(berry);
          animatedParts.push(berry);
        }
        break;
      }
    }

    parent.add(root);
    return {
      config,
      root,
      animatedParts,
      pulseMaterials,
      timer: 0,
      duration: 1.5,
      triggerCount: 0,
    };
  }

  private updateToys(dt: number): void {
    const t = this.elapsedSeconds;
    for (const toy of this.activeToys) {
      const active = toy.timer > 0;
      if (active) {
        toy.timer = Math.max(0, toy.timer - dt);
      }
      const burst = active ? Math.sin((toy.timer / toy.duration) * Math.PI) : 0;

      for (const mat of toy.pulseMaterials) {
        mat.emissiveIntensity = 0.14 + burst * 0.75;
      }

      for (let i = 0; i < toy.animatedParts.length; i++) {
        const part = toy.animatedParts[i];
        switch (toy.config.kind) {
          case 'psychic-crystals':
            part.rotation.y = t * (0.8 + burst * 4.5) + i;
            part.position.y = 0.6 + (i === 0 ? 0.25 : 0) + Math.sin(t * 2.4 + i) * 0.08 + burst * 0.42;
            break;
          case 'volcano-cone':
            part.position.y = 0.96 + burst * (0.65 + i * 0.24);
            part.rotation.x = t * (1 + burst * 6);
            break;
          case 'water-fountain':
            part.scale.setScalar(1 + burst * 1.15);
            break;
          case 'rolling-pokeball':
            part.rotation.y += dt * (0.5 + burst * 10.0);
            part.position.y = 0.42 + burst * 0.28;
            break;
          case 'dynamo-crank':
          case 'spin-tile-pad':
            part.rotation.y += dt * (0.4 + burst * 9.5);
            break;
          case 'ancient-oak':
          case 'ghostly-lantern':
          case 'shrine-bell':
          case 'telekinetic-pendulum':
            part.rotation.z = Math.sin(t * (2.0 + burst * 10.0) + i) * (0.06 + burst * 0.34);
            break;
          default:
            part.rotation.y = t * (0.5 + burst * 3.8) + i * 0.7;
            part.scale.setScalar(1 + burst * 0.22);
            break;
        }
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
