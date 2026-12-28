import '@testing-library/jest-dom/vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  AUDIO_STORAGE_KEY,
  MatchAudioEngine,
  type AudioContextLike,
  type MatchSfxKind,
} from './matchAudio';
import { AudioControl } from '../components/AudioControl';
import { PackOpener } from '../components/PackOpener';

afterEach(() => {
  cleanup();
  window.localStorage.clear();
  vi.useRealTimers();
});

function createMockAudioContext(initialState: 'running' | 'suspended' = 'running') {
  let state: string = initialState;
  const oscStart = vi.fn();
  const oscStop = vi.fn();
  const bufferStart = vi.fn();
  const bufferStop = vi.fn();
  const resumeSpy = vi.fn(() => {
    state = 'running';
    return Promise.resolve();
  });

  const ctx: AudioContextLike = {
    currentTime: 1,
    sampleRate: 44100,
    get state() {
      return state;
    },
    destination: { kind: 'destination' },
    resume: resumeSpy,
    createOscillator: () => ({
      type: 'sine',
      frequency: {
        setValueAtTime: vi.fn(),
        exponentialRampToValueAtTime: vi.fn(),
      },
      detune: {
        setValueAtTime: vi.fn(),
      },
      connect: vi.fn(),
      start: oscStart,
      stop: oscStop,
    }),
    createGain: () => ({
      gain: {
        setValueAtTime: vi.fn(),
        linearRampToValueAtTime: vi.fn(),
        exponentialRampToValueAtTime: vi.fn(),
        setTargetAtTime: vi.fn(),
        cancelScheduledValues: vi.fn(),
      },
      connect: vi.fn(),
    }),
    createBiquadFilter: () => ({
      type: 'lowpass',
      frequency: {
        setValueAtTime: vi.fn(),
        exponentialRampToValueAtTime: vi.fn(),
      },
      Q: {
        setValueAtTime: vi.fn(),
      },
      connect: vi.fn(),
    }),
    createBuffer: (_channels: number, length: number) =>
      ({
        getChannelData: () => new Float32Array(length),
      }) as unknown as AudioBuffer,
    createBufferSource: () => ({
      buffer: null,
      connect: vi.fn(),
      start: bufferStart,
      stop: bufferStop,
    }),
    createDynamicsCompressor: () => ({
      threshold: { setValueAtTime: vi.fn() },
      knee: { setValueAtTime: vi.fn() },
      ratio: { setValueAtTime: vi.fn() },
      attack: { setValueAtTime: vi.fn() },
      release: { setValueAtTime: vi.fn() },
      connect: vi.fn(),
    }),
  };

  return {
    ctx,
    oscStart,
    oscStop,
    bufferStart,
    bufferStop,
    resumeSpy,
    setState(next: string) {
      state = next;
    },
  };
}

describe('MatchAudioEngine SFX & BGM', () => {
  it('synthesizes every SFX kind with rich oscillator + filtered noise layers and handles headless null cleanly', () => {
    const headless = new MatchAudioEngine({ factory: () => null });
    expect(headless.playUiClick()).toBe(false);
    expect(headless.playPackBurst()).toBe(false);
    expect(headless.setBgm('tavern')).toBe(false);
    headless.dispose();

    const mock = createMockAudioContext('running');
    const engine = new MatchAudioEngine({ factory: () => mock.ctx });

    const allKinds: MatchSfxKind[] = [
      'cardFlip',
      'cardDraw',
      'cardPickup',
      'cardPlay',
      'cardBurn',
      'spellCast',
      'summonThud',
      'targetSelect',
      'attackLunge',
      'attackHit',
      'superEffective',
      'notVeryEffective',
      'immune',
      'typeBurstArm',
      'typeBurstDisarm',
      'typeGuardActivate',
      'typeGuardBlock',
      'typeChange',
      'inverseRoom',
      'heroPower',
      'heal',
      'shieldBreak',
      'evolve',
      'abilityTrigger',
      'deathrattle',
      'minionDeath',
      'secretTrigger',
      'weaponEquip',
      'weaponBreak',
      'fatigue',
      'choiceOpen',
      'turnStart',
      'endTurn',
      'ropeTick',
      'toyInteract',
      'matchStart',
      'heroExplosion',
      'victory',
      'draw',
      'defeat',
      'legendaryEntrance',
      'uiClick',
      'uiSelect',
      'uiError',
      'coinClink',
      'deckAdd',
      'deckRemove',
      'deckSave',
      'packGrab',
      'packCharge',
      'packBurst',
      'packRevealRare',
      'packRevealEpic',
      'packRevealLegendary',
      'packRevealGolden',
      'packClaim',
    ];

    for (const kind of allKinds) {
      expect(engine.play(kind)).toBe(true);
    }
    expect(engine.playSpellCast('Fire')).toBe(true);
    mock.oscStart.mockClear();
    expect(engine.playSpellCast('Fire', 0)).toBe(true);
    const baseOscCount = mock.oscStart.mock.calls.length;
    mock.oscStart.mockClear();
    expect(engine.playSpellCast('Fire', 2)).toBe(true);
    expect(mock.oscStart.mock.calls.length).toBeGreaterThan(baseOscCount);
    expect(engine.playAttackHit(8)).toBe(true);
    expect(engine.playPackReveal('Legendary', true)).toBe(true);
    expect(engine.playToyInteract('cinnabar-volcano-caldera')).toBe(true);
    expect(mock.oscStart).toHaveBeenCalled();
    expect(mock.bufferStart).toHaveBeenCalled();

    // Zero SFX volume suppresses SFX cleanly
    engine.setSfxVolume(0);
    mock.oscStart.mockClear();
    expect(engine.playCardFlip()).toBe(false);
    expect(mock.oscStart).not.toHaveBeenCalled();

    engine.dispose();
  });

  it('schedules Pokémon Center, Battle Tower, pack, and arena-themed battle BGM, supports intensity & mute/unmute transitions', () => {
    const mock = createMockAudioContext('running');
    const engine = new MatchAudioEngine({ factory: () => mock.ctx });

    expect(engine.setBgm('center')).toBe(true);
    expect(engine.getActiveBgm()).toBe('center');
    expect(mock.oscStart).toHaveBeenCalled();

    // Switch to Battle Tower lounge BGM
    mock.oscStart.mockClear();
    expect(engine.setBgm('tower')).toBe(true);
    expect(engine.getActiveBgm()).toBe('tower');
    expect(mock.oscStart).toHaveBeenCalled();

    // Switch to pack altar BGM
    mock.oscStart.mockClear();
    expect(engine.setBgm('pack')).toBe(true);
    expect(engine.getActiveBgm()).toBe('pack');
    expect(mock.oscStart).toHaveBeenCalled();

    // Switch to arena-themed battle BGM with high tension
    mock.oscStart.mockClear();
    expect(
      engine.setBgm('battle', {
        boardTheme: 'cinnabar-volcano-caldera',
        intensity: 'high',
      }),
    ).toBe(true);
    expect(engine.getActiveBgm()).toBe('battle');
    expect(mock.oscStart).toHaveBeenCalled();

    // Muting stops active BGM but retains desired track so unmuting resumes it
    engine.setMuted(true);
    expect(engine.getActiveBgm()).toBeNull();
    expect(engine.getDesiredBgm()).toBe('battle');

    engine.setMuted(false);
    expect(engine.getActiveBgm()).toBe('battle');

    // Setting BGM volume to 0 stops BGM scheduling; raising it resumes
    engine.setBgmVolume(0);
    expect(engine.getActiveBgm()).toBeNull();
    engine.setBgmVolume(0.6);
    expect(engine.getActiveBgm()).toBe('battle');

    engine.stopBgm();
    expect(engine.getActiveBgm()).toBeNull();
    expect(engine.getDesiredBgm()).toBeNull();
    engine.dispose();
  });

  it('queues BGM requested while AudioContext is suspended and starts automatically on unlock', async () => {
    const mock = createMockAudioContext('suspended');
    // Keep suspended on initial non-gesture resume attempt
    mock.resumeSpy.mockImplementationOnce(() => Promise.resolve());
    const engine = new MatchAudioEngine({ factory: () => mock.ctx });

    expect(engine.setBgm('tavern')).toBe(false);
    expect(engine.getDesiredBgm()).toBe('tavern');
    expect(engine.getActiveBgm()).toBeNull();

    // Simulate user gesture unlock resolving AudioContext to running
    mock.resumeSpy.mockImplementationOnce(() => {
      mock.setState('running');
      return Promise.resolve();
    });
    engine.unlock();
    await Promise.resolve();

    expect(engine.getActiveBgm()).toBe('tavern');
    engine.dispose();
  });

  it('persists muted, bgmVolume, and sfxVolume in localStorage when persist is enabled', () => {
    const mock = createMockAudioContext('running');
    const engineA = new MatchAudioEngine({
      factory: () => mock.ctx,
      persist: true,
    });
    engineA.setBgmVolume(0.35);
    engineA.setSfxVolume(0.7);
    engineA.setMuted(true);
    engineA.dispose();

    const stored = JSON.parse(window.localStorage.getItem(AUDIO_STORAGE_KEY) ?? '{}');
    expect(stored).toEqual({ muted: true, bgmVolume: 0.35, sfxVolume: 0.7 });

    const engineB = new MatchAudioEngine({
      factory: () => mock.ctx,
      persist: true,
    });
    expect(engineB.getSettings()).toEqual({ muted: true, bgmVolume: 0.35, sfxVolume: 0.7 });
    engineB.dispose();
  });

  it('AudioControl renders bar and match variants, toggles mute, and adjusts BGM/SFX sliders', () => {
    const mock = createMockAudioContext('running');
    const engine = new MatchAudioEngine({ factory: () => mock.ctx });

    const { rerender } = render(<AudioControl variant="bar" audio={engine} />);
    fireEvent.click(screen.getByTestId('audio-control-btn'));
    expect(screen.getByTestId('audio-mixer-popover')).toBeInTheDocument();

    fireEvent.change(screen.getByTestId('audio-bgm-slider'), { target: { value: '30' } });
    expect(engine.getBgmVolume()).toBeCloseTo(0.3, 2);

    fireEvent.change(screen.getByTestId('audio-sfx-slider'), { target: { value: '50' } });
    expect(engine.getSfxVolume()).toBeCloseTo(0.5, 2);

    fireEvent.click(screen.getByTestId('audio-mute-toggle'));
    expect(engine.isMuted()).toBe(true);

    // Dragging a slider above 0 while muted automatically unmutes
    fireEvent.change(screen.getByTestId('audio-bgm-slider'), { target: { value: '60' } });
    expect(engine.isMuted()).toBe(false);
    expect(engine.getBgmVolume()).toBeCloseTo(0.6, 2);

    // Match variant preserves direct match-audio-mute-btn and adds mixer button
    rerender(<AudioControl variant="match" audio={engine} />);
    fireEvent.click(screen.getByTestId('match-audio-mute-btn'));
    expect(engine.isMuted()).toBe(true);
    expect(screen.getByTestId('match-audio-mixer-btn')).toBeInTheDocument();

    engine.dispose();
  });

  it('PackOpener triggers burst, rarity/golden reveal, and claim SFX', () => {
    const mock = createMockAudioContext('running');
    const engine = new MatchAudioEngine({ factory: () => mock.ctx });
    const burstSpy = vi.spyOn(engine, 'playPackBurst');
    const revealSpy = vi.spyOn(engine, 'playPackReveal');
    const claimSpy = vi.spyOn(engine, 'playPackClaim');

    render(<PackOpener demoMode burstDurationMs={0} audio={engine} />);
    fireEvent.click(screen.getByTestId('sealed-pack'));
    expect(burstSpy).toHaveBeenCalledTimes(1);

    for (let i = 0; i < 5; i += 1) {
      fireEvent.click(screen.getByTestId(`pack-card-back-${i}`));
    }
    expect(revealSpy).toHaveBeenCalledTimes(5);
    expect(revealSpy).toHaveBeenCalledWith('Legendary', true);

    fireEvent.click(screen.getByTestId('pack-done-button'));
    expect(claimSpy).toHaveBeenCalledTimes(1);
    engine.dispose();
  });
});
