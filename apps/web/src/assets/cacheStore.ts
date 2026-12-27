/**
 * IndexedDB + Cache API LRU asset store with ETag/hash metadata.
 * Gracefully falls back to an in-memory LRU map in non-browser / Vitest environments.
 */

export interface CachedAssetEntry {
  key: string;
  data: ArrayBuffer;
  etag?: string | null;
  hash: string;
  contentType?: string;
  bytes: number;
  lastAccessedAt: number;
}

export interface CacheStoreOptions {
  dbName?: string;
  storeName?: string;
  cacheApiName?: string;
  maxBytes?: number;
  maxEntries?: number;
  disableIndexedDB?: boolean;
}

export interface CacheStoreStats {
  backend: 'indexeddb' | 'memory';
  entries: number;
  totalBytes: number;
  maxBytes: number;
  maxEntries: number;
  hits: number;
  misses: number;
  evictions: number;
}

const DEFAULT_DB_NAME = 'pokestone-asset-cache';
const DEFAULT_STORE_NAME = 'assets';
const DEFAULT_CACHE_API_NAME = 'pokestone-assets-v1';
const DEFAULT_MAX_BYTES = 128 * 1024 * 1024; // 128 MB
const DEFAULT_MAX_ENTRIES = 256;

export async function computeContentHash(buffer: ArrayBuffer): Promise<string> {
  if (typeof globalThis.crypto !== 'undefined' && globalThis.crypto.subtle) {
    try {
      const digest = await globalThis.crypto.subtle.digest('SHA-256', buffer);
      return Array.from(new Uint8Array(digest))
        .map((b) => b.toString(16).padStart(2, '0'))
        .join('');
    } catch {
      // Fall through to deterministic FNV-1a hash
    }
  }

  const bytes = new Uint8Array(buffer);
  let hash = 0x811c9dc5;
  for (let i = 0; i < bytes.length; i++) {
    hash ^= bytes[i];
    hash = Math.imul(hash, 0x01000193);
  }
  return `fnv1a-${(hash >>> 0).toString(16).padStart(8, '0')}`;
}

export class AssetCacheStore {
  private readonly dbName: string;
  private readonly storeName: string;
  private readonly cacheApiName: string;
  private readonly maxBytes: number;
  private readonly maxEntries: number;
  private readonly disableIndexedDB: boolean;

  private readonly memoryLru = new Map<string, CachedAssetEntry>();
  private dbPromise: Promise<IDBDatabase | null> | null = null;
  private backend: 'indexeddb' | 'memory' = 'memory';

  private totalBytes = 0;
  private hits = 0;
  private misses = 0;
  private evictions = 0;

  constructor(options: CacheStoreOptions = {}) {
    this.dbName = options.dbName ?? DEFAULT_DB_NAME;
    this.storeName = options.storeName ?? DEFAULT_STORE_NAME;
    this.cacheApiName = options.cacheApiName ?? DEFAULT_CACHE_API_NAME;
    this.maxBytes = options.maxBytes ?? DEFAULT_MAX_BYTES;
    this.maxEntries = options.maxEntries ?? DEFAULT_MAX_ENTRIES;
    this.disableIndexedDB = options.disableIndexedDB ?? false;
  }

  private async openDb(): Promise<IDBDatabase | null> {
    if (this.disableIndexedDB || typeof globalThis.indexedDB === 'undefined') {
      this.backend = 'memory';
      return null;
    }

    if (!this.dbPromise) {
      this.dbPromise = new Promise<IDBDatabase | null>((resolve) => {
        try {
          const req = globalThis.indexedDB.open(this.dbName, 1);
          req.onupgradeneeded = () => {
            const db = req.result;
            if (!db.objectStoreNames.contains(this.storeName)) {
              const store = db.createObjectStore(this.storeName, { keyPath: 'key' });
              store.createIndex('lastAccessedAt', 'lastAccessedAt', { unique: false });
            }
          };
          req.onsuccess = () => {
            this.backend = 'indexeddb';
            resolve(req.result);
          };
          req.onerror = () => {
            this.backend = 'memory';
            resolve(null);
          };
        } catch {
          this.backend = 'memory';
          resolve(null);
        }
      });
    }

    return this.dbPromise;
  }

  private touchMemoryEntry(key: string, entry: CachedAssetEntry): void {
    const existing = this.memoryLru.get(key);
    if (existing) {
      this.totalBytes -= existing.bytes;
      this.memoryLru.delete(key);
    }
    this.memoryLru.set(key, entry);
    this.totalBytes += entry.bytes;
  }

  private evictMemoryIfNeeded(): string[] {
    const evictedKeys: string[] = [];
    while (
      this.memoryLru.size > 0 &&
      (this.totalBytes > this.maxBytes || this.memoryLru.size > this.maxEntries)
    ) {
      const oldestKey = this.memoryLru.keys().next().value;
      if (oldestKey === undefined) break;
      const oldest = this.memoryLru.get(oldestKey);
      this.memoryLru.delete(oldestKey);
      if (oldest) {
        this.totalBytes -= oldest.bytes;
      }
      this.evictions++;
      evictedKeys.push(oldestKey);
    }
    return evictedKeys;
  }

  private async idbGet(db: IDBDatabase, key: string): Promise<CachedAssetEntry | null> {
    return new Promise((resolve) => {
      try {
        const tx = db.transaction(this.storeName, 'readonly');
        const req = tx.objectStore(this.storeName).get(key);
        req.onsuccess = () => resolve((req.result as CachedAssetEntry | undefined) ?? null);
        req.onerror = () => resolve(null);
      } catch {
        resolve(null);
      }
    });
  }

  private async idbPut(db: IDBDatabase, entry: CachedAssetEntry): Promise<void> {
    return new Promise((resolve) => {
      try {
        const tx = db.transaction(this.storeName, 'readwrite');
        tx.objectStore(this.storeName).put(entry);
        tx.oncomplete = () => resolve();
        tx.onerror = () => resolve();
      } catch {
        resolve();
      }
    });
  }

  private async idbDelete(db: IDBDatabase, key: string): Promise<void> {
    return new Promise((resolve) => {
      try {
        const tx = db.transaction(this.storeName, 'readwrite');
        tx.objectStore(this.storeName).delete(key);
        tx.oncomplete = () => resolve();
        tx.onerror = () => resolve();
      } catch {
        resolve();
      }
    });
  }

  private async idbClear(db: IDBDatabase): Promise<void> {
    return new Promise((resolve) => {
      try {
        const tx = db.transaction(this.storeName, 'readwrite');
        tx.objectStore(this.storeName).clear();
        tx.oncomplete = () => resolve();
        tx.onerror = () => resolve();
      } catch {
        resolve();
      }
    });
  }

  private async mirrorToCacheApi(entry: CachedAssetEntry): Promise<void> {
    if (typeof globalThis.caches === 'undefined' || typeof Response === 'undefined') {
      return;
    }
    if (!entry.key.startsWith('/') && !entry.key.startsWith('http://') && !entry.key.startsWith('https://')) {
      return;
    }
    try {
      const cache = await globalThis.caches.open(this.cacheApiName);
      const headers = new Headers();
      if (entry.contentType) headers.set('Content-Type', entry.contentType);
      if (entry.etag) headers.set('ETag', entry.etag);
      headers.set('X-Pokestone-Hash', entry.hash);
      await cache.put(entry.key, new Response(entry.data.slice(0), { headers }));
    } catch {
      // Cache API may be unavailable or quota-limited; IndexedDB/memory remain authoritative.
    }
  }

  private async readFromCacheApi(key: string): Promise<CachedAssetEntry | null> {
    if (typeof globalThis.caches === 'undefined') {
      return null;
    }
    if (!key.startsWith('/') && !key.startsWith('http://') && !key.startsWith('https://')) {
      return null;
    }
    try {
      const cache = await globalThis.caches.open(this.cacheApiName);
      const res = await cache.match(key);
      if (!res) return null;
      const data = await res.arrayBuffer();
      const hash = res.headers.get('X-Pokestone-Hash') ?? (await computeContentHash(data));
      return {
        key,
        data,
        etag: res.headers.get('ETag'),
        hash,
        contentType: res.headers.get('Content-Type') ?? undefined,
        bytes: data.byteLength,
        lastAccessedAt: Date.now(),
      };
    } catch {
      return null;
    }
  }

  async get(key: string): Promise<CachedAssetEntry | null> {
    const now = Date.now();
    const memHit = this.memoryLru.get(key);
    if (memHit) {
      memHit.lastAccessedAt = now;
      this.touchMemoryEntry(key, memHit);
      this.hits++;
      return memHit;
    }

    const db = await this.openDb();
    if (db) {
      const idbHit = await this.idbGet(db, key);
      if (idbHit) {
        idbHit.lastAccessedAt = now;
        this.touchMemoryEntry(key, idbHit);
        this.evictMemoryIfNeeded();
        void this.idbPut(db, idbHit);
        this.hits++;
        return idbHit;
      }
    }

    const cacheApiHit = await this.readFromCacheApi(key);
    if (cacheApiHit) {
      this.touchMemoryEntry(key, cacheApiHit);
      this.evictMemoryIfNeeded();
      if (db) {
        void this.idbPut(db, cacheApiHit);
      }
      this.hits++;
      return cacheApiHit;
    }

    this.misses++;
    return null;
  }

  async set(
    key: string,
    data: ArrayBuffer,
    meta: { etag?: string | null; hash?: string; contentType?: string } = {},
  ): Promise<CachedAssetEntry> {
    const hash = meta.hash ?? (await computeContentHash(data));
    const entry: CachedAssetEntry = {
      key,
      data,
      etag: meta.etag ?? null,
      hash,
      contentType: meta.contentType,
      bytes: data.byteLength,
      lastAccessedAt: Date.now(),
    };

    this.touchMemoryEntry(key, entry);
    const evicted = this.evictMemoryIfNeeded();

    const db = await this.openDb();
    if (db) {
      await this.idbPut(db, entry);
      for (const evictedKey of evicted) {
        await this.idbDelete(db, evictedKey);
      }
    }

    await this.mirrorToCacheApi(entry);
    return entry;
  }

  async has(key: string): Promise<boolean> {
    if (this.memoryLru.has(key)) {
      return true;
    }
    const found = await this.get(key);
    return found !== null;
  }

  async delete(key: string): Promise<boolean> {
    const existing = this.memoryLru.get(key);
    const deletedFromMem = this.memoryLru.delete(key);
    if (existing) {
      this.totalBytes -= existing.bytes;
    }
    const db = await this.openDb();
    if (db) {
      await this.idbDelete(db, key);
    }
    return deletedFromMem;
  }

  async clear(): Promise<void> {
    this.memoryLru.clear();
    this.totalBytes = 0;
    const db = await this.openDb();
    if (db) {
      await this.idbClear(db);
    }
  }

  keys(): string[] {
    return Array.from(this.memoryLru.keys());
  }

  stats(): CacheStoreStats {
    return {
      backend: this.backend,
      entries: this.memoryLru.size,
      totalBytes: this.totalBytes,
      maxBytes: this.maxBytes,
      maxEntries: this.maxEntries,
      hits: this.hits,
      misses: this.misses,
      evictions: this.evictions,
    };
  }
}

export const defaultAssetCache = new AssetCacheStore();
