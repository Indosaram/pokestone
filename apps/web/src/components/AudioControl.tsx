import { useEffect, useRef, useState } from 'react';
import { matchAudio, type MatchAudioEngine } from '../audio/matchAudio';
import { t } from '../i18n';
import { GameIcon } from './GameIcon';

export interface AudioControlProps {
  variant?: 'bar' | 'match';
  popoverDirection?: 'up' | 'down';
  audio?: MatchAudioEngine;
}

export function AudioControl({
  variant = 'bar',
  popoverDirection,
  audio = matchAudio,
}: AudioControlProps) {
  const [settings, setSettings] = useState(() => audio.getSettings());
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement | null>(null);

  const direction = popoverDirection ?? (variant === 'bar' ? 'up' : 'down');

  useEffect(() => {
    setSettings(audio.getSettings());
    return audio.subscribe(() => {
      setSettings(audio.getSettings());
    });
  }, [audio]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    window.addEventListener('pointerdown', onPointerDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [open]);

  const bgmPercent = Math.round(settings.bgmVolume * 100);
  const sfxPercent = Math.round(settings.sfxVolume * 100);
  const effectivelyMuted = settings.muted || (bgmPercent === 0 && sfxPercent === 0);

  const handleToggleMute = () => {
    const nextMuted = audio.toggleMute();
    if (!nextMuted) {
      audio.unlock();
      audio.playUiClick();
    }
  };

  const handleBgmChange = (value: number) => {
    const ratio = value / 100;
    if (ratio > 0 && settings.muted) {
      audio.setMuted(false);
    }
    audio.setBgmVolume(ratio);
    if (ratio > 0) audio.unlock();
  };

  const handleSfxChange = (value: number) => {
    const ratio = value / 100;
    if (ratio > 0 && settings.muted) {
      audio.setMuted(false);
    }
    audio.setSfxVolume(ratio);
  };

  return (
    <div ref={rootRef} className="relative inline-flex items-center gap-2">
      {variant === 'match' ? (
        <>
          <button
            type="button"
            data-testid="match-audio-mute-btn"
            aria-pressed={settings.muted}
            aria-label={settings.muted ? t('Unmute Match Audio') : t('Mute Match Audio')}
            title={settings.muted ? t('Unmute Match Audio') : t('Mute Match Audio')}
            onClick={handleToggleMute}
            className="pkst-stud"
          >
            <GameIcon name={effectivelyMuted ? 'muted' : 'sound'} className="h-5 w-5" />
          </button>
          <button
            type="button"
            data-testid="match-audio-mixer-btn"
            aria-expanded={open}
            aria-haspopup="dialog"
            aria-label={t('Audio Settings')}
            title={t('Audio Settings')}
            onClick={() => {
              audio.unlock();
              audio.playUiClick();
              setOpen((prev) => !prev);
            }}
            className="pkst-stud"
          >
            <GameIcon name="music" className="h-5 w-5" />
          </button>
        </>
      ) : (
        <button
          type="button"
          data-testid="audio-control-btn"
          aria-expanded={open}
          aria-haspopup="dialog"
          aria-label={t('Audio Settings')}
          title={t('Audio Settings')}
          onClick={() => {
            audio.unlock();
            audio.playUiClick();
            setOpen((prev) => !prev);
          }}
          className="pk-btn pk-btn--stone pk-btn--small !px-2.5"
        >
          <GameIcon name={effectivelyMuted ? 'muted' : 'sound'} className="h-4 w-4" />
        </button>
      )}

      {open && (
        <div
          role="dialog"
          aria-label={t('Audio Settings')}
          data-testid="audio-mixer-popover"
          data-direction={direction}
          className="pk-wood pk-audio-popover"
        >
          <div className="flex items-center justify-between gap-3">
            <span className="pk-title text-[18px]">{t('Sound')}</span>
            <button
              type="button"
              data-testid="audio-mute-toggle"
              aria-pressed={settings.muted}
              onClick={handleToggleMute}
              className="pk-btn pk-btn--stone pk-btn--small !gap-1.5 !px-2.5"
            >
              <GameIcon name={effectivelyMuted ? 'muted' : 'sound'} className="h-4 w-4" />
              <span>{settings.muted ? t('Muted') : t('On')}</span>
            </button>
          </div>

          <label className="flex flex-col gap-1">
            <span className="flex items-center justify-between text-[15px] font-semibold text-[#ffe6b4]">
              <span>{t('Music')}</span>
              <span className="tabular-nums">{bgmPercent}%</span>
            </span>
            <input
              type="range"
              min={0}
              max={100}
              value={bgmPercent}
              data-testid="audio-bgm-slider"
              aria-label={t('Music volume')}
              onChange={(e) => handleBgmChange(Number(e.target.value))}
              className="pk-slider"
            />
          </label>

          <label className="flex flex-col gap-1">
            <span className="flex items-center justify-between text-[15px] font-semibold text-[#ffe6b4]">
              <span>{t('Effects')}</span>
              <span className="tabular-nums">{sfxPercent}%</span>
            </span>
            <input
              type="range"
              min={0}
              max={100}
              value={sfxPercent}
              data-testid="audio-sfx-slider"
              aria-label={t('Effects volume')}
              onChange={(e) => handleSfxChange(Number(e.target.value))}
              onPointerUp={() => audio.playUiSelect()}
              onKeyUp={() => audio.playUiSelect()}
              className="pk-slider"
            />
          </label>
        </div>
      )}
    </div>
  );
}

export default AudioControl;
