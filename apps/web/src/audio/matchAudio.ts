/**
 * Zero-external-file WebAudio synthesizer for Pokestone SFX & procedural BGM.
 * Routes BGM and SFX through dedicated gain buses (+ optional master compressor),
 * automatically unlocks AudioContext on the first user gesture, and gracefully
 * no-ops in headless browsers or environments without AudioContext.
 */

import type { PokemonType, Rarity } from '../assets/manifest';
import type { BoardThemeId } from '../boards/boardThemes';
import {
  BgmSequencer,
  type BattleIntensity,
  type BgmAudioContext,
  type BgmOptions,
  type BgmTrack,
} from './bgmSequencer';

export type { BattleIntensity, BgmOptions, BgmTrack } from './bgmSequencer';

export type MatchSfxKind =
  | 'cardFlip'
  | 'cardDraw'
  | 'cardPickup'
  | 'cardPlay'
  | 'cardBurn'
  | 'spellCast'
  | 'summonThud'
  | 'targetSelect'
  | 'attackLunge'
  | 'attackHit'
  | 'superEffective'
  | 'notVeryEffective'
  | 'immune'
  | 'typeBurstArm'
  | 'typeBurstDisarm'
  | 'typeGuardActivate'
  | 'typeGuardBlock'
  | 'typeChange'
  | 'inverseRoom'
  | 'heroPower'
  | 'heal'
  | 'shieldBreak'
  | 'evolve'
  | 'abilityTrigger'
  | 'deathrattle'
  | 'minionDeath'
  | 'secretTrigger'
  | 'weaponEquip'
  | 'weaponBreak'
  | 'fatigue'
  | 'choiceOpen'
  | 'turnStart'
  | 'endTurn'
  | 'ropeTick'
  | 'toyInteract'
  | 'matchStart'
  | 'heroExplosion'
  | 'victory'
  | 'draw'
  | 'defeat'
  | 'legendaryEntrance'
  | 'uiClick'
  | 'uiSelect'
  | 'uiError'
  | 'coinClink'
  | 'deckAdd'
  | 'deckRemove'
  | 'deckSave'
  | 'packGrab'
  | 'packCharge'
  | 'packBurst'
  | 'packRevealRare'
  | 'packRevealEpic'
  | 'packRevealLegendary'
  | 'packRevealGolden'
  | 'packClaim';

export interface AudioGainNodeLike {
  gain: {
    value?: number;
    setValueAtTime: (value: number, startTime: number) => void;
    exponentialRampToValueAtTime?: (value: number, endTime: number) => void;
    linearRampToValueAtTime?: (value: number, endTime: number) => void;
    cancelScheduledValues?: (cancelTime: number) => void;
    setTargetAtTime?: (target: number, startTime: number, timeConstant: number) => void;
  };
  connect: (dest: unknown) => void;
}

export interface AudioContextLike extends BgmAudioContext {
  readonly destination: unknown;
  resume?: () => Promise<void> | void;
  createGain: () => AudioGainNodeLike;
  createBuffer?: (numOfChannels: number, length: number, sampleRate: number) => AudioBuffer;
  createDynamicsCompressor?: () => {
    threshold?: { setValueAtTime: (v: number, t: number) => void };
    knee?: { setValueAtTime: (v: number, t: number) => void };
    ratio?: { setValueAtTime: (v: number, t: number) => void };
    attack?: { setValueAtTime: (v: number, t: number) => void };
    release?: { setValueAtTime: (v: number, t: number) => void };
    connect: (dest: unknown) => void;
  };
}

export type AudioContextFactory = () => AudioContextLike | null;

export interface AudioSettings {
  muted: boolean;
  bgmVolume: number;
  sfxVolume: number;
}

export const AUDIO_STORAGE_KEY = 'pokestone.audio';
const DEFAULT_BGM_VOLUME = 0.55;
const DEFAULT_SFX_VOLUME = 0.85;
// Keep BGM comfortable behind punchy SFX at 100% slider.
const BGM_BUS_SCALE = 0.42;
const SFX_BUS_SCALE = 0.92;

function clamp01(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.min(1, Math.max(0, value));
}

function defaultAudioContextFactory(): AudioContextLike | null {
  if (typeof window === 'undefined') return null;
  const w = window as unknown as {
    AudioContext?: new () => AudioContextLike;
    webkitAudioContext?: new () => AudioContextLike;
  };
  const Ctor = w.AudioContext ?? w.webkitAudioContext;
  if (!Ctor) return null;
  try {
    return new Ctor();
  } catch {
    return null;
  }
}

function loadPersistedSettings(): Partial<AudioSettings> {
  if (typeof window === 'undefined') return {};
  try {
    const raw = window.localStorage.getItem(AUDIO_STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as Partial<AudioSettings>;
    const result: Partial<AudioSettings> = {};
    if (typeof parsed.muted === 'boolean') result.muted = parsed.muted;
    if (typeof parsed.bgmVolume === 'number') result.bgmVolume = clamp01(parsed.bgmVolume);
    if (typeof parsed.sfxVolume === 'number') result.sfxVolume = clamp01(parsed.sfxVolume);
    return result;
  } catch {
    return {};
  }
}

function savePersistedSettings(settings: AudioSettings): void {
  if (typeof window === 'undefined') return;
  try {
    window.localStorage.setItem(AUDIO_STORAGE_KEY, JSON.stringify(settings));
  } catch {
    // Ignore storage failures in private browsing or restricted sandboxes.
  }
}

interface ToneOpts {
  offset: number;
  duration: number;
  startFreq: number;
  endFreq?: number;
  peakGain: number;
  wave: OscillatorType;
  attack?: number;
  cutoffStart?: number;
  cutoffEnd?: number;
  detune?: number;
}

interface NoiseOpts {
  offset: number;
  duration: number;
  peakGain: number;
  filterType?: BiquadFilterType;
  freqStart?: number;
  freqEnd?: number;
  q?: number;
  attack?: number;
}

const TYPE_SPELL_PITCH: Partial<Record<PokemonType, number>> = {
  Fire: 280,
  Water: 420,
  Electric: 780,
  Grass: 380,
  Ice: 920,
  Psychic: 620,
  Ghost: 250,
  Dragon: 210,
  Dark: 190,
  Steel: 540,
  Fairy: 740,
  Rock: 170,
  Ground: 160,
  Fighting: 240,
  Poison: 310,
  Flying: 520,
  Bug: 460,
  Normal: 400,
};

const BOARD_TOY_HZ: Record<BoardThemeId, number> = {
  'saffron-psychic-gym': 698.46,
  'pewter-rock-arena': 220,
  'cinnabar-volcano-caldera': 196,
  'vermilion-power-plant': 880,
  'laverre-fairy-garden': 783.99,
  'celadon-rocket-hideout': 349.23,
  'cerulean-water-stadium': 587.33,
  'lavender-pokemon-tower': 523.25,
  'viridian-ancient-forest': 440,
};

export interface MatchAudioOptions {
  factory?: AudioContextFactory;
  initialMuted?: boolean;
  initialBgmVolume?: number;
  initialSfxVolume?: number;
  persist?: boolean;
  autoUnlock?: boolean;
}

export class MatchAudioEngine {
  private ctx: AudioContextLike | null = null;
  private masterGain: AudioGainNodeLike | null = null;
  private bgmGain: AudioGainNodeLike | null = null;
  private sfxGain: AudioGainNodeLike | null = null;
  private noiseBuffer: AudioBuffer | null = null;

  private muted: boolean;
  private bgmVolume: number;
  private sfxVolume: number;
  private readonly persist: boolean;
  private readonly factory: AudioContextFactory;
  private readonly sequencer = new BgmSequencer();
  private listeners = new Set<() => void>();

  private desiredBgm: { track: BgmTrack; options?: BgmOptions } | null = null;
  private hiddenByVisibility = false;
  private duckTimer: ReturnType<typeof setTimeout> | null = null;
  private isDucked = false;
  private unlockCleanup: (() => void) | null = null;
  private visibilityCleanup: (() => void) | null = null;

  constructor(options?: MatchAudioOptions) {
    const isCustomFactory = Boolean(options?.factory);
    this.factory = options?.factory ?? defaultAudioContextFactory;
    this.persist = options?.persist ?? !isCustomFactory;

    const saved = this.persist ? loadPersistedSettings() : {};
    this.muted = options?.initialMuted ?? saved.muted ?? false;
    this.bgmVolume = clamp01(options?.initialBgmVolume ?? saved.bgmVolume ?? DEFAULT_BGM_VOLUME);
    this.sfxVolume = clamp01(options?.initialSfxVolume ?? saved.sfxVolume ?? DEFAULT_SFX_VOLUME);

    const enableAutoUnlock = options?.autoUnlock ?? !isCustomFactory;
    if (enableAutoUnlock && typeof window !== 'undefined') {
      this.attachBrowserLifecycle();
    }
  }

  isMuted(): boolean {
    return this.muted;
  }

  getBgmVolume(): number {
    return this.bgmVolume;
  }

  getSfxVolume(): number {
    return this.sfxVolume;
  }

  getSettings(): AudioSettings {
    return {
      muted: this.muted,
      bgmVolume: this.bgmVolume,
      sfxVolume: this.sfxVolume,
    };
  }

  getActiveBgm(): BgmTrack | null {
    return this.sequencer.getTrack();
  }

  getDesiredBgm(): BgmTrack | null {
    return this.desiredBgm?.track ?? null;
  }

  setMuted(nextMuted: boolean): void {
    if (this.muted === nextMuted) return;
    this.muted = nextMuted;
    if (this.persist) savePersistedSettings(this.getSettings());
    this.applyBusGains(true);
    if (this.muted) {
      this.sequencer.stop();
    } else {
      this.syncBgmPlayback();
    }
    this.notify();
  }

  toggleMute(): boolean {
    this.setMuted(!this.muted);
    return this.muted;
  }

  setBgmVolume(volume: number): void {
    const next = clamp01(volume);
    if (Math.abs(next - this.bgmVolume) < 0.001) return;
    this.bgmVolume = next;
    if (next > 0 && this.muted && this.sfxVolume === 0) {
      this.muted = false;
    }
    if (this.persist) savePersistedSettings(this.getSettings());
    this.applyBusGains(true);
    if (this.bgmVolume <= 0.001) {
      this.sequencer.stop();
    } else {
      this.syncBgmPlayback();
    }
    this.notify();
  }

  setSfxVolume(volume: number): void {
    const next = clamp01(volume);
    if (Math.abs(next - this.sfxVolume) < 0.001) return;
    this.sfxVolume = next;
    if (this.persist) savePersistedSettings(this.getSettings());
    this.applyBusGains(true);
    this.notify();
  }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  /**
   * Explicitly unlock/resume WebAudio inside a user gesture handler and start any queued BGM.
   */
  unlock(): boolean {
    if (this.muted) return false;
    const ctx = this.ensureContext();
    if (!ctx) return false;
    this.syncBgmPlayback();
    return true;
  }

  /**
   * Select the active BGM scene. If AudioContext is currently suspended (awaiting user gesture),
   * the request is remembered and starts automatically upon unlock.
   */
  setBgm(track: BgmTrack | null, options?: BgmOptions): boolean {
    if (track === null) {
      this.stopBgm();
      return false;
    }
    this.desiredBgm = {
      track,
      options: {
        boardTheme: options?.boardTheme ?? this.desiredBgm?.options?.boardTheme,
        intensity: options?.intensity ?? this.desiredBgm?.options?.intensity ?? 'normal',
      },
    };
    return this.syncBgmPlayback();
  }

  setBattleIntensity(high: boolean): void {
    const next: BattleIntensity = high ? 'high' : 'normal';
    if (this.desiredBgm?.track === 'battle') {
      this.desiredBgm = {
        track: 'battle',
        options: { ...this.desiredBgm.options, intensity: next },
      };
    }
    this.sequencer.setIntensity(next);
  }

  stopBgm(): void {
    this.desiredBgm = null;
    this.sequencer.stop();
    this.clearDuck();
    if (this.bgmGain && this.ctx) {
      try {
        const now = this.ctx.currentTime;
        this.bgmGain.gain.cancelScheduledValues?.(now);
        if (typeof this.bgmGain.gain.setTargetAtTime === 'function') {
          this.bgmGain.gain.setTargetAtTime(0.0001, now, 0.04);
        } else {
          this.bgmGain.gain.setValueAtTime(0.0001, now);
        }
      } catch {
        // Ignore gain fade errors on minimal mocks.
      }
    }
  }

  dispose(): void {
    this.stopBgm();
    this.unlockCleanup?.();
    this.unlockCleanup = null;
    this.visibilityCleanup?.();
    this.visibilityCleanup = null;
    this.listeners.clear();
  }

  private notify(): void {
    for (const listener of this.listeners) {
      listener();
    }
  }

  private attachBrowserLifecycle(): void {
    const onGesture = () => {
      const ctx = this.ensureContext();
      if (!ctx) return;
      if (ctx.state === 'suspended' && typeof ctx.resume === 'function') {
        try {
          const maybePromise = ctx.resume();
          if (maybePromise && typeof (maybePromise as Promise<void>).then === 'function') {
            void (maybePromise as Promise<void>)
              .then(() => {
                this.syncBgmPlayback();
                if (this.ctx?.state === 'running' && this.unlockCleanup) {
                  this.unlockCleanup();
                  this.unlockCleanup = null;
                }
              })
              .catch(() => {});
          }
        } catch {
          // Ignore resume errors.
        }
      }
      this.syncBgmPlayback();
      if (ctx.state === 'running' && this.unlockCleanup) {
        this.unlockCleanup();
        this.unlockCleanup = null;
      }
    };

    const events = ['pointerdown', 'keydown', 'touchstart', 'click'] as const;
    for (const ev of events) {
      window.addEventListener(ev, onGesture, { passive: true, capture: true });
    }
    this.unlockCleanup = () => {
      for (const ev of events) {
        window.removeEventListener(ev, onGesture, true);
      }
    };

    if (typeof document !== 'undefined') {
      const onVisibility = () => {
        this.hiddenByVisibility = document.hidden;
        if (this.hiddenByVisibility) {
          this.sequencer.stop();
        } else {
          this.syncBgmPlayback();
        }
      };
      document.addEventListener('visibilitychange', onVisibility);
      this.visibilityCleanup = () => {
        document.removeEventListener('visibilitychange', onVisibility);
      };
    }
  }

  private ensureContext(): AudioContextLike | null {
    if (this.muted) return null;
    if (!this.ctx) {
      this.ctx = this.factory();
      if (this.ctx) {
        this.setupBuses(this.ctx);
      }
    }
    if (!this.ctx) return null;
    if (this.ctx.state === 'suspended' && typeof this.ctx.resume === 'function') {
      try {
        const res = this.ctx.resume();
        if (res && typeof (res as Promise<void>).then === 'function') {
          void (res as Promise<void>)
            .then(() => {
              this.syncBgmPlayback();
            })
            .catch(() => {});
        }
      } catch {
        // Ignore autoplay resume errors in headless or restricted contexts.
      }
    }
    return this.ctx;
  }

  private setupBuses(ctx: AudioContextLike): void {
    try {
      const master = ctx.createGain();
      const bgm = ctx.createGain();
      const sfx = ctx.createGain();

      if (typeof ctx.createDynamicsCompressor === 'function') {
        const comp = ctx.createDynamicsCompressor();
        comp.threshold?.setValueAtTime(-16, ctx.currentTime);
        comp.knee?.setValueAtTime(18, ctx.currentTime);
        comp.ratio?.setValueAtTime(4, ctx.currentTime);
        comp.attack?.setValueAtTime(0.006, ctx.currentTime);
        comp.release?.setValueAtTime(0.18, ctx.currentTime);
        master.connect(comp);
        comp.connect(ctx.destination);
      } else {
        master.connect(ctx.destination);
      }

      bgm.connect(master);
      sfx.connect(master);

      this.masterGain = master;
      this.bgmGain = bgm;
      this.sfxGain = sfx;
      this.applyBusGains(false);
    } catch {
      this.masterGain = null;
      this.bgmGain = null;
      this.sfxGain = null;
    }
  }

  private applyBusGains(smooth: boolean): void {
    const ctx = this.ctx;
    if (!ctx) return;
    const now = ctx.currentTime;
    const setGain = (node: AudioGainNodeLike | null, target: number) => {
      if (!node) return;
      try {
        if (smooth && typeof node.gain.setTargetAtTime === 'function') {
          node.gain.setTargetAtTime(target, now, 0.045);
        } else {
          node.gain.setValueAtTime(target, now);
        }
      } catch {
        // Ignore gain automation failures on minimal mocks.
      }
    };

    const duckMul = this.isDucked ? 0.22 : 1;
    setGain(this.masterGain, this.muted ? 0 : 1);
    setGain(this.bgmGain, this.muted ? 0 : this.bgmVolume * BGM_BUS_SCALE * duckMul);
    setGain(this.sfxGain, this.muted ? 0 : this.sfxVolume * SFX_BUS_SCALE);
  }

  private syncBgmPlayback(): boolean {
    if (this.muted || this.bgmVolume <= 0.001 || this.hiddenByVisibility || !this.desiredBgm) {
      this.sequencer.stop();
      return false;
    }
    const ctx = this.ensureContext();
    if (!ctx) return false;
    if (ctx.state === 'suspended' || ctx.state === 'closed') {
      return false;
    }
    const dest = this.bgmGain ?? ctx.destination;
    // Brief smooth fade-in when starting or switching tracks so transitions never click
    const switching =
      !this.sequencer.isRunning() ||
      this.sequencer.getTrack() !== this.desiredBgm.track ||
      (this.desiredBgm.track === 'battle' &&
        this.desiredBgm.options?.boardTheme !== undefined &&
        this.sequencer.getBoardTheme() !== this.desiredBgm.options.boardTheme);
    if (switching && this.bgmGain) {
      try {
        const now = ctx.currentTime;
        const target = this.bgmVolume * BGM_BUS_SCALE * (this.isDucked ? 0.22 : 1);
        this.bgmGain.gain.cancelScheduledValues?.(now);
        this.bgmGain.gain.setValueAtTime(0.0001, now);
        if (typeof this.bgmGain.gain.linearRampToValueAtTime === 'function') {
          this.bgmGain.gain.linearRampToValueAtTime(target, now + 0.35);
        } else {
          this.applyBusGains(false);
        }
      } catch {
        // Fallback silently.
      }
    }
    return this.sequencer.start(
      ctx,
      dest,
      this.desiredBgm.track,
      this.desiredBgm.options,
      () => this.getNoiseBuffer(ctx),
    );
  }

  private duckBgm(durationMs: number): void {
    if (!this.bgmGain || !this.ctx || this.muted || this.bgmVolume <= 0.001) return;
    this.isDucked = true;
    this.applyBusGains(true);
    if (this.duckTimer !== null) {
      clearTimeout(this.duckTimer);
    }
    this.duckTimer = setTimeout(() => {
      this.duckTimer = null;
      this.isDucked = false;
      this.applyBusGains(true);
    }, durationMs);
  }

  private clearDuck(): void {
    if (this.duckTimer !== null) {
      clearTimeout(this.duckTimer);
      this.duckTimer = null;
    }
    if (this.isDucked) {
      this.isDucked = false;
      this.applyBusGains(true);
    }
  }

  private getNoiseBuffer(ctx: AudioContextLike): AudioBuffer | null {
    if (this.noiseBuffer) return this.noiseBuffer;
    if (typeof ctx.createBuffer !== 'function') return null;
    try {
      const rate = ctx.sampleRate ?? 44100;
      const length = Math.floor(rate * 1.5);
      const buffer = ctx.createBuffer(1, length, rate);
      const data = buffer.getChannelData(0);
      // Warm pink-tinted noise (less piercing than raw white noise)
      let b0 = 0;
      let b1 = 0;
      let b2 = 0;
      for (let i = 0; i < length; i += 1) {
        const white = Math.random() * 2 - 1;
        b0 = 0.997 * b0 + white * 0.029;
        b1 = 0.985 * b1 + white * 0.032;
        b2 = 0.95 * b2 + white * 0.048;
        data[i] = Math.max(-1, Math.min(1, (b0 + b1 + b2 + white * 0.18) * 1.9));
      }
      this.noiseBuffer = buffer;
      return buffer;
    } catch {
      return null;
    }
  }

  private sfxDestination(ctx: AudioContextLike): unknown {
    return this.sfxGain ?? ctx.destination;
  }

  private playTone(ctx: AudioContextLike, opts: ToneOpts): void {
    try {
      const start = ctx.currentTime + opts.offset;
      const duration = Math.max(0.02, opts.duration);
      const end = start + duration;
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = opts.wave;
      osc.frequency.setValueAtTime(Math.max(20, opts.startFreq), start);
      if (opts.detune && osc.detune) {
        osc.detune.setValueAtTime(opts.detune, start);
      }
      const endFreq = opts.endFreq ?? opts.startFreq;
      if (endFreq !== opts.startFreq && typeof osc.frequency.exponentialRampToValueAtTime === 'function') {
        osc.frequency.exponentialRampToValueAtTime(Math.max(20, endFreq), end);
      }

      const attack = Math.min(opts.attack ?? 0.014, duration * 0.35);
      gain.gain.setValueAtTime(0.0001, start);
      if (typeof gain.gain.linearRampToValueAtTime === 'function') {
        gain.gain.linearRampToValueAtTime(opts.peakGain, start + attack);
      } else {
        gain.gain.setValueAtTime(opts.peakGain, start + 0.005);
      }
      if (typeof gain.gain.exponentialRampToValueAtTime === 'function') {
        gain.gain.exponentialRampToValueAtTime(0.0001, end);
      }

      if (opts.cutoffStart && typeof ctx.createBiquadFilter === 'function') {
        const filter = ctx.createBiquadFilter();
        filter.type = 'lowpass';
        filter.Q.setValueAtTime(1.1, start);
        filter.frequency.setValueAtTime(opts.cutoffStart, start);
        if (
          opts.cutoffEnd &&
          opts.cutoffEnd !== opts.cutoffStart &&
          typeof filter.frequency.exponentialRampToValueAtTime === 'function'
        ) {
          filter.frequency.exponentialRampToValueAtTime(opts.cutoffEnd, end);
        }
        osc.connect(filter);
        filter.connect(gain);
      } else {
        osc.connect(gain);
      }

      gain.connect(this.sfxDestination(ctx));
      osc.start(start);
      osc.stop(end + 0.025);
    } catch {
      // Never throw on audio synthesis failures.
    }
  }

  private playNoise(ctx: AudioContextLike, opts: NoiseOpts): void {
    try {
      const buffer = this.getNoiseBuffer(ctx);
      if (!buffer || typeof ctx.createBufferSource !== 'function') return;
      const start = ctx.currentTime + opts.offset;
      const duration = Math.max(0.02, opts.duration);
      const end = start + duration;
      const src = ctx.createBufferSource();
      src.buffer = buffer;

      const gain = ctx.createGain();
      const attack = Math.min(opts.attack ?? 0.008, duration * 0.35);
      gain.gain.setValueAtTime(0.0001, start);
      if (typeof gain.gain.linearRampToValueAtTime === 'function') {
        gain.gain.linearRampToValueAtTime(opts.peakGain, start + attack);
      } else {
        gain.gain.setValueAtTime(opts.peakGain, start + 0.004);
      }
      if (typeof gain.gain.exponentialRampToValueAtTime === 'function') {
        gain.gain.exponentialRampToValueAtTime(0.0001, end);
      }

      if (typeof ctx.createBiquadFilter === 'function') {
        const filter = ctx.createBiquadFilter();
        filter.type = opts.filterType ?? 'bandpass';
        filter.Q.setValueAtTime(opts.q ?? 1.2, start);
        const fStart = opts.freqStart ?? 1600;
        filter.frequency.setValueAtTime(fStart, start);
        if (
          opts.freqEnd &&
          opts.freqEnd !== fStart &&
          typeof filter.frequency.exponentialRampToValueAtTime === 'function'
        ) {
          filter.frequency.exponentialRampToValueAtTime(opts.freqEnd, end);
        }
        src.connect(filter);
        filter.connect(gain);
      } else {
        src.connect(gain);
      }

      gain.connect(this.sfxDestination(ctx));
      src.start(start, Math.random() * 0.4, duration + 0.03);
      src.stop(end + 0.03);
    } catch {
      // Never throw on noise synthesis failures.
    }
  }

  private canPlaySfx(): AudioContextLike | null {
    if (this.muted || this.sfxVolume <= 0.001) return null;
    return this.ensureContext();
  }

  play(kind: MatchSfxKind): boolean {
    const ctx = this.canPlaySfx();
    if (!ctx) return false;

    switch (kind) {
      case 'uiClick':
        // Tactile carved-wood stone tap
        this.playTone(ctx, { offset: 0, duration: 0.055, startFreq: 320, endFreq: 190, peakGain: 0.16, wave: 'triangle', attack: 0.004 });
        this.playNoise(ctx, { offset: 0, duration: 0.03, peakGain: 0.09, filterType: 'bandpass', freqStart: 2200, freqEnd: 1100 });
        return true;

      case 'uiSelect':
        // Bright warm wood-chime selection
        this.playTone(ctx, { offset: 0, duration: 0.075, startFreq: 440, endFreq: 587.33, peakGain: 0.15, wave: 'triangle', attack: 0.005 });
        this.playTone(ctx, { offset: 0.03, duration: 0.09, startFreq: 659.25, peakGain: 0.11, wave: 'sine', attack: 0.008 });
        return true;

      case 'uiError':
        // Soft low wooden double-thud
        this.playTone(ctx, { offset: 0, duration: 0.11, startFreq: 195, endFreq: 145, peakGain: 0.22, wave: 'triangle', cutoffStart: 600 });
        this.playTone(ctx, { offset: 0.09, duration: 0.15, startFreq: 155, endFreq: 110, peakGain: 0.2, wave: 'triangle', cutoffStart: 500 });
        return true;

      case 'coinClink':
        // Crisp metallic gold coin shimmer
        this.playTone(ctx, { offset: 0, duration: 0.16, startFreq: 2093, endFreq: 2110, peakGain: 0.12, wave: 'sine', attack: 0.003 });
        this.playTone(ctx, { offset: 0.045, duration: 0.24, startFreq: 2637, endFreq: 2660, peakGain: 0.13, wave: 'sine', attack: 0.003 });
        this.playTone(ctx, { offset: 0.085, duration: 0.22, startFreq: 3136, peakGain: 0.08, wave: 'triangle', attack: 0.004 });
        return true;

      case 'deckAdd':
        // Snappy parchment card slide into ledger (upward)
        this.playNoise(ctx, { offset: 0, duration: 0.07, peakGain: 0.14, filterType: 'bandpass', freqStart: 1200, freqEnd: 3200 });
        this.playTone(ctx, { offset: 0.015, duration: 0.09, startFreq: 392, endFreq: 587.33, peakGain: 0.16, wave: 'triangle', attack: 0.005 });
        return true;

      case 'deckRemove':
        // Soft card pull out of ledger (downward)
        this.playNoise(ctx, { offset: 0, duration: 0.07, peakGain: 0.12, filterType: 'bandpass', freqStart: 2800, freqEnd: 900 });
        this.playTone(ctx, { offset: 0.01, duration: 0.09, startFreq: 494, endFreq: 311, peakGain: 0.14, wave: 'triangle', attack: 0.005 });
        return true;

      case 'deckSave':
        // Warm ledger-seal harmonic confirmation chord
        this.playTone(ctx, { offset: 0, duration: 0.18, startFreq: 392, peakGain: 0.16, wave: 'triangle', cutoffStart: 1800 });
        this.playTone(ctx, { offset: 0.07, duration: 0.2, startFreq: 493.88, peakGain: 0.16, wave: 'triangle', cutoffStart: 2000 });
        this.playTone(ctx, { offset: 0.14, duration: 0.34, startFreq: 587.33, peakGain: 0.18, wave: 'triangle', cutoffStart: 2200 });
        this.playTone(ctx, { offset: 0.14, duration: 0.36, startFreq: 783.99, peakGain: 0.12, wave: 'sine' });
        return true;

      case 'cardFlip':
        // Crisp card paper snap + quick pitch lift
        this.playNoise(ctx, { offset: 0, duration: 0.085, peakGain: 0.18, filterType: 'bandpass', freqStart: 1400, freqEnd: 3600, q: 1.5 });
        this.playTone(ctx, { offset: 0, duration: 0.085, startFreq: 420, endFreq: 760, peakGain: 0.14, wave: 'triangle', attack: 0.004 });
        this.playTone(ctx, { offset: 0.03, duration: 0.075, startFreq: 700, endFreq: 520, peakGain: 0.09, wave: 'sine', attack: 0.005 });
        return true;

      case 'cardDraw':
        // Airy deck slide swish
        this.playNoise(ctx, { offset: 0, duration: 0.11, peakGain: 0.17, filterType: 'bandpass', freqStart: 900, freqEnd: 2900, q: 1.1 });
        this.playTone(ctx, { offset: 0.02, duration: 0.075, startFreq: 340, endFreq: 520, peakGain: 0.08, wave: 'sine', attack: 0.01 });
        return true;

      case 'cardPickup':
        // Crisp soft card lift from hand
        this.playNoise(ctx, { offset: 0, duration: 0.075, peakGain: 0.14, filterType: 'bandpass', freqStart: 1300, freqEnd: 3100, q: 1.4 });
        this.playTone(ctx, { offset: 0, duration: 0.07, startFreq: 360, endFreq: 540, peakGain: 0.11, wave: 'triangle', attack: 0.004 });
        return true;

      case 'cardPlay':
        // Confident card snap onto the felt/stone table
        this.playNoise(ctx, { offset: 0, duration: 0.09, peakGain: 0.2, filterType: 'bandpass', freqStart: 1800, freqEnd: 800 });
        this.playTone(ctx, { offset: 0, duration: 0.1, startFreq: 260, endFreq: 480, peakGain: 0.16, wave: 'triangle', attack: 0.005 });
        return true;

      case 'cardBurn':
        // Fiery ash hiss when overdrawing a full hand
        this.playNoise(ctx, { offset: 0, duration: 0.34, peakGain: 0.24, filterType: 'bandpass', freqStart: 3600, freqEnd: 650, q: 1.1 });
        this.playTone(ctx, { offset: 0.02, duration: 0.28, startFreq: 280, endFreq: 95, peakGain: 0.18, wave: 'sawtooth', cutoffStart: 1200, cutoffEnd: 220 });
        return true;

      case 'targetSelect':
        // Crisp combat aim ready click
        this.playTone(ctx, { offset: 0, duration: 0.065, startFreq: 520, endFreq: 740, peakGain: 0.14, wave: 'triangle', attack: 0.003 });
        this.playNoise(ctx, { offset: 0, duration: 0.035, peakGain: 0.08, filterType: 'bandpass', freqStart: 2400, freqEnd: 1500 });
        return true;

      case 'spellCast':
        return this.playSpellCast();

      case 'summonThud':
        // Grounded heavyweight board landing thump + dust puff
        this.playTone(ctx, { offset: 0, duration: 0.24, startFreq: 155, endFreq: 46, peakGain: 0.36, wave: 'sine', attack: 0.004 });
        this.playTone(ctx, { offset: 0.008, duration: 0.16, startFreq: 245, endFreq: 92, peakGain: 0.18, wave: 'triangle', cutoffStart: 900, cutoffEnd: 250 });
        this.playNoise(ctx, { offset: 0, duration: 0.13, peakGain: 0.22, filterType: 'lowpass', freqStart: 1100, freqEnd: 260 });
        return true;

      case 'legendaryEntrance':
        // Grand Hearthstone-style orchestral brass + timpani + crystalline shimmer
        this.duckBgm(1650);
        this.playTone(ctx, { offset: 0, duration: 0.65, startFreq: 98, endFreq: 48, peakGain: 0.36, wave: 'sine', attack: 0.008 });
        this.playNoise(ctx, { offset: 0, duration: 0.55, peakGain: 0.2, filterType: 'bandpass', freqStart: 320, freqEnd: 2200, attack: 0.08 });
        this.playTone(ctx, { offset: 0.14, duration: 0.65, startFreq: 146.83, peakGain: 0.22, wave: 'sawtooth', cutoffStart: 1200, cutoffEnd: 750, attack: 0.05 });
        this.playTone(ctx, { offset: 0.34, duration: 0.55, startFreq: 293.66, peakGain: 0.2, wave: 'sawtooth', cutoffStart: 1800, cutoffEnd: 950, detune: -5 });
        this.playTone(ctx, { offset: 0.34, duration: 0.72, startFreq: 440, peakGain: 0.2, wave: 'triangle', detune: 5 });
        this.playTone(ctx, { offset: 0.54, duration: 0.95, startFreq: 587.33, peakGain: 0.24, wave: 'sawtooth', cutoffStart: 2200, cutoffEnd: 1000 });
        this.playTone(ctx, { offset: 0.54, duration: 0.95, startFreq: 880, peakGain: 0.15, wave: 'sine', attack: 0.04 });
        this.playTone(ctx, { offset: 0.72, duration: 0.75, startFreq: 1174.66, peakGain: 0.12, wave: 'sine', attack: 0.03 });
        return true;

      case 'attackLunge':
        // Sharp air whoosh as attacker lunges forward
        this.playNoise(ctx, { offset: 0, duration: 0.16, peakGain: 0.22, filterType: 'bandpass', freqStart: 420, freqEnd: 2200, q: 1.3 });
        this.playTone(ctx, { offset: 0.01, duration: 0.12, startFreq: 180, endFreq: 340, peakGain: 0.11, wave: 'triangle', attack: 0.01 });
        return true;

      case 'attackHit':
        return this.playAttackHit(3);

      case 'superEffective':
        // Thrilling Pokemon-inspired rising harmonic burst + super-effective power chord
        this.playTone(ctx, { offset: 0, duration: 0.24, startFreq: 160, endFreq: 48, peakGain: 0.34, wave: 'sine', attack: 0.004 });
        this.playNoise(ctx, { offset: 0, duration: 0.18, peakGain: 0.26, filterType: 'bandpass', freqStart: 2800, freqEnd: 900 });
        this.playTone(ctx, { offset: 0.02, duration: 0.18, startFreq: 523.25, peakGain: 0.2, wave: 'triangle', cutoffStart: 2600 });
        this.playTone(ctx, { offset: 0.075, duration: 0.2, startFreq: 659.25, peakGain: 0.22, wave: 'triangle', cutoffStart: 2800 });
        this.playTone(ctx, { offset: 0.13, duration: 0.24, startFreq: 783.99, peakGain: 0.22, wave: 'sawtooth', cutoffStart: 2400, cutoffEnd: 1200 });
        this.playTone(ctx, { offset: 0.19, duration: 0.42, startFreq: 1046.5, peakGain: 0.24, wave: 'triangle', detune: 4 });
        this.playTone(ctx, { offset: 0.21, duration: 0.38, startFreq: 1318.5, peakGain: 0.16, wave: 'sine' });
        return true;

      case 'notVeryEffective':
        // Dull muffled resisted thud
        this.playTone(ctx, { offset: 0, duration: 0.18, startFreq: 150, endFreq: 78, peakGain: 0.24, wave: 'triangle', cutoffStart: 380 });
        this.playTone(ctx, { offset: 0.06, duration: 0.16, startFreq: 118, endFreq: 72, peakGain: 0.18, wave: 'sine' });
        return true;

      case 'immune':
        // Hollow glassy/metallic deflect ping
        this.playTone(ctx, { offset: 0, duration: 0.24, startFreq: 860, endFreq: 810, peakGain: 0.16, wave: 'sine', attack: 0.003 });
        this.playTone(ctx, { offset: 0.01, duration: 0.18, startFreq: 1295, endFreq: 1220, peakGain: 0.11, wave: 'triangle', attack: 0.003 });
        return true;

      case 'typeBurstArm':
        // Charged elemental surge sweep
        this.playTone(ctx, { offset: 0, duration: 0.16, startFreq: 392, endFreq: 587.33, peakGain: 0.18, wave: 'triangle', cutoffStart: 2200 });
        this.playTone(ctx, { offset: 0.06, duration: 0.22, startFreq: 587.33, endFreq: 880, peakGain: 0.18, wave: 'sine' });
        this.playNoise(ctx, { offset: 0.02, duration: 0.18, peakGain: 0.11, filterType: 'bandpass', freqStart: 900, freqEnd: 3800 });
        return true;

      case 'typeBurstDisarm':
        this.playTone(ctx, { offset: 0, duration: 0.13, startFreq: 587.33, endFreq: 330, peakGain: 0.14, wave: 'triangle' });
        return true;

      case 'typeGuardActivate':
        // Protective crystalline barrier dome activation
        this.playTone(ctx, { offset: 0, duration: 0.24, startFreq: 293.66, endFreq: 440, peakGain: 0.18, wave: 'triangle', cutoffStart: 1800 });
        this.playTone(ctx, { offset: 0.06, duration: 0.34, startFreq: 587.33, peakGain: 0.17, wave: 'sine' });
        this.playTone(ctx, { offset: 0.11, duration: 0.36, startFreq: 880, peakGain: 0.12, wave: 'sine' });
        this.playNoise(ctx, { offset: 0, duration: 0.22, peakGain: 0.1, filterType: 'bandpass', freqStart: 1200, freqEnd: 2800 });
        return true;

      case 'typeGuardBlock':
        // Metallic/crystalline barrier parry neutralizing an enemy Burst or hit
        this.playTone(ctx, { offset: 0, duration: 0.26, startFreq: 698.46, endFreq: 523.25, peakGain: 0.22, wave: 'triangle', attack: 0.003, cutoffStart: 2400 });
        this.playTone(ctx, { offset: 0.02, duration: 0.32, startFreq: 1046.5, endFreq: 987.77, peakGain: 0.15, wave: 'sine', attack: 0.003 });
        this.playNoise(ctx, { offset: 0, duration: 0.14, peakGain: 0.2, filterType: 'bandpass', freqStart: 2600, freqEnd: 950, q: 1.8 });
        return true;

      case 'typeChange':
        // Shimmering elemental prism shift
        this.playTone(ctx, { offset: 0, duration: 0.18, startFreq: 440, endFreq: 554.37, peakGain: 0.15, wave: 'sine' });
        this.playTone(ctx, { offset: 0.07, duration: 0.22, startFreq: 554.37, endFreq: 739.99, peakGain: 0.15, wave: 'triangle' });
        this.playTone(ctx, { offset: 0.14, duration: 0.3, startFreq: 880, endFreq: 1108.73, peakGain: 0.13, wave: 'sine' });
        return true;

      case 'inverseRoom':
        // Mystical spatial inversion warp sweep
        this.playNoise(ctx, { offset: 0, duration: 0.55, peakGain: 0.18, filterType: 'bandpass', freqStart: 2600, freqEnd: 520, q: 2.0 });
        this.playTone(ctx, { offset: 0, duration: 0.42, startFreq: 659.25, endFreq: 277.18, peakGain: 0.19, wave: 'sawtooth', cutoffStart: 1800, cutoffEnd: 480, detune: -6 });
        this.playTone(ctx, { offset: 0.12, duration: 0.48, startFreq: 293.66, endFreq: 587.33, peakGain: 0.18, wave: 'triangle', detune: 6 });
        this.playTone(ctx, { offset: 0.26, duration: 0.44, startFreq: 830.61, endFreq: 415.3, peakGain: 0.13, wave: 'sine' });
        return true;

      case 'heroPower':
        // Hero power metallic flip + magical resonant chime
        this.playNoise(ctx, { offset: 0, duration: 0.06, peakGain: 0.14, filterType: 'bandpass', freqStart: 2400, freqEnd: 1200 });
        this.playTone(ctx, { offset: 0, duration: 0.22, startFreq: 330, endFreq: 493.88, peakGain: 0.2, wave: 'triangle', cutoffStart: 2000 });
        this.playTone(ctx, { offset: 0.07, duration: 0.24, startFreq: 493.88, endFreq: 659.25, peakGain: 0.18, wave: 'sine' });
        this.playTone(ctx, { offset: 0.13, duration: 0.26, startFreq: 987.77, peakGain: 0.11, wave: 'sine' });
        return true;

      case 'heal':
        // Warm ascending restorative harp sparkle
        this.playTone(ctx, { offset: 0, duration: 0.22, startFreq: 523.25, peakGain: 0.14, wave: 'sine' });
        this.playTone(ctx, { offset: 0.07, duration: 0.24, startFreq: 659.25, peakGain: 0.15, wave: 'sine' });
        this.playTone(ctx, { offset: 0.14, duration: 0.28, startFreq: 783.99, peakGain: 0.16, wave: 'triangle' });
        this.playTone(ctx, { offset: 0.21, duration: 0.36, startFreq: 1046.5, peakGain: 0.14, wave: 'sine' });
        return true;

      case 'shieldBreak':
        // Crystalline Divine Shield glass shatter
        this.playNoise(ctx, { offset: 0, duration: 0.18, peakGain: 0.22, filterType: 'highpass', freqStart: 3200, freqEnd: 1800 });
        this.playTone(ctx, { offset: 0, duration: 0.16, startFreq: 1760, endFreq: 1320, peakGain: 0.14, wave: 'sine', attack: 0.002 });
        this.playTone(ctx, { offset: 0.035, duration: 0.19, startFreq: 2349, endFreq: 1480, peakGain: 0.12, wave: 'triangle', attack: 0.002 });
        this.playTone(ctx, { offset: 0.07, duration: 0.22, startFreq: 1480, endFreq: 988, peakGain: 0.11, wave: 'sine' });
        return true;

      case 'evolve':
        // Ascending Pokemon-inspired evolution glow + triumphant completion triad
        this.playTone(ctx, { offset: 0, duration: 0.12, startFreq: 392, peakGain: 0.16, wave: 'triangle' });
        this.playTone(ctx, { offset: 0.09, duration: 0.12, startFreq: 493.88, peakGain: 0.17, wave: 'triangle' });
        this.playTone(ctx, { offset: 0.18, duration: 0.13, startFreq: 587.33, peakGain: 0.18, wave: 'triangle' });
        this.playTone(ctx, { offset: 0.27, duration: 0.14, startFreq: 698.46, peakGain: 0.19, wave: 'triangle' });
        this.playTone(ctx, { offset: 0.38, duration: 0.45, startFreq: 783.99, peakGain: 0.22, wave: 'triangle', detune: -4 });
        this.playTone(ctx, { offset: 0.38, duration: 0.48, startFreq: 1174.66, peakGain: 0.16, wave: 'sine', detune: 4 });
        this.playNoise(ctx, { offset: 0.34, duration: 0.28, peakGain: 0.14, filterType: 'bandpass', freqStart: 1400, freqEnd: 4600 });
        return true;

      case 'abilityTrigger':
        // Bright mystical rune trigger glint
        this.playTone(ctx, { offset: 0, duration: 0.16, startFreq: 783.99, endFreq: 1046.5, peakGain: 0.13, wave: 'sine', attack: 0.006 });
        this.playTone(ctx, { offset: 0.05, duration: 0.22, startFreq: 1174.66, peakGain: 0.1, wave: 'triangle', attack: 0.008 });
        return true;

      case 'deathrattle':
        // Eerie ghostly echo chime on Deathrattle trigger
        this.playTone(ctx, { offset: 0, duration: 0.34, startFreq: 466.16, endFreq: 440, peakGain: 0.16, wave: 'sine', attack: 0.01 });
        this.playTone(ctx, { offset: 0.08, duration: 0.42, startFreq: 311.13, endFreq: 293.66, peakGain: 0.15, wave: 'triangle', cutoffStart: 1300, cutoffEnd: 420 });
        this.playNoise(ctx, { offset: 0.02, duration: 0.28, peakGain: 0.1, filterType: 'bandpass', freqStart: 1800, freqEnd: 520 });
        return true;

      case 'minionDeath':
        // Dramatic dissolve crumble + low fading spirit
        this.playTone(ctx, { offset: 0, duration: 0.28, startFreq: 210, endFreq: 68, peakGain: 0.24, wave: 'sawtooth', cutoffStart: 850, cutoffEnd: 180 });
        this.playNoise(ctx, { offset: 0.02, duration: 0.26, peakGain: 0.2, filterType: 'lowpass', freqStart: 1600, freqEnd: 280 });
        this.playTone(ctx, { offset: 0.08, duration: 0.26, startFreq: 311, endFreq: 155, peakGain: 0.1, wave: 'sine' });
        return true;

      case 'secretTrigger':
        // Mysterious minor bell reveal chime
        this.playTone(ctx, { offset: 0, duration: 0.32, startFreq: 587.33, peakGain: 0.18, wave: 'sine', attack: 0.006 });
        this.playTone(ctx, { offset: 0.09, duration: 0.36, startFreq: 698.46, peakGain: 0.17, wave: 'triangle' });
        this.playTone(ctx, { offset: 0.18, duration: 0.45, startFreq: 880, peakGain: 0.18, wave: 'sine' });
        return true;

      case 'weaponEquip':
        // Steel unsheathe clang
        this.playNoise(ctx, { offset: 0, duration: 0.14, peakGain: 0.18, filterType: 'bandpass', freqStart: 1600, freqEnd: 5200, q: 2.2 });
        this.playTone(ctx, { offset: 0.03, duration: 0.28, startFreq: 932, endFreq: 880, peakGain: 0.16, wave: 'triangle', attack: 0.003 });
        this.playTone(ctx, { offset: 0.03, duration: 0.22, startFreq: 1480, peakGain: 0.1, wave: 'sine', attack: 0.003 });
        return true;

      case 'weaponBreak':
        // Metallic shatter
        this.playNoise(ctx, { offset: 0, duration: 0.2, peakGain: 0.24, filterType: 'bandpass', freqStart: 3600, freqEnd: 800 });
        this.playTone(ctx, { offset: 0, duration: 0.2, startFreq: 680, endFreq: 210, peakGain: 0.2, wave: 'sawtooth', cutoffStart: 1500, cutoffEnd: 300 });
        return true;

      case 'fatigue':
        // Ominous low pulsing danger thud
        this.playTone(ctx, { offset: 0, duration: 0.28, startFreq: 115, endFreq: 54, peakGain: 0.3, wave: 'sawtooth', cutoffStart: 420, cutoffEnd: 140 });
        this.playTone(ctx, { offset: 0.08, duration: 0.24, startFreq: 155, endFreq: 98, peakGain: 0.16, wave: 'triangle' });
        return true;

      case 'choiceOpen':
        // Inviting mystical shimmer when Discover / Choose One opens
        this.playTone(ctx, { offset: 0, duration: 0.22, startFreq: 523.25, peakGain: 0.14, wave: 'sine' });
        this.playTone(ctx, { offset: 0.07, duration: 0.28, startFreq: 783.99, peakGain: 0.15, wave: 'triangle' });
        this.playTone(ctx, { offset: 0.14, duration: 0.34, startFreq: 987.77, peakGain: 0.12, wave: 'sine' });
        return true;

      case 'turnStart':
        // Clear welcoming Hearthstone-style bell/horn call
        this.playTone(ctx, { offset: 0, duration: 0.24, startFreq: 440, peakGain: 0.17, wave: 'triangle', cutoffStart: 2000 });
        this.playTone(ctx, { offset: 0.1, duration: 0.34, startFreq: 554.37, peakGain: 0.18, wave: 'triangle', cutoffStart: 2200 });
        this.playTone(ctx, { offset: 0.19, duration: 0.42, startFreq: 659.25, peakGain: 0.16, wave: 'sine' });
        return true;

      case 'endTurn':
        // Heavy satisfying stone-pill button clunk + mechanical flip
        this.playTone(ctx, { offset: 0, duration: 0.11, startFreq: 185, endFreq: 82, peakGain: 0.28, wave: 'sine', attack: 0.003 });
        this.playNoise(ctx, { offset: 0, duration: 0.075, peakGain: 0.2, filterType: 'lowpass', freqStart: 1300, freqEnd: 400 });
        this.playTone(ctx, { offset: 0.055, duration: 0.09, startFreq: 310, endFreq: 220, peakGain: 0.15, wave: 'triangle', attack: 0.004 });
        return true;

      case 'ropeTick':
        // Subtle urgent fuse tick
        this.playNoise(ctx, { offset: 0, duration: 0.045, peakGain: 0.09, filterType: 'bandpass', freqStart: 3200, freqEnd: 1800 });
        this.playTone(ctx, { offset: 0, duration: 0.05, startFreq: 680, endFreq: 480, peakGain: 0.07, wave: 'triangle', attack: 0.003 });
        return true;

      case 'toyInteract':
        return this.playToyInteract();

      case 'matchStart':
        // Deep tavern duel gong + rising horn
        this.playTone(ctx, { offset: 0, duration: 0.72, startFreq: 146.83, endFreq: 144, peakGain: 0.28, wave: 'triangle', cutoffStart: 1200, cutoffEnd: 400 });
        this.playTone(ctx, { offset: 0, duration: 0.55, startFreq: 220, peakGain: 0.18, wave: 'sine' });
        this.playTone(ctx, { offset: 0.16, duration: 0.48, startFreq: 293.66, peakGain: 0.18, wave: 'triangle', cutoffStart: 1800 });
        this.playTone(ctx, { offset: 0.3, duration: 0.55, startFreq: 440, peakGain: 0.16, wave: 'sine' });
        return true;

      case 'heroExplosion':
        // Dramatic rising crackle + booming knockout explosion
        this.duckBgm(1600);
        this.playNoise(ctx, { offset: 0, duration: 0.55, peakGain: 0.2, filterType: 'bandpass', freqStart: 400, freqEnd: 3200, attack: 0.15 });
        this.playTone(ctx, { offset: 0.45, duration: 0.72, startFreq: 130, endFreq: 36, peakGain: 0.42, wave: 'sine', attack: 0.006 });
        this.playNoise(ctx, { offset: 0.45, duration: 0.65, peakGain: 0.34, filterType: 'lowpass', freqStart: 2200, freqEnd: 180, attack: 0.008 });
        this.playTone(ctx, { offset: 0.47, duration: 0.52, startFreq: 220, endFreq: 64, peakGain: 0.22, wave: 'sawtooth', cutoffStart: 1100, cutoffEnd: 160 });
        return true;

      case 'victory':
        // Full celebratory victory fanfare
        this.duckBgm(2200);
        this.playTone(ctx, { offset: 0, duration: 0.2, startFreq: 523.25, peakGain: 0.22, wave: 'triangle', cutoffStart: 2400 });
        this.playTone(ctx, { offset: 0.13, duration: 0.2, startFreq: 659.25, peakGain: 0.22, wave: 'triangle', cutoffStart: 2500 });
        this.playTone(ctx, { offset: 0.26, duration: 0.22, startFreq: 783.99, peakGain: 0.24, wave: 'triangle', cutoffStart: 2600 });
        this.playTone(ctx, { offset: 0.4, duration: 0.75, startFreq: 1046.5, peakGain: 0.26, wave: 'triangle', detune: -4 });
        this.playTone(ctx, { offset: 0.4, duration: 0.75, startFreq: 523.25, peakGain: 0.2, wave: 'sawtooth', cutoffStart: 1400, cutoffEnd: 700 });
        this.playTone(ctx, { offset: 0.4, duration: 0.78, startFreq: 659.25, peakGain: 0.16, wave: 'sine' });
        this.playTone(ctx, { offset: 0.4, duration: 0.82, startFreq: 783.99, peakGain: 0.16, wave: 'sine' });
        this.playTone(ctx, { offset: 0.56, duration: 0.6, startFreq: 1318.5, peakGain: 0.14, wave: 'sine' });
        return true;

      case 'draw':
        // Neutral resolved horn fifth for a Draw match
        this.duckBgm(1600);
        this.playTone(ctx, { offset: 0, duration: 0.26, startFreq: 440, peakGain: 0.18, wave: 'triangle', cutoffStart: 1600 });
        this.playTone(ctx, { offset: 0.18, duration: 0.28, startFreq: 392, peakGain: 0.18, wave: 'triangle', cutoffStart: 1500 });
        this.playTone(ctx, { offset: 0.36, duration: 0.6, startFreq: 440, peakGain: 0.2, wave: 'sine' });
        this.playTone(ctx, { offset: 0.36, duration: 0.6, startFreq: 659.25, peakGain: 0.13, wave: 'sine' });
        return true;

      case 'defeat':
        // Somber descending cadence
        this.duckBgm(1800);
        this.playTone(ctx, { offset: 0, duration: 0.34, startFreq: 392, endFreq: 369.99, peakGain: 0.2, wave: 'triangle', cutoffStart: 1200 });
        this.playTone(ctx, { offset: 0.26, duration: 0.36, startFreq: 349.23, endFreq: 329.63, peakGain: 0.19, wave: 'triangle', cutoffStart: 1100 });
        this.playTone(ctx, { offset: 0.52, duration: 0.65, startFreq: 293.66, endFreq: 261.63, peakGain: 0.22, wave: 'sine' });
        this.playTone(ctx, { offset: 0.52, duration: 0.65, startFreq: 130.81, peakGain: 0.18, wave: 'sine' });
        return true;

      case 'packGrab':
        // Booster foil crinkle + warm pick-up pop
        this.playNoise(ctx, { offset: 0, duration: 0.13, peakGain: 0.18, filterType: 'bandpass', freqStart: 2200, freqEnd: 4600, q: 1.6 });
        this.playTone(ctx, { offset: 0.01, duration: 0.12, startFreq: 280, endFreq: 460, peakGain: 0.14, wave: 'triangle' });
        return true;

      case 'packCharge':
        return this.playPackCharge(1.1);

      case 'packBurst':
        // Explosive golden booster burst + shimmering cascade
        this.duckBgm(1400);
        this.playTone(ctx, { offset: 0, duration: 0.38, startFreq: 150, endFreq: 42, peakGain: 0.38, wave: 'sine', attack: 0.005 });
        this.playNoise(ctx, { offset: 0, duration: 0.42, peakGain: 0.3, filterType: 'bandpass', freqStart: 1800, freqEnd: 420, attack: 0.008 });
        this.playTone(ctx, { offset: 0.05, duration: 0.42, startFreq: 523.25, peakGain: 0.2, wave: 'triangle' });
        this.playTone(ctx, { offset: 0.11, duration: 0.45, startFreq: 659.25, peakGain: 0.2, wave: 'triangle' });
        this.playTone(ctx, { offset: 0.17, duration: 0.5, startFreq: 783.99, peakGain: 0.2, wave: 'sine' });
        this.playTone(ctx, { offset: 0.23, duration: 0.6, startFreq: 1046.5, peakGain: 0.22, wave: 'sine' });
        return true;

      case 'packRevealRare':
        // Sapphire crystalline Rare chime
        this.playTone(ctx, { offset: 0, duration: 0.22, startFreq: 587.33, peakGain: 0.18, wave: 'triangle' });
        this.playTone(ctx, { offset: 0.07, duration: 0.28, startFreq: 880, peakGain: 0.2, wave: 'sine' });
        this.playTone(ctx, { offset: 0.14, duration: 0.38, startFreq: 1174.66, peakGain: 0.16, wave: 'sine' });
        return true;

      case 'packRevealEpic':
        // Amethyst arcane Epic triad
        this.playTone(ctx, { offset: 0, duration: 0.3, startFreq: 440, peakGain: 0.2, wave: 'triangle', cutoffStart: 2200 });
        this.playTone(ctx, { offset: 0.07, duration: 0.34, startFreq: 554.37, peakGain: 0.2, wave: 'triangle', cutoffStart: 2400 });
        this.playTone(ctx, { offset: 0.14, duration: 0.42, startFreq: 659.25, peakGain: 0.22, wave: 'sine' });
        this.playTone(ctx, { offset: 0.22, duration: 0.5, startFreq: 1108.73, peakGain: 0.18, wave: 'sine' });
        return true;

      case 'packRevealLegendary':
        // Grand Golden Legendary pack reveal fanfare!
        this.duckBgm(1900);
        this.playTone(ctx, { offset: 0, duration: 0.4, startFreq: 130.81, endFreq: 65.41, peakGain: 0.32, wave: 'sine' });
        this.playNoise(ctx, { offset: 0, duration: 0.35, peakGain: 0.18, filterType: 'bandpass', freqStart: 1200, freqEnd: 4800 });
        this.playTone(ctx, { offset: 0.04, duration: 0.34, startFreq: 523.25, peakGain: 0.22, wave: 'sawtooth', cutoffStart: 2000, cutoffEnd: 900 });
        this.playTone(ctx, { offset: 0.14, duration: 0.36, startFreq: 659.25, peakGain: 0.22, wave: 'sawtooth', cutoffStart: 2200, cutoffEnd: 1000 });
        this.playTone(ctx, { offset: 0.24, duration: 0.42, startFreq: 783.99, peakGain: 0.24, wave: 'triangle' });
        this.playTone(ctx, { offset: 0.36, duration: 0.85, startFreq: 1046.5, peakGain: 0.26, wave: 'triangle', detune: -5 });
        this.playTone(ctx, { offset: 0.36, duration: 0.85, startFreq: 1318.5, peakGain: 0.18, wave: 'sine', detune: 5 });
        this.playTone(ctx, { offset: 0.48, duration: 0.72, startFreq: 1567.98, peakGain: 0.15, wave: 'sine' });
        return true;

      case 'packRevealGolden':
        // Extra glittering shiny gold dust shimmer
        this.playTone(ctx, { offset: 0.05, duration: 0.24, startFreq: 1567.98, peakGain: 0.11, wave: 'sine' });
        this.playTone(ctx, { offset: 0.12, duration: 0.28, startFreq: 2093, peakGain: 0.11, wave: 'sine' });
        this.playTone(ctx, { offset: 0.19, duration: 0.34, startFreq: 2637, peakGain: 0.09, wave: 'sine' });
        return true;

      case 'packClaim':
        // Warm claim sweep + coin clink
        this.playTone(ctx, { offset: 0, duration: 0.22, startFreq: 440, endFreq: 659.25, peakGain: 0.17, wave: 'triangle' });
        this.playTone(ctx, { offset: 0.09, duration: 0.34, startFreq: 659.25, endFreq: 880, peakGain: 0.18, wave: 'sine' });
        this.playNoise(ctx, { offset: 0, duration: 0.16, peakGain: 0.12, filterType: 'bandpass', freqStart: 1200, freqEnd: 3400 });
        return true;
    }
  }

  // ---- Rich parameterized helpers ----

  playSpellCast(type?: PokemonType, spellDamageBonus = 0): boolean {
    const ctx = this.canPlaySfx();
    if (!ctx) return false;
    const base = (type && TYPE_SPELL_PITCH[type]) ?? 420;
    this.playNoise(ctx, {
      offset: 0,
      duration: 0.26,
      peakGain: 0.18,
      filterType: 'bandpass',
      freqStart: Math.max(400, base * 1.4),
      freqEnd: Math.min(4800, base * 4.2),
      q: 1.5,
    });
    this.playTone(ctx, {
      offset: 0,
      duration: 0.24,
      startFreq: base,
      endFreq: base * 1.65,
      peakGain: 0.16,
      wave: 'triangle',
      cutoffStart: 2400,
    });
    this.playTone(ctx, {
      offset: 0.06,
      duration: 0.26,
      startFreq: base * 1.5,
      endFreq: base * 2.1,
      peakGain: 0.11,
      wave: 'sine',
    });
    if (spellDamageBonus > 0) {
      const lift = 1 + Math.min(4, spellDamageBonus) * 0.08;
      this.playTone(ctx, {
        offset: 0.02,
        duration: 0.3,
        startFreq: 740 * lift,
        endFreq: 1180 * lift,
        peakGain: 0.11,
        wave: 'sine',
      });
      this.playTone(ctx, {
        offset: 0.09,
        duration: 0.34,
        startFreq: 1110 * lift,
        endFreq: 1560 * lift,
        peakGain: 0.09,
        wave: 'triangle',
        cutoffStart: 3600,
      });
    }
    return true;
  }

  playAttackHit(damage = 3): boolean {
    const ctx = this.canPlaySfx();
    if (!ctx) return false;
    const heavy = Math.min(1.4, 0.8 + Math.max(1, damage) * 0.08);
    // Low punch + woody crunch + sharp transient crack
    this.playTone(ctx, {
      offset: 0,
      duration: 0.18 * heavy,
      startFreq: 185,
      endFreq: 48,
      peakGain: Math.min(0.42, 0.28 * heavy),
      wave: 'sine',
      attack: 0.003,
    });
    this.playTone(ctx, {
      offset: 0,
      duration: 0.14,
      startFreq: 210,
      endFreq: 68,
      peakGain: Math.min(0.28, 0.2 * heavy),
      wave: 'sawtooth',
      cutoffStart: 1300,
      cutoffEnd: 260,
      attack: 0.003,
    });
    this.playNoise(ctx, {
      offset: 0,
      duration: 0.11,
      peakGain: Math.min(0.32, 0.22 * heavy),
      filterType: 'bandpass',
      freqStart: 2200,
      freqEnd: 520,
      attack: 0.003,
    });
    return true;
  }

  playPackCharge(durationSecs = 1.1): boolean {
    const ctx = this.canPlaySfx();
    if (!ctx) return false;
    const dur = Math.max(0.25, Math.min(2.5, durationSecs));
    this.playTone(ctx, {
      offset: 0,
      duration: dur,
      startFreq: 174.61,
      endFreq: 523.25,
      peakGain: 0.2,
      wave: 'triangle',
      attack: dur * 0.65,
      cutoffStart: 600,
      cutoffEnd: 3200,
    });
    this.playTone(ctx, {
      offset: 0.05,
      duration: Math.max(0.2, dur - 0.05),
      startFreq: 261.63,
      endFreq: 783.99,
      peakGain: 0.16,
      wave: 'sine',
      attack: dur * 0.6,
    });
    this.playNoise(ctx, {
      offset: 0,
      duration: dur,
      peakGain: 0.14,
      filterType: 'bandpass',
      freqStart: 400,
      freqEnd: 3800,
      attack: dur * 0.7,
    });
    return true;
  }

  playPackReveal(rarity: Rarity, isGolden = false): boolean {
    const ok =
      rarity === 'Legendary'
        ? this.play('packRevealLegendary')
        : rarity === 'Epic'
          ? this.play('packRevealEpic')
          : rarity === 'Rare'
            ? this.play('packRevealRare')
            : this.play('cardFlip');
    if (ok && isGolden) {
      this.play('packRevealGolden');
    }
    return ok;
  }

  playToyInteract(boardId?: BoardThemeId): boolean {
    const ctx = this.canPlaySfx();
    if (!ctx) return false;
    const hz = (boardId && BOARD_TOY_HZ[boardId]) ?? 523.25;
    this.playTone(ctx, {
      offset: 0,
      duration: 0.14,
      startFreq: hz,
      endFreq: hz * 1.25,
      peakGain: 0.18,
      wave: 'triangle',
      attack: 0.005,
    });
    this.playTone(ctx, {
      offset: 0.045,
      duration: 0.18,
      startFreq: hz * 1.5,
      peakGain: 0.12,
      wave: 'sine',
      attack: 0.006,
    });
    return true;
  }

  // ---- Convenience named SFX methods ----

  playUiClick(): boolean {
    return this.play('uiClick');
  }

  playUiSelect(): boolean {
    return this.play('uiSelect');
  }

  playUiError(): boolean {
    return this.play('uiError');
  }

  playCoinClink(): boolean {
    return this.play('coinClink');
  }

  playDeckAdd(): boolean {
    return this.play('deckAdd');
  }

  playDeckRemove(): boolean {
    return this.play('deckRemove');
  }

  playDeckSave(): boolean {
    return this.play('deckSave');
  }

  playCardFlip(): boolean {
    return this.play('cardFlip');
  }

  playCardDraw(): boolean {
    return this.play('cardDraw');
  }

  playCardPickup(): boolean {
    return this.play('cardPickup');
  }

  playCardPlay(): boolean {
    return this.play('cardPlay');
  }

  playCardBurn(): boolean {
    return this.play('cardBurn');
  }

  playSummonThud(): boolean {
    return this.play('summonThud');
  }

  playTargetSelect(): boolean {
    return this.play('targetSelect');
  }

  playLegendaryEntrance(): boolean {
    return this.play('legendaryEntrance');
  }

  playAttackLunge(): boolean {
    return this.play('attackLunge');
  }

  playSuperEffective(): boolean {
    return this.play('superEffective');
  }

  playNotVeryEffective(): boolean {
    return this.play('notVeryEffective');
  }

  playImmune(): boolean {
    return this.play('immune');
  }

  playTypeBurstArm(): boolean {
    return this.play('typeBurstArm');
  }

  playTypeBurstDisarm(): boolean {
    return this.play('typeBurstDisarm');
  }

  playTypeGuardActivate(): boolean {
    return this.play('typeGuardActivate');
  }

  playTypeGuardBlock(): boolean {
    return this.play('typeGuardBlock');
  }

  playTypeChange(): boolean {
    return this.play('typeChange');
  }

  playInverseRoom(): boolean {
    return this.play('inverseRoom');
  }

  playHeroPower(): boolean {
    return this.play('heroPower');
  }

  playHeal(): boolean {
    return this.play('heal');
  }

  playShieldBreak(): boolean {
    return this.play('shieldBreak');
  }

  playEvolve(): boolean {
    return this.play('evolve');
  }

  playAbilityTrigger(): boolean {
    return this.play('abilityTrigger');
  }

  playDeathrattle(): boolean {
    return this.play('deathrattle');
  }

  playMinionDeath(): boolean {
    return this.play('minionDeath');
  }

  playSecretTrigger(): boolean {
    return this.play('secretTrigger');
  }

  playWeaponEquip(): boolean {
    return this.play('weaponEquip');
  }

  playWeaponBreak(): boolean {
    return this.play('weaponBreak');
  }

  playFatigue(): boolean {
    return this.play('fatigue');
  }

  playChoiceOpen(): boolean {
    return this.play('choiceOpen');
  }

  playTurnStart(): boolean {
    return this.play('turnStart');
  }

  playEndTurn(): boolean {
    return this.play('endTurn');
  }

  playRopeTick(): boolean {
    return this.play('ropeTick');
  }

  playMatchStart(): boolean {
    return this.play('matchStart');
  }

  playHeroExplosion(): boolean {
    return this.play('heroExplosion');
  }

  playVictoryFanfare(): boolean {
    return this.play('victory');
  }

  playDrawFanfare(): boolean {
    return this.play('draw');
  }

  playDefeatFanfare(): boolean {
    return this.play('defeat');
  }

  playPackGrab(): boolean {
    return this.play('packGrab');
  }

  playPackBurst(): boolean {
    return this.play('packBurst');
  }

  playPackClaim(): boolean {
    return this.play('packClaim');
  }
}

export const matchAudio = new MatchAudioEngine();
