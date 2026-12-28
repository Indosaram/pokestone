import * as THREE from 'three';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  disposeAsset,
  getAssetLoaderStats,
  loadPokemonAsset,
  makeAssetKey,
  preloadPokemonAssets,
} from './assetLoader';
import { AssetCacheStore } from './cacheStore';
import {
  GpuResourcePool,
  LOCAL_DRACO_DECODER_PATH,
  disposeDracoPool,
  getSharedDracoLoader,
} from './dracoPool';
import {
  HeroClass,
  TRAINER_PORTRAIT_VERSION,
  assetManifest,
  getAssetsByDexId,
  getCardByDexId,
  getCardById,
  getCardsByClass,
  getHeroByClass,
  getLeagueBossPortrait,
  getTokenById,
  moveArtwork,
} from './manifest';

function createMockThreeModel(): {
  group: THREE.Group;
  geometry: THREE.BoxGeometry;
  material: THREE.MeshStandardMaterial;
  texture: THREE.DataTexture;
} {
  const geometry = new THREE.BoxGeometry(1, 1, 1);
  const texture = new THREE.DataTexture(new Uint8Array([255, 255, 255, 255]), 1, 1);
  const material = new THREE.MeshStandardMaterial({ map: texture });
  const mesh = new THREE.Mesh(geometry, material);
  const group = new THREE.Group();
  group.add(mesh);
  return { group, geometry, material, texture };
}

function makeFakeGlbResponse(status: number, bodyBytes = 64, etag = '"v1-test"'): Response {
  const bytes = status >= 200 && status < 300 ? new Uint8Array(bodyBytes).fill(7) : new Uint8Array(0);
  return new Response(bytes, {
    status,
    headers: {
      'content-type': 'model/gltf-binary',
      etag,
    },
  });
}

afterEach(() => {
  disposeDracoPool();
});

describe('Pokemon Asset Manifest', () => {
  it('covers all 9 hero trainers with exact dexIds, classes, and board themes', () => {
    expect(assetManifest.heroes).toHaveLength(9);

    const expectedHeroes: Array<[HeroClass, string, string, number]> = [
      ['Esper', 'Sabrina', 'Mewtwo', 150],
      ['SteelRock', 'Steven', 'Metagross', 376],
      ['Fire', 'Red', 'Charizard', 6],
      ['Electric', 'Surge', 'Pikachu', 25],
      ['Fairy', 'Valerie', 'Sylveon', 700],
      ['DarkPoison', 'Giovanni', 'Greninja', 658],
      ['Water', 'Misty', 'Gyarados', 130],
      ['Ghost', 'Agatha', 'Gengar', 94],
      ['Grass', 'Erika', 'Venusaur', 3],
    ];

    for (const [heroClass, trainerName, pokemonName, dexId] of expectedHeroes) {
      const hero = getHeroByClass(heroClass);
      expect(hero).toBeDefined();
      expect(hero?.trainerName).toBe(trainerName);
      expect(hero?.trainerPortrait).toBe(
        `/ui/trainers/${heroClass}.webp?v=${TRAINER_PORTRAIT_VERSION}`,
      );
      expect(hero?.pokemonName).toBe(pokemonName);
      expect(hero?.dexId).toBe(dexId);
      expect(hero?.assets.remoteGlbRegular).toContain(`/regular/${dexId}.glb`);
      expect(hero?.assets.remoteGlbShiny).toContain(`/shiny/${dexId}.glb`);
      expect(hero?.assets.officialArtworkRegular).toContain(`/official-artwork/${dexId}.png`);
      expect(hero?.assets.officialArtworkShiny).toContain(`/official-artwork/shiny/${dexId}.png`);
      expect(hero?.assets.showdownGifRegular).toContain(`/showdown/${dexId}.gif`);
      expect(hero?.assets.showdownGifShiny).toContain(`/showdown/shiny/${dexId}.gif`);
    }

    for (const [bossKey, fileName] of [
      ['e4_1_lorelei', 'Lorelei'],
      ['Elite Lorelei', 'Lorelei'],
      ['e4_2_bruno', 'Bruno'],
      ['e4_3_lance', 'Lance'],
      ['e4_4_blue', 'Blue'],
      ['Master Blue', 'Blue'],
    ] as const) {
      expect(getLeagueBossPortrait(bossKey)).toBe(
        `/ui/trainers/${fileName}.webp?v=${TRAINER_PORTRAIT_VERSION}`,
      );
    }
  });

  it('covers 247 collectible card slots (168 unique Pokemon minions + 79 non-Pokemon moves/items)', () => {
    expect(assetManifest.cards).toHaveLength(247);

    const classes: HeroClass[] = [
      'Esper',
      'SteelRock',
      'Fire',
      'Electric',
      'Fairy',
      'DarkPoison',
      'Water',
      'Ghost',
      'Grass',
    ];
    for (const heroClass of classes) {
      expect(getCardsByClass(heroClass)).toHaveLength(18);
    }
    expect(getCardsByClass('Neutral')).toHaveLength(85);

    const seenCardIds = new Set<string>();
    const seenDexIds = new Set<number>();
    let nonMinionCount = 0;

    for (const card of assetManifest.cards) {
      expect(card.name.length).toBeGreaterThan(0);
      expect(seenCardIds.has(card.cardId)).toBe(false);
      seenCardIds.add(card.cardId);

      if (card.dexId > 0) {
        expect(seenDexIds.has(card.dexId)).toBe(false);
        seenDexIds.add(card.dexId);
        expect(card.assets.localGlbRegular).toBe(`/assets/models/regular/${card.dexId}.glb`);
        expect(card.assets.localGlbShiny).toBe(`/assets/models/shiny/${card.dexId}.glb`);
        expect(card.assets.remoteGlbRegular).toMatch(/^https:\/\/raw\.githubusercontent\.com\/Pokemon-3D-api\/assets\//);
        expect(card.assets.remoteGlbShiny).toMatch(/^https:\/\/raw\.githubusercontent\.com\/Pokemon-3D-api\/assets\//);
        expect(card.assets.officialArtworkRegular).toMatch(/^https:\/\/raw\.githubusercontent\.com\/PokeAPI\/sprites\//);
        expect(card.assets.showdownGifShiny).toMatch(/^https:\/\/raw\.githubusercontent\.com\/PokeAPI\/sprites\//);
      } else {
        nonMinionCount += 1;
        expect(card.dexId).toBe(0);
        expect(card.assets.localGlbRegular).toBe('');
        expect(card.assets.localGlbShiny).toBe('');
        expect(card.assets.remoteGlbRegular).toBe('');
        expect(card.assets.remoteGlbShiny).toBe('');
        expect(card.assets.officialArtworkRegular).toBe(`/ui/moves/${card.cardId}.webp`);
        expect(card.assets.officialArtworkShiny).toBe(`/ui/moves/${card.cardId}.webp`);
        expect(card.assets.showdownGifRegular).toBe(`/ui/moves/${card.cardId}.webp`);
        expect(card.assets.showdownGifShiny).toBe(`/ui/moves/${card.cardId}.webp`);
      }
    }

    expect(seenDexIds.size).toBe(168);
    expect(nonMinionCount).toBe(79);
    expect(getCardById('esper_01')?.dexId).toBe(63);
    expect(getCardById('fire_03')?.dexId).toBe(0);
    expect(getCardByDexId(151)?.name).toBe('Mew');
    expect(getCardByDexId(0)).toBeUndefined();
    expect(getCardByDexId(1)).toBeUndefined();
    expect(moveArtwork('fire_03_slot_2')).toBe('/ui/moves/fire_03.webp');
  });

  it('includes Pichu (#172), 4 Water Totems, 18 type icons, badges, and items', () => {
    expect(getTokenById('token_pichu')?.dexId).toBe(172);
    const waterTotems = assetManifest.tokens.filter((t) => t.tokenId.startsWith('token_water_totem_'));
    expect(waterTotems).toHaveLength(4);
    expect(Object.keys(assetManifest.types)).toHaveLength(18);
    expect(Object.keys(assetManifest.badges).length).toBeGreaterThanOrEqual(8);
    expect(Object.keys(assetManifest.items).length).toBeGreaterThanOrEqual(8);
  });
});

describe('AssetLoader 3-Tier Fallback Pipeline', () => {
  it('loads Tier 1 Shiny 3D GLB cleanly when available for golden cards', async () => {
    const cache = new AssetCacheStore({ disableIndexedDB: true });
    const gpuPool = new GpuResourcePool();
    const { group } = createMockThreeModel();

    const fetchImpl = vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url === '/assets/models/shiny/6.glb') {
        return makeFakeGlbResponse(200);
      }
      return makeFakeGlbResponse(404);
    }) as unknown as typeof fetch;

    const result = await loadPokemonAsset(6, {
      finish: 'golden',
      cache,
      gpuPool,
      fetchImpl,
      parseGlb: async () => group,
    });

    expect(result.kind).toBe('3d');
    expect(result.tier).toBe(1);
    expect(result.useGoldenShader).toBe(false);
    expect(result.model).toBe(group);
    expect(gpuPool.getRefCount(makeAssetKey(6, 'shiny'))).toBe(1);
  });

  it('falls back to Tier 2 Regular 3D GLB + useGoldenShader=true when Shiny GLB 404s', async () => {
    const cache = new AssetCacheStore({ disableIndexedDB: true });
    const gpuPool = new GpuResourcePool();
    const { group } = createMockThreeModel();

    const fetchImpl = vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.includes('/shiny/')) {
        return makeFakeGlbResponse(404);
      }
      if (url === '/assets/models/regular/150.glb') {
        return makeFakeGlbResponse(200);
      }
      return makeFakeGlbResponse(404);
    }) as unknown as typeof fetch;

    const result = await loadPokemonAsset(150, {
      finish: 'golden',
      cache,
      gpuPool,
      fetchImpl,
      parseGlb: async () => group,
    });

    expect(result.kind).toBe('3d');
    expect(result.tier).toBe(2);
    expect(result.useGoldenShader).toBe(true);
    expect(result.model).toBe(group);
    expect(result.fallbackReason).toContain('shiny GLB unavailable');
    expect(gpuPool.getRefCount(makeAssetKey(150, 'regular'))).toBe(1);
  });

  it('falls back to Tier 3 2D Shiny/Regular sprite without throwing when all 3D GLBs 404', async () => {
    const cache = new AssetCacheStore({ disableIndexedDB: true });
    const gpuPool = new GpuResourcePool();

    const fetchImpl = vi.fn(async () => makeFakeGlbResponse(404)) as unknown as typeof fetch;

    const golden2D = await loadPokemonAsset(94, {
      finish: 'golden',
      cache,
      gpuPool,
      fetchImpl,
    });

    expect(golden2D.kind).toBe('2d');
    expect(golden2D.tier).toBe(3);
    expect(golden2D.model).toBeNull();
    expect(golden2D.useGoldenShader).toBe(true);
    expect(golden2D.spriteUrl).toBe(getAssetsByDexId(94).showdownGifShiny);
    expect(golden2D.artworkUrl).toBe(getAssetsByDexId(94).officialArtworkShiny);

    const normal2D = await loadPokemonAsset(25, {
      finish: 'normal',
      cache,
      gpuPool,
      fetchImpl,
    });

    expect(normal2D.kind).toBe('2d');
    expect(normal2D.tier).toBe(3);
    expect(normal2D.model).toBeNull();
    expect(normal2D.useGoldenShader).toBe(false);
    expect(normal2D.spriteUrl).toBe(getAssetsByDexId(25).showdownGifRegular);
    expect(normal2D.artworkUrl).toBe(getAssetsByDexId(25).officialArtworkRegular);
  });

  it('blocks uncached GitHub raw fetches during active matches', async () => {
    const cache = new AssetCacheStore({ disableIndexedDB: true });
    const gpuPool = new GpuResourcePool();
    const calledUrls: string[] = [];

    const fetchImpl = vi.fn(async (input: RequestInfo | URL) => {
      calledUrls.push(String(input));
      return makeFakeGlbResponse(404);
    }) as unknown as typeof fetch;

    const res = await loadPokemonAsset(130, {
      finish: 'normal',
      activeMatch: true,
      allowRemoteFetch: true,
      cache,
      gpuPool,
      fetchImpl,
    });

    expect(res.kind).toBe('2d');
    expect(calledUrls.some((url) => url.includes('raw.githubusercontent.com'))).toBe(false);
  });

  it('never fetches or throws when loadPokemonAsset or preloadPokemonAssets receives dexId <= 0', async () => {
    const cache = new AssetCacheStore({ disableIndexedDB: true });
    const gpuPool = new GpuResourcePool();
    const fetchImpl = vi.fn(async () => makeFakeGlbResponse(200)) as unknown as typeof fetch;

    const loaded = await loadPokemonAsset(0, {
      finish: 'golden',
      activeMatch: false,
      allowRemoteFetch: true,
      cache,
      gpuPool,
      fetchImpl,
    });
    expect(loaded.kind).toBe('2d');
    expect(loaded.artworkUrl).toBe('');
    expect(loaded.spriteUrl).toBe('');

    const preloaded = await preloadPokemonAssets([0, -1], {
      includeShiny: true,
      cache,
      fetchImpl,
    });
    expect(preloaded).toEqual({ cached: 0, failed: 0 });
    expect(fetchImpl).not.toHaveBeenCalled();
  });
});

describe('GPU Refcounting, Disposal & LRU Cache', () => {
  it('disposeAsset decrements GPU refcount and calls .dispose() on geometries, materials, and textures at 0', async () => {
    const cache = new AssetCacheStore({ disableIndexedDB: true });
    const gpuPool = new GpuResourcePool();
    const { group, geometry, material, texture } = createMockThreeModel();

    const geoDispose = vi.spyOn(geometry, 'dispose');
    const matDispose = vi.spyOn(material, 'dispose');
    const texDispose = vi.spyOn(texture, 'dispose');

    const fetchImpl = vi.fn(async () => makeFakeGlbResponse(200)) as unknown as typeof fetch;

    const first = await loadPokemonAsset(3, {
      finish: 'normal',
      cache,
      gpuPool,
      fetchImpl,
      parseGlb: async () => group,
    });
    const second = await loadPokemonAsset(3, {
      finish: 'normal',
      cache,
      gpuPool,
      fetchImpl,
      parseGlb: async () => group,
    });

    expect(first.kind).toBe('3d');
    expect(second.kind).toBe('3d');
    expect(gpuPool.getRefCount(first.key)).toBe(2);

    const release1 = disposeAsset(first.key, gpuPool);
    expect(release1.disposed).toBe(false);
    expect(release1.remainingRefCount).toBe(1);
    expect(geoDispose).not.toHaveBeenCalled();

    const release2 = disposeAsset(first.key, gpuPool);
    expect(release2.disposed).toBe(true);
    expect(release2.remainingRefCount).toBe(0);
    expect(release2.disposedCounts).toEqual({ geometries: 1, materials: 1, textures: 1 });
    expect(geoDispose).toHaveBeenCalledTimes(1);
    expect(matDispose).toHaveBeenCalledTimes(1);
    expect(texDispose).toHaveBeenCalledTimes(1);
    expect(getAssetLoaderStats(gpuPool, cache).gpu.activeKeys).toBe(0);
  });

  it('AssetCacheStore enforces LRU eviction and preserves ETag/hash metadata', async () => {
    const cache = new AssetCacheStore({
      disableIndexedDB: true,
      maxEntries: 2,
      maxBytes: 1024,
    });

    const bufA = new Uint8Array([1, 2, 3, 4]).buffer;
    const bufB = new Uint8Array([5, 6, 7, 8]).buffer;
    const bufC = new Uint8Array([9, 10, 11, 12]).buffer;

    await cache.set('/a.glb', bufA, { etag: '"etag-a"' });
    await cache.set('/b.glb', bufB, { etag: '"etag-b"' });
    // Touch /a.glb so /b.glb becomes LRU
    const hitA = await cache.get('/a.glb');
    expect(hitA?.etag).toBe('"etag-a"');
    expect(hitA?.hash.length).toBeGreaterThan(0);

    await cache.set('/c.glb', bufC, { etag: '"etag-c"' });

    expect(await cache.has('/a.glb')).toBe(true);
    expect(await cache.has('/b.glb')).toBe(false);
    expect(await cache.has('/c.glb')).toBe(true);
    expect(cache.stats().evictions).toBe(1);
  });

  it('preloadPokemonAssets warms cache outside active match for zero-fetch in-match reuse', async () => {
    const cache = new AssetCacheStore({ disableIndexedDB: true });
    const gpuPool = new GpuResourcePool();
    const { group } = createMockThreeModel();

    const preloadFetch = vi.fn(async () => makeFakeGlbResponse(200)) as unknown as typeof fetch;
    const summary = await preloadPokemonAssets([25], {
      includeShiny: false,
      cache,
      fetchImpl: preloadFetch,
    });
    expect(summary.cached).toBe(1);

    const matchFetch = vi.fn(async () => {
      throw new Error('should not hit network during active match when cached');
    }) as unknown as typeof fetch;

    const loaded = await loadPokemonAsset(25, {
      finish: 'normal',
      activeMatch: true,
      cache,
      gpuPool,
      fetchImpl: matchFetch,
      parseGlb: async () => group,
    });

    expect(loaded.kind).toBe('3d');
    expect(loaded.fromCache).toBe(true);
    expect(matchFetch).not.toHaveBeenCalled();
  });
});

describe('Local Draco Decoder Bundle', () => {
  it('configures singleton DRACOLoader to local /draco/ path and bundles decoder files on disk', async () => {
    expect(LOCAL_DRACO_DECODER_PATH).toBe('/draco/');
    const loader1 = getSharedDracoLoader();
    const loader2 = getSharedDracoLoader();
    expect(loader1).toBe(loader2);
    expect((loader1 as unknown as { decoderPath: string }).decoderPath).toBe('/draco/');

    // Dynamic node built-in import keeps strict browser tsconfig clean without @types/node
    const fsMod = (await import(/* @vite-ignore */ 'node:' + 'fs')) as {
      existsSync: (p: string) => boolean;
      statSync: (p: string) => { size: number };
    };
    const pathMod = (await import(/* @vite-ignore */ 'node:' + 'path')) as {
      resolve: (...parts: string[]) => string;
      dirname: (p: string) => string;
    };
    const urlMod = (await import(/* @vite-ignore */ 'node:' + 'url')) as {
      fileURLToPath: (u: string) => string;
    };

    const currentDir = pathMod.dirname(urlMod.fileURLToPath(import.meta.url));
    const dracoDir = pathMod.resolve(currentDir, '../../public/draco');
    const requiredFiles = ['draco_decoder.wasm', 'draco_decoder.js', 'draco_wasm_wrapper.js'];

    for (const file of requiredFiles) {
      const fullPath = pathMod.resolve(dracoDir, file);
      expect(fsMod.existsSync(fullPath)).toBe(true);
      expect(fsMod.statSync(fullPath).size).toBeGreaterThan(1024);
    }

    // Also verify every non-minion collectible card has its painted move artwork `.webp` on disk.
    const catalogRaw = (await import('./cardCatalog.json')).default as Array<{
      cardId: string;
      kind: string;
    }>;
    const movesDir = pathMod.resolve(currentDir, '../../public/ui/moves');
    const nonMinions = catalogRaw.filter((c) => c.kind !== 'Minion');
    expect(nonMinions.length).toBe(79);
    for (const card of nonMinions) {
      const artPath = pathMod.resolve(movesDir, `${card.cardId}.webp`);
      expect(fsMod.existsSync(artPath), `missing move artwork ${card.cardId}.webp`).toBe(true);
      expect(fsMod.statSync(artPath).size).toBeGreaterThan(1024);
    }
  });
});
