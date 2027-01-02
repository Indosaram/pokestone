import * as THREE from 'three';
import { AssetCacheStore, defaultAssetCache } from './cacheStore';
import {
  DisposedCounts,
  GpuPoolStats,
  GpuResourcePool,
  defaultGpuResourcePool,
  getSharedGltfLoader,
} from './dracoPool';
import { CardFinish, PokemonAssetUrls, getAssetsByDexId } from './manifest';

export type AssetFallbackTier = 1 | 2 | 3;

export interface Loaded3DAsset {
  kind: '3d';
  tier: 1 | 2;
  key: string;
  dexId: number;
  finish: CardFinish;
  /**
   * True when a Golden/Shiny card fell back from Tier 1 (Shiny 3D GLB) to
   * Tier 2 (Regular 3D GLB + Golden Holo Rim-Light Shader).
   */
  useGoldenShader: boolean;
  model: THREE.Object3D;
  spriteUrl: string;
  artworkUrl: string;
  sourceUrl: string;
  fromCache: boolean;
  fallbackReason?: string;
}

export interface Loaded2DAsset {
  kind: '2d';
  tier: 3;
  key: string;
  dexId: number;
  finish: CardFinish;
  useGoldenShader: boolean;
  model: null;
  spriteUrl: string;
  artworkUrl: string;
  sourceUrl: string;
  fromCache: boolean;
  fallbackReason: string;
}

export type LoadedPokemonAsset = Loaded3DAsset | Loaded2DAsset;

export type GlbParser = (buffer: ArrayBuffer, url: string) => Promise<THREE.Object3D>;

export interface LoadPokemonAssetOptions {
  finish?: CardFinish;
  /**
   * When true (default), enforces the active-match guard: never performs uncached
   * raw GitHub network fetches during active gameplay. Uses GPU pool, IndexedDB/Cache
   * LRU, or local `/assets/...` pre-cached files only.
   */
  activeMatch?: boolean;
  /**
   * Explicitly allow fetching remote GitHub raw URLs (only honored when `activeMatch` is false).
   */
  allowRemoteFetch?: boolean;
  cache?: AssetCacheStore;
  gpuPool?: GpuResourcePool;
  fetchImpl?: typeof fetch;
  parseGlb?: GlbParser;
}

const REMOTE_GITHUB_HOST = 'raw.githubusercontent.com';

function isRemoteGitHubUrl(url: string): boolean {
  return url.includes(REMOTE_GITHUB_HOST);
}

export function makeAssetKey(dexId: number, variant: 'regular' | 'shiny'): string {
  return `pokemon:${dexId}:${variant}`;
}

async function defaultParseGlb(buffer: ArrayBuffer, url: string): Promise<THREE.Object3D> {
  const loader = getSharedGltfLoader();
  return new Promise<THREE.Object3D>((resolve, reject) => {
    try {
      loader.parse(
        buffer,
        url,
        (gltf) => resolve(gltf.scene),
        (err) => reject(err instanceof Error ? err : new Error(String(err))),
      );
    } catch (err) {
      reject(err instanceof Error ? err : new Error(String(err)));
    }
  });
}

interface BinaryAttemptResult {
  ok: true;
  buffer: ArrayBuffer;
  sourceUrl: string;
  fromCache: boolean;
}

interface BinaryAttemptFailure {
  ok: false;
  reason: string;
}

async function resolveGlbBinary(
  localUrl: string,
  remoteUrl: string,
  options: {
    activeMatch: boolean;
    allowRemoteFetch: boolean;
    cache: AssetCacheStore;
    fetchImpl: typeof fetch | undefined;
  },
): Promise<BinaryAttemptResult | BinaryAttemptFailure> {
  // 1. Check IndexedDB / Cache API LRU for either local or remote key first.
  const cachedLocal = localUrl ? await options.cache.get(localUrl) : null;
  if (cachedLocal) {
    return { ok: true, buffer: cachedLocal.data, sourceUrl: localUrl, fromCache: true };
  }
  const cachedRemote = remoteUrl ? await options.cache.get(remoteUrl) : null;
  if (cachedRemote) {
    return { ok: true, buffer: cachedRemote.data, sourceUrl: remoteUrl, fromCache: true };
  }

  const fetchFn = options.fetchImpl ?? (typeof globalThis.fetch === 'function' ? globalThis.fetch.bind(globalThis) : undefined);
  if (!fetchFn) {
    return { ok: false, reason: 'fetch unavailable in current environment' };
  }

  // 2. Try local pre-cached `/assets/models/...` file (same-origin, safe during active matches).
  const candidateUrls: string[] = [];
  if (localUrl) {
    candidateUrls.push(localUrl);
  }
  if (!options.activeMatch && options.allowRemoteFetch && remoteUrl) {
    candidateUrls.push(remoteUrl);
  }
  if (candidateUrls.length === 0) {
    return { ok: false, reason: 'no valid GLB URL' };
  }

  const failures: string[] = [];
  for (const url of candidateUrls) {
    if (options.activeMatch && isRemoteGitHubUrl(url)) {
      failures.push(`blocked remote fetch during active match: ${url}`);
      continue;
    }

    try {
      const response = await fetchFn(url);
      if (!response.ok) {
        failures.push(`${url} -> HTTP ${response.status}`);
        continue;
      }
      const contentType = response.headers?.get?.('content-type')?.toLowerCase() ?? '';
      if (contentType.includes('text/html')) {
        failures.push(`${url} -> unexpected text/html fallback`);
        continue;
      }
      const buffer = await response.arrayBuffer();
      if (buffer.byteLength === 0) {
        failures.push(`${url} -> empty body`);
        continue;
      }

      await options.cache.set(url, buffer, {
        etag: response.headers?.get?.('etag') ?? null,
        contentType: response.headers?.get?.('content-type') ?? 'model/gltf-binary',
      });

      return { ok: true, buffer, sourceUrl: url, fromCache: false };
    } catch (err) {
      failures.push(`${url} -> ${(err as Error).message}`);
    }
  }

  return { ok: false, reason: failures.join('; ') || 'no candidate URL succeeded' };
}

function build2DFallback(
  dexId: number,
  finish: CardFinish,
  assets: PokemonAssetUrls,
  fallbackReason: string,
): Loaded2DAsset {
  const isGolden = finish === 'golden';
  const spriteUrl = isGolden ? assets.showdownGifShiny : assets.showdownGifRegular;
  const artworkUrl = isGolden ? assets.officialArtworkShiny : assets.officialArtworkRegular;
  return {
    kind: '2d',
    tier: 3,
    key: makeAssetKey(dexId, isGolden ? 'shiny' : 'regular'),
    dexId,
    finish,
    useGoldenShader: isGolden,
    model: null,
    spriteUrl,
    artworkUrl,
    sourceUrl: spriteUrl,
    fromCache: false,
    fallbackReason,
  };
}

/**
 * Loads a Pokemon 3D/2D asset using the strict 3-tier fallback chain:
 *   Tier 1: 3D Shiny GLB (when finish === 'golden') or 3D Regular GLB (when finish === 'normal')
 *   Tier 2: 3D Regular GLB + `useGoldenShader: true` (when Shiny GLB 404s or fails to parse)
 *   Tier 3: 2D Shiny/Regular Showdown GIF + Official Artwork (when 3D GLB fails — NEVER throws)
 */
export async function loadPokemonAsset(
  dexId: number,
  options: LoadPokemonAssetOptions = {},
): Promise<LoadedPokemonAsset> {
  const finish: CardFinish = options.finish ?? 'normal';
  const activeMatch = options.activeMatch ?? true;
  const allowRemoteFetch = options.allowRemoteFetch ?? false;
  const cache = options.cache ?? defaultAssetCache;
  const gpuPool = options.gpuPool ?? defaultGpuResourcePool;
  const parseGlb = options.parseGlb ?? defaultParseGlb;
  const assets = getAssetsByDexId(dexId);

  if (dexId <= 0) {
    return build2DFallback(dexId, finish, assets, 'non-pokemon card has no 3D asset');
  }

  const spriteUrl = finish === 'golden' ? assets.showdownGifShiny : assets.showdownGifRegular;
  const artworkUrl = finish === 'golden' ? assets.officialArtworkShiny : assets.officialArtworkRegular;

  let shinyFailureReason: string | undefined;

  // Tier 1 (Golden/Shiny): Try Shiny 3D GLB first
  if (finish === 'golden') {
    const shinyKey = makeAssetKey(dexId, 'shiny');
    const pooledShiny = gpuPool.acquire(shinyKey);
    if (pooledShiny) {
      return {
        kind: '3d',
        tier: 1,
        key: shinyKey,
        dexId,
        finish,
        useGoldenShader: false,
        model: pooledShiny.root,
        spriteUrl,
        artworkUrl,
        sourceUrl: assets.localGlbShiny,
        fromCache: true,
      };
    }

    const shinyBinary = await resolveGlbBinary(assets.localGlbShiny, assets.remoteGlbShiny, {
      activeMatch,
      allowRemoteFetch,
      cache,
      fetchImpl: options.fetchImpl,
    });

    if (shinyBinary.ok) {
      try {
        const model = await parseGlb(shinyBinary.buffer, shinyBinary.sourceUrl);
        gpuPool.register(shinyKey, model);
        return {
          kind: '3d',
          tier: 1,
          key: shinyKey,
          dexId,
          finish,
          useGoldenShader: false,
          model,
          spriteUrl,
          artworkUrl,
          sourceUrl: shinyBinary.sourceUrl,
          fromCache: shinyBinary.fromCache,
        };
      } catch (err) {
        shinyFailureReason = `shiny GLB parse failed: ${(err as Error).message}`;
      }
    } else {
      shinyFailureReason = `shiny GLB unavailable: ${shinyBinary.reason}`;
    }
  }

  // Tier 2 (Golden fallback) or Tier 1 (Normal): Try Regular 3D GLB
  const regularKey = makeAssetKey(dexId, 'regular');
  const pooledRegular = gpuPool.acquire(regularKey);
  if (pooledRegular) {
    return {
      kind: '3d',
      tier: finish === 'golden' ? 2 : 1,
      key: regularKey,
      dexId,
      finish,
      useGoldenShader: finish === 'golden',
      model: pooledRegular.root,
      spriteUrl,
      artworkUrl,
      sourceUrl: assets.localGlbRegular,
      fromCache: true,
      fallbackReason: shinyFailureReason,
    };
  }

  const regularBinary = await resolveGlbBinary(assets.localGlbRegular, assets.remoteGlbRegular, {
    activeMatch,
    allowRemoteFetch,
    cache,
    fetchImpl: options.fetchImpl,
  });

  if (regularBinary.ok) {
    try {
      const model = await parseGlb(regularBinary.buffer, regularBinary.sourceUrl);
      gpuPool.register(regularKey, model);
      return {
        kind: '3d',
        tier: finish === 'golden' ? 2 : 1,
        key: regularKey,
        dexId,
        finish,
        useGoldenShader: finish === 'golden',
        model,
        spriteUrl,
        artworkUrl,
        sourceUrl: regularBinary.sourceUrl,
        fromCache: regularBinary.fromCache,
        fallbackReason: shinyFailureReason,
      };
    } catch (err) {
      const reason = [shinyFailureReason, `regular GLB parse failed: ${(err as Error).message}`]
        .filter(Boolean)
        .join(' | ');
      return build2DFallback(dexId, finish, assets, reason);
    }
  }

  // Tier 3: 2D Shiny/Regular Showdown GIF / Official Artwork fallback (never throws)
  const reason = [shinyFailureReason, `regular GLB unavailable: ${regularBinary.reason}`]
    .filter(Boolean)
    .join(' | ');
  return build2DFallback(dexId, finish, assets, reason);
}

/**
 * Decrements GPU resource refcount for `key` and invokes `.dispose()` on all
 * tracked Three.js geometries, materials, and textures when refcount hits 0.
 */
export function disposeAsset(
  key: string,
  gpuPool: GpuResourcePool = defaultGpuResourcePool,
): { disposed: boolean; remainingRefCount: number; disposedCounts: DisposedCounts } {
  return gpuPool.release(key);
}

/**
 * Pre-warms IndexedDB/Cache LRU outside active matches so active gameplay
 * never triggers uncached GitHub raw fetches.
 */
export async function preloadPokemonAssets(
  dexIds: number[],
  options: {
    includeShiny?: boolean;
    cache?: AssetCacheStore;
    fetchImpl?: typeof fetch;
  } = {},
): Promise<{ cached: number; failed: number }> {
  const cache = options.cache ?? defaultAssetCache;
  const includeShiny = options.includeShiny ?? true;
  let cached = 0;
  let failed = 0;

  for (const dexId of dexIds) {
    if (dexId <= 0) continue;
    const assets = getAssetsByDexId(dexId);
    const reg = await resolveGlbBinary(assets.localGlbRegular, assets.remoteGlbRegular, {
      activeMatch: false,
      allowRemoteFetch: true,
      cache,
      fetchImpl: options.fetchImpl,
    });
    if (reg.ok) cached++;
    else failed++;

    if (includeShiny) {
      const shiny = await resolveGlbBinary(assets.localGlbShiny, assets.remoteGlbShiny, {
        activeMatch: false,
        allowRemoteFetch: true,
        cache,
        fetchImpl: options.fetchImpl,
      });
      if (shiny.ok) cached++;
      else failed++;
    }
  }

  return { cached, failed };
}

export function getAssetLoaderStats(
  gpuPool: GpuResourcePool = defaultGpuResourcePool,
  cache: AssetCacheStore = defaultAssetCache,
): { gpu: GpuPoolStats; cache: ReturnType<AssetCacheStore['stats']> } {
  return {
    gpu: gpuPool.getStats(),
    cache: cache.stats(),
  };
}
