import type { BoardThemeId } from '../boards/boardThemes';

export type BgmTrack = 'center' | 'tower' | 'pack' | 'battle' | 'tavern';
export type BattleIntensity = 'normal' | 'high';

export interface BgmOptions {
  boardTheme?: BoardThemeId;
  intensity?: BattleIntensity;
}

/**
 * Subset of WebAudio API used by the BGM sequencer.
 * Advanced nodes are optional so minimal test mocks gracefully no-op.
 */
export interface BgmAudioContext {
  readonly currentTime: number;
  readonly state?: string;
  readonly sampleRate?: number;
  createOscillator: () => {
    type: OscillatorType;
    frequency: {
      setValueAtTime: (value: number, startTime: number) => void;
      exponentialRampToValueAtTime?: (value: number, endTime: number) => void;
    };
    detune?: {
      setValueAtTime: (value: number, startTime: number) => void;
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
      cancelScheduledValues?: (cancelTime: number) => void;
      setTargetAtTime?: (target: number, startTime: number, timeConstant: number) => void;
    };
    connect: (dest: unknown) => void;
  };
  createBiquadFilter?: () => {
    type: BiquadFilterType;
    frequency: {
      setValueAtTime: (value: number, startTime: number) => void;
      exponentialRampToValueAtTime?: (value: number, endTime: number) => void;
    };
    Q: {
      setValueAtTime: (value: number, startTime: number) => void;
    };
    connect: (dest: unknown) => void;
  };
  createBufferSource?: () => {
    buffer: AudioBuffer | null;
    connect: (dest: unknown) => void;
    start: (when?: number, offset?: number, duration?: number) => void;
    stop: (when?: number) => void;
  };
}

interface ArenaBattleProfile {
  /** Semitone shift from D minor (0 = D). */
  transpose: number;
  bpm: number;
  leadWave: OscillatorType;
  leadCutoff: number;
  /** True switches lead/chords into a bright heroic major feel (Laverre Fairy Garden). */
  majorFeel?: boolean;
}

const ARENA_PROFILES: Record<BoardThemeId, ArenaBattleProfile> = {
  'cinnabar-volcano-caldera': { transpose: 0, bpm: 134, leadWave: 'sawtooth', leadCutoff: 1700 },
  'cerulean-water-stadium': { transpose: 2, bpm: 124, leadWave: 'triangle', leadCutoff: 2150 },
  'vermilion-power-plant': { transpose: 4, bpm: 136, leadWave: 'square', leadCutoff: 1550 },
  'viridian-ancient-forest': { transpose: 5, bpm: 126, leadWave: 'triangle', leadCutoff: 1950 },
  'saffron-psychic-gym': { transpose: -2, bpm: 122, leadWave: 'sine', leadCutoff: 2400 },
  'lavender-pokemon-tower': { transpose: -5, bpm: 118, leadWave: 'sine', leadCutoff: 1550 },
  'pewter-rock-arena': { transpose: -2, bpm: 128, leadWave: 'sawtooth', leadCutoff: 1350 },
  'laverre-fairy-garden': {
    transpose: 3,
    bpm: 126,
    leadWave: 'triangle',
    leadCutoff: 2300,
    majorFeel: true,
  },
  'celadon-rocket-hideout': { transpose: -3, bpm: 132, leadWave: 'sawtooth', leadCutoff: 1450 },
};

const DEFAULT_ARENA_PROFILE: ArenaBattleProfile = ARENA_PROFILES['saffron-psychic-gym'];

function midiToHz(midi: number): number {
  return 440 * Math.pow(2, (midi - 69) / 12);
}

// [midiNote, durationInSteps] or null for rest
type NoteCell = readonly [number, number] | null;

// ============================================================================
// POKÉMON CENTER LOUNGE TRACK — Warm, sunny 4/4 F Major healing lounge (~106 BPM)
// 16 bars x 8 eighth-note steps = 128 steps
// Electric piano chords + crystal healing glockenspiel + singing flute + walking bass
// ============================================================================
interface CenterChord {
  bass: [number, number];
  ep: [number, number, number, number];
  bell: [number, number, number, number];
}

// Fmaj7 | C/E | Dm7 | C | Bbmaj7 | F/A | Gm7 | C7
// Bbmaj7 | C7 | Am7 | Dm7 | Gm7 | C7 | Fmaj7 | C9sus4
const CENTER_CHORDS: readonly CenterChord[] = [
  // A section (bars 0-7)
  { bass: [41, 48], ep: [53, 57, 60, 64], bell: [77, 81, 84, 81] }, // Fmaj7
  { bass: [40, 43], ep: [52, 55, 60, 64], bell: [76, 79, 84, 79] }, // C/E
  { bass: [38, 45], ep: [50, 53, 57, 60], bell: [74, 77, 81, 77] }, // Dm7
  { bass: [36, 43], ep: [48, 52, 55, 60], bell: [72, 76, 79, 76] }, // C
  { bass: [46, 41], ep: [58, 62, 65, 69], bell: [74, 77, 81, 77] }, // Bbmaj7
  { bass: [45, 48], ep: [57, 60, 65, 69], bell: [72, 77, 81, 77] }, // F/A
  { bass: [43, 50], ep: [55, 58, 62, 65], bell: [74, 77, 82, 79] }, // Gm7
  { bass: [48, 43], ep: [55, 58, 60, 64], bell: [76, 79, 82, 79] }, // C7
  // B section (bars 8-15)
  { bass: [46, 50], ep: [58, 62, 65, 69], bell: [77, 81, 86, 81] }, // Bbmaj7
  { bass: [48, 43], ep: [55, 58, 60, 64], bell: [76, 79, 84, 79] }, // C7
  { bass: [45, 52], ep: [57, 60, 64, 67], bell: [76, 79, 84, 81] }, // Am7
  { bass: [38, 45], ep: [50, 53, 57, 60], bell: [74, 77, 81, 77] }, // Dm7
  { bass: [43, 50], ep: [55, 58, 62, 65], bell: [74, 79, 82, 79] }, // Gm7
  { bass: [48, 43], ep: [55, 58, 60, 64], bell: [76, 79, 82, 76] }, // C7
  { bass: [41, 48], ep: [53, 57, 60, 65], bell: [77, 81, 84, 89] }, // Fmaj7
  { bass: [48, 43], ep: [53, 55, 58, 62], bell: [74, 77, 79, 84] }, // C9sus4
];

// Cheerful, soothing original 16-bar melody in F Major (128 eighth-note steps)
const CENTER_MELODY: readonly NoteCell[] = [
  // Bar 0 (Fmaj7)
  [72, 2], null, [74, 1], [77, 2], null, [81, 2], null, null,
  // Bar 1 (C/E)
  [79, 3], null, null, [76, 1], [72, 2], null, null, null,
  // Bar 2 (Dm7)
  [74, 2], null, [77, 1], [79, 2], null, [77, 2], null, null,
  // Bar 3 (C)
  [76, 4], null, null, null, [72, 2], null, null, null,
  // Bar 4 (Bbmaj7)
  [74, 2], null, [77, 1], [82, 2], null, [81, 2], null, null,
  // Bar 5 (F/A)
  [79, 2], null, [77, 1], [72, 3], null, null, null, null,
  // Bar 6 (Gm7)
  [74, 2], null, [77, 1], [79, 2], null, [77, 1], [74, 2], null,
  // Bar 7 (C7)
  [76, 4], null, null, null, null, null, null, null,
  // Bar 8 (Bbmaj7)
  [82, 2], null, [81, 1], [77, 2], null, [79, 2], null, null,
  // Bar 9 (C7)
  [76, 3], null, null, [72, 1], [76, 2], null, [79, 2], null,
  // Bar 10 (Am7)
  [81, 2], null, [79, 1], [76, 2], null, [72, 2], null, null,
  // Bar 11 (Dm7)
  [74, 4], null, null, null, [77, 2], null, null, null,
  // Bar 12 (Gm7)
  [79, 2], null, [81, 1], [82, 2], null, [81, 1], [79, 2], null,
  // Bar 13 (C7)
  [76, 2], null, [79, 1], [84, 3], null, null, [79, 2], null,
  // Bar 14 (Fmaj7)
  [77, 5], null, null, null, null, [72, 1], [74, 2], null,
  // Bar 15 (C9sus4 -> turnaround)
  [72, 4], null, null, null, null, null, null, null,
];

// ============================================================================
// BATTLE TOWER LOUNGE TRACK — Stylish, upbeat 4/4 C Dorian / Eb Major (~122 BPM)
// 8 bars x 8 eighth-note steps = 64 steps
// ============================================================================
interface TowerChord {
  bass: number;
  pad: [number, number, number];
}

const TOWER_CHORDS: readonly TowerChord[] = [
  { bass: 48, pad: [60, 63, 67] }, // Cm
  { bass: 44, pad: [56, 60, 63] }, // Ab
  { bass: 41, pad: [53, 56, 60] }, // Fm
  { bass: 43, pad: [55, 60, 62] }, // Gsus4
  { bass: 39, pad: [58, 63, 67] }, // Eb
  { bass: 46, pad: [58, 62, 65] }, // Bb
  { bass: 44, pad: [56, 60, 63] }, // Ab
  { bass: 43, pad: [55, 59, 62] }, // G
];

const TOWER_MELODY: readonly NoteCell[] = [
  // Bar 0 (Cm)
  [72, 2], null, [75, 1], [79, 2], null, [77, 1], [75, 2], null,
  // Bar 1 (Ab)
  [72, 2], null, [70, 1], [68, 3], null, null, null, null,
  // Bar 2 (Fm)
  [68, 1], [72, 1], [75, 2], null, [77, 2], null, [75, 2], null,
  // Bar 3 (Gsus4)
  [74, 3], null, null, [72, 1], [74, 2], null, null, null,
  // Bar 4 (Eb)
  [75, 2], null, [79, 1], [82, 2], null, [79, 1], [75, 2], null,
  // Bar 5 (Bb)
  [77, 2], null, [75, 1], [74, 3], null, null, null, null,
  // Bar 6 (Ab)
  [72, 1], [75, 1], [79, 2], null, [75, 2], null, [72, 2], null,
  // Bar 7 (G)
  [74, 4], null, null, null, null, null, null, null,
];

// ============================================================================
// PACK ALTAR TRACK — Mystical Shimmering F Lydian Bed
// 8 bars x 8 eighth-note steps = 64 steps
// ============================================================================
const PACK_CHORDS: readonly { pad: [number, number, number]; arp: readonly number[] }[] = [
  { pad: [53, 57, 60], arp: [65, 69, 72, 76, 77, 76, 72, 69] }, // Fmaj7
  { pad: [53, 59, 62], arp: [67, 71, 74, 79, 74, 71, 67, 71] }, // G/F
  { pad: [52, 55, 59], arp: [64, 67, 71, 76, 79, 76, 71, 67] }, // Em7
  { pad: [57, 60, 64], arp: [69, 72, 76, 81, 76, 72, 69, 72] }, // Am7
  { pad: [50, 53, 57], arp: [62, 65, 69, 74, 76, 74, 69, 65] }, // Dm9
  { pad: [48, 52, 55], arp: [60, 64, 67, 72, 76, 72, 67, 64] }, // Cmaj7
  { pad: [46, 50, 53], arp: [58, 62, 65, 70, 74, 70, 65, 62] }, // Bbmaj7
  { pad: [48, 53, 55], arp: [60, 65, 67, 72, 74, 72, 67, 65] }, // Csus4
];

// ============================================================================
// BATTLE TRACK — Energetic Pokemon League / Hearthstone Duel in D Minor
// 16 bars x 8 eighth-note steps = 128 steps (transposed per BoardThemeId)
// ============================================================================
interface BattleChord {
  root: number;
  triad: [number, number, number];
}

// Natural minor chords relative to D (50): Dm, Bb(46), C(48), Am(45), F(53), Gm(43), A(45)
const BATTLE_CHORDS_MINOR: readonly BattleChord[] = [
  { root: 38, triad: [50, 53, 57] },
  { root: 38, triad: [50, 53, 57] },
  { root: 34, triad: [46, 50, 53] },
  { root: 36, triad: [48, 52, 55] },
  { root: 38, triad: [50, 53, 57] },
  { root: 45, triad: [57, 60, 64] },
  { root: 34, triad: [46, 50, 53] },
  { root: 36, triad: [48, 52, 55] },
  { root: 41, triad: [53, 57, 60] },
  { root: 36, triad: [48, 52, 55] },
  { root: 43, triad: [55, 58, 62] },
  { root: 38, triad: [50, 53, 57] },
  { root: 34, triad: [46, 50, 53] },
  { root: 36, triad: [48, 52, 55] },
  { root: 45, triad: [57, 61, 64] },
  { root: 38, triad: [50, 53, 57] },
];

const BATTLE_CHORDS_MAJOR: readonly BattleChord[] = [
  { root: 38, triad: [50, 54, 57] },
  { root: 38, triad: [50, 54, 57] },
  { root: 43, triad: [55, 59, 62] },
  { root: 45, triad: [57, 61, 64] },
  { root: 38, triad: [50, 54, 57] },
  { root: 47, triad: [59, 62, 66] },
  { root: 43, triad: [55, 59, 62] },
  { root: 45, triad: [57, 61, 64] },
  { root: 43, triad: [55, 59, 62] },
  { root: 45, triad: [57, 61, 64] },
  { root: 42, triad: [54, 57, 61] },
  { root: 47, triad: [59, 62, 66] },
  { root: 43, triad: [55, 59, 62] },
  { root: 45, triad: [57, 61, 64] },
  { root: 45, triad: [57, 61, 64] },
  { root: 38, triad: [50, 54, 57] },
];

const BATTLE_MELODY_MINOR: readonly NoteCell[] = [
  [62, 1], [65, 1], [69, 2], null, [67, 1], [65, 1], [69, 2], null,
  [74, 2], null, [72, 1], [69, 1], [67, 2], null, null, null,
  [70, 1], [69, 1], [65, 2], null, [62, 1], [65, 1], [70, 2], null,
  [72, 2], null, [70, 1], [67, 1], [69, 3], null, null, null,
  [62, 1], [65, 1], [69, 1], [74, 2], null, [72, 1], [69, 2], null,
  [76, 2], null, [74, 1], [72, 1], [69, 3], null, null, null,
  [70, 2], null, [69, 1], [67, 1], [65, 2], null, [67, 2], null,
  [72, 3], null, null, [70, 1], [67, 2], null, null, null,
  [77, 2], null, [76, 1], [74, 1], [72, 2], null, [69, 2], null,
  [76, 2], null, [74, 1], [72, 1], [67, 3], null, null, null,
  [74, 2], null, [72, 1], [70, 1], [67, 2], null, [70, 2], null,
  [69, 3], null, null, [65, 1], [62, 2], null, null, null,
  [70, 1], [74, 1], [77, 2], null, [74, 1], [70, 1], [69, 2], null,
  [72, 1], [76, 1], [79, 2], null, [76, 1], [72, 1], [74, 2], null,
  [76, 2], null, [74, 1], [73, 1], [69, 2], null, [73, 2], null,
  [74, 4], null, null, null, null, null, null, null,
];

const BATTLE_MELODY_MAJOR: readonly NoteCell[] = [
  [62, 1], [66, 1], [69, 2], null, [71, 1], [69, 1], [74, 2], null,
  [78, 2], null, [76, 1], [74, 1], [69, 2], null, null, null,
  [71, 1], [74, 1], [79, 2], null, [78, 1], [74, 1], [71, 2], null,
  [76, 2], null, [74, 1], [73, 1], [69, 3], null, null, null,
  [62, 1], [66, 1], [69, 1], [74, 2], null, [76, 1], [78, 2], null,
  [79, 2], null, [78, 1], [74, 1], [71, 3], null, null, null,
  [74, 2], null, [71, 1], [69, 1], [67, 2], null, [71, 2], null,
  [73, 3], null, null, [74, 1], [76, 2], null, null, null,
  [79, 2], null, [78, 1], [74, 1], [71, 2], null, [74, 2], null,
  [76, 2], null, [74, 1], [73, 1], [69, 3], null, null, null,
  [78, 2], null, [76, 1], [73, 1], [69, 2], null, [73, 2], null,
  [74, 3], null, null, [71, 1], [66, 2], null, null, null,
  [71, 1], [74, 1], [79, 2], null, [78, 1], [74, 1], [71, 2], null,
  [73, 1], [76, 1], [81, 2], null, [79, 1], [76, 1], [74, 2], null,
  [76, 2], null, [78, 1], [76, 1], [73, 2], null, [76, 2], null,
  [74, 4], null, null, null, null, null, null, null,
];

const LOOKAHEAD_MS = 85;
const SCHEDULE_AHEAD_SECS = 0.28;

function normalizeTrack(track: BgmTrack): Exclude<BgmTrack, 'tavern'> {
  return track === 'tavern' ? 'center' : track;
}

export class BgmSequencer {
  private track: BgmTrack | null = null;
  private boardTheme: BoardThemeId = 'saffron-psychic-gym';
  private intensity: BattleIntensity = 'normal';
  private timerId: ReturnType<typeof setInterval> | null = null;
  private stepIndex = 0;
  private nextStepTime = 0;
  private ctx: BgmAudioContext | null = null;
  private outputNode: unknown = null;
  private getNoiseBuffer: (() => AudioBuffer | null) | null = null;

  getTrack(): BgmTrack | null {
    return this.track;
  }

  getBoardTheme(): BoardThemeId {
    return this.boardTheme;
  }

  getIntensity(): BattleIntensity {
    return this.intensity;
  }

  isRunning(): boolean {
    return this.timerId !== null;
  }

  setIntensity(intensity: BattleIntensity): void {
    this.intensity = intensity;
  }

  start(
    ctx: BgmAudioContext,
    outputNode: unknown,
    track: BgmTrack,
    options?: BgmOptions,
    getNoiseBuffer?: () => AudioBuffer | null,
  ): boolean {
    const nextTheme = options?.boardTheme ?? this.boardTheme;
    const nextIntensity = options?.intensity ?? this.intensity;

    const sameTrack =
      this.timerId !== null &&
      this.ctx === ctx &&
      this.track !== null &&
      normalizeTrack(this.track) === normalizeTrack(track) &&
      (normalizeTrack(track) !== 'battle' || this.boardTheme === nextTheme);

    this.boardTheme = nextTheme;
    this.intensity = nextIntensity;

    if (sameTrack) {
      this.track = track;
      return true;
    }

    this.stop();
    this.ctx = ctx;
    this.outputNode = outputNode;
    this.track = track;
    this.getNoiseBuffer = getNoiseBuffer ?? null;
    this.stepIndex = 0;
    this.nextStepTime = ctx.currentTime + 0.04;

    this.tick();
    this.timerId = setInterval(() => this.tick(), LOOKAHEAD_MS);
    return true;
  }

  stop(): void {
    if (this.timerId !== null) {
      clearInterval(this.timerId);
      this.timerId = null;
    }
    this.track = null;
    this.ctx = null;
    this.outputNode = null;
    this.getNoiseBuffer = null;
    this.stepIndex = 0;
  }

  private getStepDuration(): number {
    const mode = this.track ? normalizeTrack(this.track) : 'center';
    if (mode === 'center') {
      // Warm 4/4 Pokémon Center Lounge (~106 BPM -> 0.283s per 8th note)
      return 60 / (106 * 2);
    }
    if (mode === 'tower') {
      // Stylish 4/4 Battle Tower Lounge (~122 BPM -> 0.246s per 8th note)
      return 60 / (122 * 2);
    }
    if (mode === 'pack') {
      // Floating 4/4 magical altar (~108 BPM -> 0.278s per 8th note)
      return 60 / (108 * 2);
    }
    const profile = ARENA_PROFILES[this.boardTheme] ?? DEFAULT_ARENA_PROFILE;
    const effectiveBpm = this.intensity === 'high' ? profile.bpm * 1.07 : profile.bpm;
    return 60 / (effectiveBpm * 2);
  }

  private tick(): void {
    const ctx = this.ctx;
    if (!ctx || !this.track || !this.outputNode) return;
    if (ctx.state === 'suspended' || ctx.state === 'closed') return;

    const now = ctx.currentTime;
    if (this.nextStepTime < now - 0.15) {
      this.nextStepTime = now + 0.03;
    }

    const stepDur = this.getStepDuration();
    let safety = 0;
    while (this.nextStepTime < now + SCHEDULE_AHEAD_SECS && safety < 16) {
      this.scheduleStep(ctx, this.stepIndex, this.nextStepTime, stepDur);
      this.nextStepTime += stepDur;
      this.stepIndex += 1;
      safety += 1;
    }
  }

  private scheduleStep(ctx: BgmAudioContext, step: number, time: number, stepDur: number): void {
    if (!this.track) return;
    switch (normalizeTrack(this.track)) {
      case 'center':
        this.scheduleCenterStep(ctx, step % 128, time, stepDur);
        break;
      case 'tower':
        this.scheduleTowerStep(ctx, step % 64, time, stepDur);
        break;
      case 'pack':
        this.schedulePackStep(ctx, step % 64, time, stepDur);
        break;
      case 'battle':
        this.scheduleBattleStep(ctx, step % 128, time, stepDur);
        break;
    }
  }

  private scheduleCenterStep(ctx: BgmAudioContext, step: number, time: number, stepDur: number): void {
    const bar = Math.floor(step / 8);
    const beat = step % 8;
    const chord = CENTER_CHORDS[bar];

    // 1. Warm Rhodes-style electric piano chords on beats 0 and 4
    if (beat === 0 || beat === 4) {
      for (const midi of chord.ep) {
        this.playVoice(ctx, {
          time,
          freq: midiToHz(midi),
          duration: stepDur * (beat === 0 ? 4.2 : 3.8),
          wave: 'triangle',
          gain: beat === 0 ? 0.052 : 0.038,
          attack: 0.022,
          cutoffStart: 1350,
          cutoffEnd: 580,
          detune: 3,
        });
      }
    }

    // 2. Smooth warm walking bass on beats 0 and 4 (with gentle passing note on 6)
    if (beat === 0 || beat === 4) {
      const bassMidi = beat === 0 ? chord.bass[0] : chord.bass[1];
      this.playVoice(ctx, {
        time,
        freq: midiToHz(bassMidi),
        duration: stepDur * 3.4,
        wave: 'sine',
        gain: beat === 0 ? 0.16 : 0.125,
        attack: 0.018,
        cutoffStart: 360,
        cutoffEnd: 220,
      });
    }

    // 3. Delicate healing glockenspiel sparkles on quarter beats
    if (beat % 2 === 0) {
      const bellMidi = chord.bell[beat / 2];
      this.playVoice(ctx, {
        time,
        freq: midiToHz(bellMidi),
        duration: stepDur * 1.9,
        wave: 'sine',
        gain: beat === 0 ? 0.055 : 0.038,
        attack: 0.006,
      });
    }

    // 4. Feather-light lounge shaker pulse
    if (beat === 2 || beat === 6) {
      this.playNoiseTick(ctx, time, 0.038, 4600, 0.013);
    }

    // 5. Singing warm flute melody
    const cell = CENTER_MELODY[step];
    if (cell) {
      const [midi, lenSteps] = cell;
      const dur = lenSteps * stepDur * 0.94;
      this.playVoice(ctx, {
        time,
        freq: midiToHz(midi),
        duration: dur,
        wave: 'sine',
        gain: 0.135,
        attack: 0.028,
        cutoffStart: 2600,
        cutoffEnd: 1500,
      });
      this.playVoice(ctx, {
        time,
        freq: midiToHz(midi + 12),
        duration: dur * 0.65,
        wave: 'sine',
        gain: 0.022,
        attack: 0.032,
      });
    }
  }

  private scheduleTowerStep(ctx: BgmAudioContext, step: number, time: number, stepDur: number): void {
    const bar = Math.floor(step / 8);
    const beat = step % 8;
    const chord = TOWER_CHORDS[bar];

    // 1. Syncopated lounge-funk electric piano comping (beats 0, 3, 6)
    if (beat === 0 || beat === 3 || beat === 6) {
      for (const midi of chord.pad) {
        this.playVoice(ctx, {
          time,
          freq: midiToHz(midi),
          duration: stepDur * 2.1,
          wave: 'triangle',
          gain: 0.055,
          attack: 0.012,
          cutoffStart: 1600,
          cutoffEnd: 620,
          detune: 4,
        });
      }
    }

    // 2. Bouncy groovy bassline
    if (beat === 0 || beat === 2 || beat === 4 || beat === 7) {
      const shift = beat === 2 ? 7 : beat === 7 ? 12 : 0;
      this.playVoice(ctx, {
        time,
        freq: midiToHz(chord.bass + shift),
        duration: stepDur * 1.4,
        wave: 'triangle',
        gain: beat === 0 ? 0.15 : 0.11,
        attack: 0.008,
        cutoffStart: 540,
        cutoffEnd: 240,
      });
    }

    // 3. Light crisp challenger groove
    if (beat === 0 || beat === 4) {
      this.playPercKick(ctx, time, 110, 48, 0.095, 0.1);
    }
    if (beat === 2 || beat === 6) {
      this.playNoiseTick(ctx, time, 0.055, 2200, 0.032);
    }
    if (beat % 2 === 1) {
      this.playNoiseTick(ctx, time, 0.024, 6200, 0.014);
    }

    // 4. Crisp marimba / bell challenger melody
    const cell = TOWER_MELODY[step];
    if (cell) {
      const [midi, lenSteps] = cell;
      const dur = lenSteps * stepDur * 0.88;
      this.playVoice(ctx, {
        time,
        freq: midiToHz(midi),
        duration: dur,
        wave: 'triangle',
        gain: 0.125,
        attack: 0.008,
        cutoffStart: 2400,
        cutoffEnd: 950,
      });
    }
  }

  private schedulePackStep(ctx: BgmAudioContext, step: number, time: number, stepDur: number): void {
    const bar = Math.floor(step / 8);
    const beat = step % 8;
    const chord = PACK_CHORDS[bar];

    if (beat === 0) {
      for (const midi of chord.pad) {
        this.playVoice(ctx, {
          time,
          freq: midiToHz(midi),
          duration: stepDur * 8.2,
          wave: 'triangle',
          gain: 0.055,
          attack: 0.32,
          cutoffStart: 880,
          cutoffEnd: 620,
          detune: 4,
        });
      }
    }

    const arpMidi = chord.arp[beat];
    this.playVoice(ctx, {
      time,
      freq: midiToHz(arpMidi),
      duration: stepDur * 2.4,
      wave: 'triangle',
      gain: beat === 0 ? 0.1 : 0.07,
      attack: 0.008,
      cutoffStart: 2800,
      cutoffEnd: 750,
    });

    if (beat === 0 || beat === 4 || beat === 6) {
      this.playVoice(ctx, {
        time,
        freq: midiToHz(arpMidi + 12),
        duration: stepDur * 2.1,
        wave: 'sine',
        gain: 0.045,
        attack: 0.01,
      });
    }
  }

  private scheduleBattleStep(ctx: BgmAudioContext, step: number, time: number, stepDur: number): void {
    const profile = ARENA_PROFILES[this.boardTheme] ?? DEFAULT_ARENA_PROFILE;
    const bar = Math.floor(step / 8);
    const beat = step % 8;
    const chords = profile.majorFeel ? BATTLE_CHORDS_MAJOR : BATTLE_CHORDS_MINOR;
    const melody = profile.majorFeel ? BATTLE_MELODY_MAJOR : BATTLE_MELODY_MINOR;
    const chord = chords[bar];
    const tShift = profile.transpose;
    const isHigh = this.intensity === 'high';

    const bassPattern = [0, 0, 12, 0, 7, 0, 12, 7];
    const bassMidi = chord.root + tShift + bassPattern[beat];
    this.playVoice(ctx, {
      time,
      freq: midiToHz(bassMidi),
      duration: stepDur * 0.82,
      wave: 'triangle',
      gain: beat % 2 === 0 ? 0.16 : 0.115,
      attack: 0.008,
      cutoffStart: 560,
      cutoffEnd: 240,
    });
    if (beat === 0 || beat === 4) {
      this.playVoice(ctx, {
        time,
        freq: midiToHz(chord.root + tShift),
        duration: stepDur * 1.4,
        wave: 'sine',
        gain: 0.13,
        attack: 0.01,
      });
    }

    if (beat === 0 || beat === 4 || ((bar >= 8 || isHigh) && beat === 6)) {
      for (const note of chord.triad) {
        this.playVoice(ctx, {
          time,
          freq: midiToHz(note + tShift),
          duration: stepDur * 1.8,
          wave: 'triangle',
          gain: 0.045,
          attack: 0.015,
          cutoffStart: 1200,
          cutoffEnd: 520,
          detune: 5,
        });
      }
    }

    if (beat === 0 || beat === 4 || (isHigh && beat === 5)) {
      this.playPercKick(ctx, time, 125, 48, 0.11, isHigh ? 0.16 : 0.13);
    }
    if (beat === 2 || beat === 6) {
      this.playNoiseTick(ctx, time, 0.085, 1650, isHigh ? 0.065 : 0.05);
    }
    if (beat % 2 === 1 || isHigh) {
      this.playNoiseTick(ctx, time, 0.028, 6200, isHigh ? 0.026 : 0.016);
    }

    const cell = melody[step];
    if (cell) {
      const [midi, lenSteps] = cell;
      const dur = lenSteps * stepDur * 0.9;
      this.playVoice(ctx, {
        time,
        freq: midiToHz(midi + tShift),
        duration: dur,
        wave: profile.leadWave,
        gain: profile.leadWave === 'sawtooth' || profile.leadWave === 'square' ? 0.075 : 0.12,
        attack: 0.012,
        cutoffStart: profile.leadCutoff,
        cutoffEnd: Math.max(520, profile.leadCutoff * 0.45),
        detune: 3,
      });
      if (isHigh && lenSteps >= 2) {
        this.playVoice(ctx, {
          time,
          freq: midiToHz(midi + tShift + 12),
          duration: dur * 0.75,
          wave: 'sine',
          gain: 0.038,
          attack: 0.016,
        });
      }
    }
  }

  private playVoice(
    ctx: BgmAudioContext,
    opts: {
      time: number;
      freq: number;
      duration: number;
      wave: OscillatorType;
      gain: number;
      attack: number;
      cutoffStart?: number;
      cutoffEnd?: number;
      detune?: number;
    },
  ): void {
    try {
      const osc = ctx.createOscillator();
      const gainNode = ctx.createGain();
      osc.type = opts.wave;
      osc.frequency.setValueAtTime(Math.max(20, opts.freq), opts.time);
      if (opts.detune && osc.detune) {
        osc.detune.setValueAtTime(opts.detune, opts.time);
      }

      const end = opts.time + Math.max(0.03, opts.duration);
      const peakTime = opts.time + Math.min(opts.attack, opts.duration * 0.45);
      gainNode.gain.setValueAtTime(0.0001, opts.time);
      if (typeof gainNode.gain.linearRampToValueAtTime === 'function') {
        gainNode.gain.linearRampToValueAtTime(opts.gain, peakTime);
      } else {
        gainNode.gain.setValueAtTime(opts.gain, peakTime);
      }
      if (typeof gainNode.gain.exponentialRampToValueAtTime === 'function') {
        gainNode.gain.exponentialRampToValueAtTime(0.0001, end);
      }

      if (opts.cutoffStart && typeof ctx.createBiquadFilter === 'function') {
        const filter = ctx.createBiquadFilter();
        filter.type = 'lowpass';
        filter.Q.setValueAtTime(0.9, opts.time);
        filter.frequency.setValueAtTime(opts.cutoffStart, opts.time);
        if (
          opts.cutoffEnd &&
          opts.cutoffEnd !== opts.cutoffStart &&
          typeof filter.frequency.exponentialRampToValueAtTime === 'function'
        ) {
          filter.frequency.exponentialRampToValueAtTime(opts.cutoffEnd, end);
        }
        osc.connect(filter);
        filter.connect(gainNode);
      } else {
        osc.connect(gainNode);
      }

      gainNode.connect(this.outputNode);
      osc.start(opts.time);
      osc.stop(end + 0.025);
    } catch {
      // Never throw during procedural music scheduling.
    }
  }

  private playPercKick(
    ctx: BgmAudioContext,
    time: number,
    startHz: number,
    endHz: number,
    duration: number,
    peakGain: number,
  ): void {
    try {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = 'sine';
      osc.frequency.setValueAtTime(startHz, time);
      if (typeof osc.frequency.exponentialRampToValueAtTime === 'function') {
        osc.frequency.exponentialRampToValueAtTime(endHz, time + duration);
      }
      gain.gain.setValueAtTime(0.0001, time);
      if (typeof gain.gain.linearRampToValueAtTime === 'function') {
        gain.gain.linearRampToValueAtTime(peakGain, time + 0.005);
      } else {
        gain.gain.setValueAtTime(peakGain, time + 0.005);
      }
      if (typeof gain.gain.exponentialRampToValueAtTime === 'function') {
        gain.gain.exponentialRampToValueAtTime(0.0001, time + duration);
      }
      osc.connect(gain);
      gain.connect(this.outputNode);
      osc.start(time);
      osc.stop(time + duration + 0.02);
    } catch {
      // Ignore synthesis errors.
    }
  }

  private playNoiseTick(
    ctx: BgmAudioContext,
    time: number,
    duration: number,
    centerHz: number,
    peakGain: number,
  ): void {
    try {
      const buffer = this.getNoiseBuffer?.();
      if (!buffer || typeof ctx.createBufferSource !== 'function') return;
      const src = ctx.createBufferSource();
      src.buffer = buffer;
      const gain = ctx.createGain();
      gain.gain.setValueAtTime(0.0001, time);
      if (typeof gain.gain.linearRampToValueAtTime === 'function') {
        gain.gain.linearRampToValueAtTime(peakGain, time + 0.004);
      } else {
        gain.gain.setValueAtTime(peakGain, time + 0.004);
      }
      if (typeof gain.gain.exponentialRampToValueAtTime === 'function') {
        gain.gain.exponentialRampToValueAtTime(0.0001, time + duration);
      }
      if (typeof ctx.createBiquadFilter === 'function') {
        const filter = ctx.createBiquadFilter();
        filter.type = 'bandpass';
        filter.frequency.setValueAtTime(centerHz, time);
        filter.Q.setValueAtTime(1.4, time);
        src.connect(filter);
        filter.connect(gain);
      } else {
        src.connect(gain);
      }
      gain.connect(this.outputNode);
      src.start(time, Math.random() * 0.5, duration + 0.02);
      src.stop(time + duration + 0.02);
    } catch {
      // Ignore synthesis errors.
    }
  }
}
