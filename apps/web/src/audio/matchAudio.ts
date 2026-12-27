/**
 * Zero-external-file WebAudio synthesizer for PokeStone match SFX.
 * Gracefully no-ops in headless browsers or environments without AudioContext.
 */

export type MatchSfxKind =
  | 'cardFlip'
  | 'summonThud'
  | 'attackHit'
  | 'superEffective'
  | 'typeBurstArm'
  | 'heroPower'
  | 'turnStart'
  | 'victory'
  | 'defeat';

export interface AudioContextLike {
  readonly currentTime: number;
  readonly state?: string;
  readonly destination: unknown;
  resume?: () => Promise<void> | void;
  createOscillator: () => {
    type: OscillatorType;
    frequency: {
      setValueAtTime: (value: number, startTime: number) => void;
      exponentialRampToValueAtTime?: (value: number, endTime: number) => void;
    };
    connect: (dest: unknown) => void;
    start: (when?: number) => void;
    stop: (when?: number) => void;
  };
  createGain: () => {
    gain: {
      setValueAtTime: (value: number, startTime: number) => void;
      exponentialRampToValueAtTime?: (value: number, endTime: number) => void;
      linearRampToValueAtTime?: (value: number, endTime: number) => void;
    };
    connect: (dest: unknown) => void;
  };
}

export type AudioContextFactory = () => AudioContextLike | null;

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

export class MatchAudioEngine {
  private ctx: AudioContextLike | null = null;
  private muted: boolean = false;
  private readonly factory: AudioContextFactory;
  private listeners = new Set<() => void>();

  constructor(options?: { factory?: AudioContextFactory; initialMuted?: boolean }) {
    this.factory = options?.factory ?? defaultAudioContextFactory;
    this.muted = options?.initialMuted ?? false;
  }

  isMuted(): boolean {
    return this.muted;
  }

  setMuted(nextMuted: boolean): void {
    if (this.muted === nextMuted) return;
    this.muted = nextMuted;
    for (const listener of this.listeners) {
      listener();
    }
  }

  toggleMute(): boolean {
    this.setMuted(!this.muted);
    return this.muted;
  }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  private ensureContext(): AudioContextLike | null {
    if (this.muted) return null;
    if (!this.ctx) {
      this.ctx = this.factory();
    }
    if (!this.ctx) return null;
    if (this.ctx.state === 'suspended' && typeof this.ctx.resume === 'function') {
      try {
        void this.ctx.resume();
      } catch {
        // Ignore autoplay resume errors in headless or restricted contexts.
      }
    }
    return this.ctx;
  }

  private playTone(
    ctx: AudioContextLike,
    startOffset: number,
    duration: number,
    startFreq: number,
    endFreq: number,
    peakGain: number,
    wave: OscillatorType,
  ): void {
    try {
      const now = ctx.currentTime + startOffset;
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = wave;
      osc.frequency.setValueAtTime(Math.max(20, startFreq), now);
      if (endFreq !== startFreq && typeof osc.frequency.exponentialRampToValueAtTime === 'function') {
        osc.frequency.exponentialRampToValueAtTime(Math.max(20, endFreq), now + duration);
      }

      gain.gain.setValueAtTime(0.0001, now);
      if (typeof gain.gain.linearRampToValueAtTime === 'function') {
        gain.gain.linearRampToValueAtTime(peakGain, now + Math.min(0.02, duration * 0.25));
      } else {
        gain.gain.setValueAtTime(peakGain, now + 0.005);
      }
      if (typeof gain.gain.exponentialRampToValueAtTime === 'function') {
        gain.gain.exponentialRampToValueAtTime(0.0001, now + duration);
      }

      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.start(now);
      osc.stop(now + duration + 0.02);
    } catch {
      // Never throw on audio synthesis failures.
    }
  }

  play(kind: MatchSfxKind): boolean {
    const ctx = this.ensureContext();
    if (!ctx) return false;

    switch (kind) {
      case 'cardFlip':
        this.playTone(ctx, 0, 0.08, 420, 740, 0.08, 'triangle');
        this.playTone(ctx, 0.03, 0.07, 680, 520, 0.05, 'sine');
        return true;

      case 'summonThud':
        this.playTone(ctx, 0, 0.19, 145, 52, 0.18, 'sine');
        this.playTone(ctx, 0.01, 0.14, 240, 110, 0.09, 'triangle');
        return true;

      case 'attackHit':
        this.playTone(ctx, 0, 0.13, 190, 60, 0.2, 'sawtooth');
        this.playTone(ctx, 0.02, 0.1, 520, 180, 0.09, 'square');
        return true;

      case 'superEffective':
        // Bright ascending major-triad chime for x2 Type Burst impact
        this.playTone(ctx, 0, 0.16, 523.25, 523.25, 0.12, 'triangle');
        this.playTone(ctx, 0.06, 0.18, 659.25, 659.25, 0.13, 'triangle');
        this.playTone(ctx, 0.12, 0.22, 783.99, 783.99, 0.14, 'triangle');
        this.playTone(ctx, 0.18, 0.34, 1046.5, 1046.5, 0.15, 'sine');
        return true;

      case 'typeBurstArm':
        this.playTone(ctx, 0, 0.12, 392, 587.33, 0.1, 'triangle');
        this.playTone(ctx, 0.05, 0.14, 587.33, 783.99, 0.08, 'sine');
        return true;

      case 'heroPower':
        this.playTone(ctx, 0, 0.18, 330, 494, 0.11, 'triangle');
        this.playTone(ctx, 0.06, 0.16, 440, 660, 0.09, 'sine');
        return true;

      case 'turnStart':
        this.playTone(ctx, 0, 0.2, 440, 440, 0.07, 'sine');
        this.playTone(ctx, 0.09, 0.24, 554.37, 554.37, 0.07, 'sine');
        return true;

      case 'victory':
        this.playTone(ctx, 0, 0.18, 523.25, 523.25, 0.13, 'triangle');
        this.playTone(ctx, 0.12, 0.18, 659.25, 659.25, 0.13, 'triangle');
        this.playTone(ctx, 0.24, 0.2, 783.99, 783.99, 0.14, 'triangle');
        this.playTone(ctx, 0.36, 0.45, 1046.5, 1046.5, 0.16, 'triangle');
        return true;

      case 'defeat':
        this.playTone(ctx, 0, 0.22, 392, 369.99, 0.12, 'triangle');
        this.playTone(ctx, 0.18, 0.24, 349.23, 329.63, 0.11, 'triangle');
        this.playTone(ctx, 0.36, 0.42, 293.66, 261.63, 0.12, 'sine');
        return true;
    }
  }

  playCardFlip(): boolean {
    return this.play('cardFlip');
  }

  playSummonThud(): boolean {
    return this.play('summonThud');
  }

  playAttackHit(): boolean {
    return this.play('attackHit');
  }

  playSuperEffective(): boolean {
    return this.play('superEffective');
  }

  playTypeBurstArm(): boolean {
    return this.play('typeBurstArm');
  }

  playHeroPower(): boolean {
    return this.play('heroPower');
  }

  playTurnStart(): boolean {
    return this.play('turnStart');
  }

  playVictoryFanfare(): boolean {
    return this.play('victory');
  }

  playDefeatFanfare(): boolean {
    return this.play('defeat');
  }
}

export const matchAudio = new MatchAudioEngine();
