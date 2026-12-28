export type InputMode = 'drag' | 'click' | 'touch' | 'keyboard';

export interface GestureMeta {
  input_mode: InputMode;
  gesture_ms?: number;
  pointer_samples?: number;
  is_trusted?: boolean;
}

export interface ActionClientMeta extends GestureMeta {
  tab_blur_count?: number;
  ms_since_focus?: number;
}

class MatchInputTelemetry {
  private tabBlurCount = 0;
  private lastFocusAt = Date.now();
  private pendingGesture: { meta: GestureMeta; recordedAt: number } | null = null;
  private listening = false;

  ensureListeners(): void {
    if (this.listening || typeof window === 'undefined' || typeof document === 'undefined') {
      return;
    }
    this.listening = true;
    window.addEventListener('blur', this.onBlur);
    window.addEventListener('focus', this.onFocus);
    document.addEventListener('visibilitychange', this.onVisibilityChange);
  }

  private onBlur = (): void => {
    this.tabBlurCount += 1;
  };

  private onFocus = (): void => {
    this.lastFocusAt = Date.now();
  };

  private onVisibilityChange = (): void => {
    if (document.visibilityState === 'hidden') {
      this.tabBlurCount += 1;
    } else if (document.visibilityState === 'visible') {
      this.lastFocusAt = Date.now();
    }
  };

  resetTurn(): void {
    this.ensureListeners();
    this.tabBlurCount = 0;
  }

  recordGesture(meta: GestureMeta): void {
    this.ensureListeners();
    this.pendingGesture = {
      meta,
      recordedAt: Date.now(),
    };
  }

  /**
   * Builds a lightweight corroborating `ActionClientMeta` from an explicit gesture
   * or the most recent gesture within the last 2 seconds. Returns `undefined` when
   * no user gesture occurred (e.g. direct unit-test calls to `MatchClient.sendAction`).
   */
  consumeActionMeta(explicit?: GestureMeta | ActionClientMeta): ActionClientMeta | undefined {
    const now = Date.now();
    let base: GestureMeta | undefined = explicit;
    if (!base && this.pendingGesture && now - this.pendingGesture.recordedAt <= 2_000) {
      base = this.pendingGesture.meta;
    }
    this.pendingGesture = null;
    if (!base) {
      return undefined;
    }
    const msSinceFocus = Math.max(0, Math.min(3_600_000, now - this.lastFocusAt));
    return {
      input_mode: base.input_mode,
      ...(typeof base.gesture_ms === 'number'
        ? { gesture_ms: Math.max(0, Math.min(600_000, Math.round(base.gesture_ms))) }
        : {}),
      ...(typeof base.pointer_samples === 'number'
        ? { pointer_samples: Math.max(0, Math.min(65_535, Math.round(base.pointer_samples))) }
        : {}),
      ...(typeof base.is_trusted === 'boolean' ? { is_trusted: base.is_trusted } : {}),
      tab_blur_count: Math.min(65_535, this.tabBlurCount),
      ms_since_focus: msSinceFocus,
    };
  }
}

export const matchInputTelemetry = new MatchInputTelemetry();
