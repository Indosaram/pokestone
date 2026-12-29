import { useEffect, useRef } from 'react';
import * as THREE from 'three';
import { FX_CLEAR_ALPHA, FxEngine } from './fxEngine';

export interface FxSurfaceProps {
  onReady: (fx: FxEngine) => void;
  className?: string;
}

/** True when the visitor asked for less motion, or the browser cannot animate elements at all. */
export function prefersReducedMotion(): boolean {
  if (typeof Element.prototype.animate !== 'function') return true;
  return typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/** Transparent effects canvas for screens without a battlefield. Coordinates are its own CSS pixels. */
export function FxSurface({ onReady, className = '' }: FxSurfaceProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const readyRef = useRef(onReady);
  readyRef.current = onReady;

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || typeof WebGL2RenderingContext === 'undefined' || prefersReducedMotion()) return;
    const context = canvas.getContext('webgl2', { alpha: true, antialias: false, premultipliedAlpha: true });
    if (!context || context.isContextLost()) return;

    let renderer: THREE.WebGLRenderer;
    try {
      renderer = new THREE.WebGLRenderer({ canvas, context, alpha: true });
    } catch {
      return;
    }
    renderer.setClearColor(0x000000, FX_CLEAR_ALPHA);
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 1.5));
    const scene = new THREE.Scene();
    const camera = new THREE.Camera();
    const fx = new FxEngine();
    scene.add(fx.mesh);

    const fit = () => {
      const w = Math.max(1, canvas.clientWidth);
      const h = Math.max(1, canvas.clientHeight);
      renderer.setSize(w, h, false);
      fx.resize(w, h);
    };
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(canvas);

    let last = performance.now();
    let frame: number | null = null;
    let contextLost = false;
    const tick = (now: number) => {
      if (contextLost || context.isContextLost()) {
        frame = null;
        return;
      }
      fx.update(Math.min(0.05, Math.max(0, (now - last) / 1000)));
      last = now;
      renderer.render(scene, camera);
      frame = requestAnimationFrame(tick);
    };
    const handleContextLost = (event: Event) => {
      event.preventDefault();
      contextLost = true;
      if (frame !== null) {
        cancelAnimationFrame(frame);
        frame = null;
      }
    };
    const handleContextRestored = () => {
      contextLost = false;
      fit();
      last = performance.now();
      if (frame === null) {
        frame = requestAnimationFrame(tick);
      }
    };
    canvas.addEventListener('webglcontextlost', handleContextLost, false);
    canvas.addEventListener('webglcontextrestored', handleContextRestored, false);
    frame = requestAnimationFrame(tick);
    readyRef.current(fx);

    return () => {
      if (frame !== null) cancelAnimationFrame(frame);
      canvas.removeEventListener('webglcontextlost', handleContextLost, false);
      canvas.removeEventListener('webglcontextrestored', handleContextRestored, false);
      observer.disconnect();
      fx.dispose();
      renderer.dispose();
      queueMicrotask(() => {
        if (!canvas.isConnected) {
          renderer.forceContextLoss();
        }
      });
    };
  }, []);

  return <canvas ref={canvasRef} aria-hidden="true" className={`pointer-events-none absolute inset-0 h-full w-full ${className}`} />;
}
