import * as THREE from 'three';
import { DRACOLoader } from 'three/examples/jsm/loaders/DRACOLoader.js';
import { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js';
import { assetManifest } from './manifest';

export const LOCAL_DRACO_DECODER_PATH = assetManifest.dracoDecoderPath || '/draco/';

export interface DisposedCounts {
  geometries: number;
  materials: number;
  textures: number;
}

export interface GpuAssetRecord {
  key: string;
  refCount: number;
  root: THREE.Object3D;
  geometries: Set<THREE.BufferGeometry>;
  materials: Set<THREE.Material>;
  textures: Set<THREE.Texture>;
}

export interface GpuPoolStats {
  activeKeys: number;
  totalRefCount: number;
  geometries: number;
  materials: number;
  textures: number;
}

let sharedDracoLoader: DRACOLoader | null = null;
let sharedGltfLoader: GLTFLoader | null = null;

/**
 * Returns the singleton DRACOLoader strictly configured to load local decoder
 * files from `/draco/` (zero external CDN fetches).
 */
export function getSharedDracoLoader(): DRACOLoader {
  if (!sharedDracoLoader) {
    const loader = new DRACOLoader();
    loader.setDecoderPath(LOCAL_DRACO_DECODER_PATH);
    loader.setDecoderConfig({ type: 'wasm' });
    sharedDracoLoader = loader;
  }
  return sharedDracoLoader;
}

/**
 * Returns the singleton GLTFLoader attached to the local Draco decoder pool.
 */
export function getSharedGltfLoader(): GLTFLoader {
  if (!sharedGltfLoader) {
    const gltf = new GLTFLoader();
    gltf.setDRACOLoader(getSharedDracoLoader());
    sharedGltfLoader = gltf;
  }
  return sharedGltfLoader;
}

/**
 * Disposes the shared Draco worker pool (for app teardown or test cleanup).
 */
export function disposeDracoPool(): void {
  if (sharedDracoLoader) {
    sharedDracoLoader.dispose();
    sharedDracoLoader = null;
  }
  sharedGltfLoader = null;
}

function collectTexturesFromMaterial(material: THREE.Material, out: Set<THREE.Texture>): void {
  const matRecord = material as unknown as Record<string, unknown>;
  for (const value of Object.values(matRecord)) {
    if (value && typeof value === 'object' && 'isTexture' in value && (value as THREE.Texture).isTexture) {
      out.add(value as THREE.Texture);
    }
  }
}

export function collectGpuResources(root: THREE.Object3D): {
  geometries: Set<THREE.BufferGeometry>;
  materials: Set<THREE.Material>;
  textures: Set<THREE.Texture>;
} {
  const geometries = new Set<THREE.BufferGeometry>();
  const materials = new Set<THREE.Material>();
  const textures = new Set<THREE.Texture>();

  root.traverse((node) => {
    const mesh = node as THREE.Mesh;
    if (mesh.geometry && typeof mesh.geometry.dispose === 'function') {
      geometries.add(mesh.geometry);
    }
    if (mesh.material) {
      const matList = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
      for (const mat of matList) {
        if (mat && typeof mat.dispose === 'function') {
          materials.add(mat);
          collectTexturesFromMaterial(mat, textures);
        }
      }
    }
  });

  return { geometries, materials, textures };
}

/**
 * Refcounted GPU resource registry for loaded 3D assets.
 * Calling `release(key)` decrements the refcount and invokes `.dispose()` on
 * all tracked geometries, materials, and textures when refcount reaches 0.
 */
export class GpuResourcePool {
  private readonly records = new Map<string, GpuAssetRecord>();

  has(key: string): boolean {
    return this.records.has(key);
  }

  get(key: string): GpuAssetRecord | undefined {
    return this.records.get(key);
  }

  getRefCount(key: string): number {
    return this.records.get(key)?.refCount ?? 0;
  }

  register(key: string, root: THREE.Object3D): GpuAssetRecord {
    const existing = this.records.get(key);
    if (existing) {
      existing.refCount++;
      return existing;
    }

    const { geometries, materials, textures } = collectGpuResources(root);
    const record: GpuAssetRecord = {
      key,
      refCount: 1,
      root,
      geometries,
      materials,
      textures,
    };
    this.records.set(key, record);
    return record;
  }

  acquire(key: string): GpuAssetRecord | undefined {
    const existing = this.records.get(key);
    if (!existing) return undefined;
    existing.refCount++;
    return existing;
  }

  release(key: string): { disposed: boolean; remainingRefCount: number; disposedCounts: DisposedCounts } {
    const record = this.records.get(key);
    if (!record) {
      return {
        disposed: false,
        remainingRefCount: 0,
        disposedCounts: { geometries: 0, materials: 0, textures: 0 },
      };
    }

    record.refCount = Math.max(0, record.refCount - 1);
    if (record.refCount > 0) {
      return {
        disposed: false,
        remainingRefCount: record.refCount,
        disposedCounts: { geometries: 0, materials: 0, textures: 0 },
      };
    }

    let geometries = 0;
    let materials = 0;
    let textures = 0;

    for (const geo of record.geometries) {
      geo.dispose();
      geometries++;
    }
    for (const tex of record.textures) {
      tex.dispose();
      textures++;
    }
    for (const mat of record.materials) {
      mat.dispose();
      materials++;
    }

    this.records.delete(key);

    return {
      disposed: true,
      remainingRefCount: 0,
      disposedCounts: { geometries, materials, textures },
    };
  }

  disposeAll(): DisposedCounts {
    const totals: DisposedCounts = { geometries: 0, materials: 0, textures: 0 };
    for (const key of Array.from(this.records.keys())) {
      const record = this.records.get(key);
      if (record) {
        record.refCount = 1;
        const result = this.release(key);
        totals.geometries += result.disposedCounts.geometries;
        totals.materials += result.disposedCounts.materials;
        totals.textures += result.disposedCounts.textures;
      }
    }
    return totals;
  }

  getStats(): GpuPoolStats {
    let totalRefCount = 0;
    let geometries = 0;
    let materials = 0;
    let textures = 0;

    for (const record of this.records.values()) {
      totalRefCount += record.refCount;
      geometries += record.geometries.size;
      materials += record.materials.size;
      textures += record.textures.size;
    }

    return {
      activeKeys: this.records.size,
      totalRefCount,
      geometries,
      materials,
      textures,
    };
  }
}

export const defaultGpuResourcePool = new GpuResourcePool();
