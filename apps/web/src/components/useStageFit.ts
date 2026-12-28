import { useEffect, useState } from 'react';

export const STAGE_WIDTH = 1280;
export const STAGE_HEIGHT = 720;

export interface StageFit {
  scale: number;
  /** Portrait phones show the landscape table turned a quarter turn clockwise. */
  rotated: boolean;
}

function measure(): StageFit {
  const { innerWidth: w, innerHeight: h } = window;
  const rotated = h > w && w < 700;
  const scale = rotated
    ? Math.min(h / STAGE_WIDTH, w / STAGE_HEIGHT)
    : Math.min(w / STAGE_WIDTH, h / STAGE_HEIGHT);
  return { scale, rotated };
}

/** Fits the fixed 1280x720 table to the window, so every size keeps one layout. */
export function useStageFit(): StageFit {
  const [fit, setFit] = useState(measure);
  useEffect(() => {
    const update = () => setFit(measure());
    window.addEventListener('resize', update);
    return () => window.removeEventListener('resize', update);
  }, []);
  return fit;
}
