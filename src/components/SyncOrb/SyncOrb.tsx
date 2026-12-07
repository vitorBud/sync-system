import { useLayoutEffect, useRef } from 'react';
import { createFrameLoop } from '../../design-system/motion/frameLoop';
import { useMotionSettings, type OrbDiagnostics } from '../../design-system/motion/MotionProvider';
import { createOrbScene, paintOrb, type OrbDetail } from './drawOrb';

const profiles = {
  full: { fps: 60, dpr: 1.65, maxPixels: 850 },
  balanced: { fps: 45, dpr: 1.45, maxPixels: 700 },
  economy: { fps: 30, dpr: 1.2, maxPixels: 560 },
} satisfies Record<OrbDetail, { fps: number; dpr: number; maxPixels: number }>;

export function SyncOrb() {
  const ref = useRef<HTMLCanvasElement>(null);
  const elapsed = useRef(7.2);
  const motion = useMotionSettings();
  const { orb, window: windowState, mode } = motion;
  const policy = useRef({ windowState, mode });
  const applyPolicy = useRef<() => void>(undefined);

  useLayoutEffect(() => {
    policy.current = { windowState, mode };
    applyPolicy.current?.();
  }, [mode, windowState]);

  useLayoutEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const surface = canvas.parentElement!;
    let context: CanvasRenderingContext2D | null = null;
    let lost = false;
    let scene: ReturnType<typeof createOrbScene> | undefined;
    let width = 0;
    let height = 0;
    let ratio = 1;
    let withinViewport = false;
    let detail: OrbDetail = 'full';
    let lastMode = policy.current.mode;
    let start = 0;
    let paints = 0;
    let totalPaintMs = 0;
    let totalFrameMs = 0;
    let slowSamples = 0;
    let metrics: Pick<OrbDiagnostics, 'fps' | 'frameMs' | 'paintMs'> = {};

    const report = (state: OrbDiagnostics['state']) => {
      orb.current = {
        state, context: lost ? 'lost' : context ? '2d' : 'unavailable',
        quality: detail, particles: scene?.geometry[detail].particles.length ?? 0,
        size: `${Math.round(width)} × ${Math.round(height)}`, pixelRatio: Number(ratio.toFixed(2)),
        inView: withinViewport, ...metrics,
      };
    };
    const motionAllowed = () => !['off', 'reduced'].includes(policy.current.mode);
    const shouldPlay = () => Boolean(context && scene && !lost && width > 0 && height > 0 &&
      withinViewport && policy.current.windowState.visible && motionAllowed());

    const loop = createFrameLoop({
      request: callback => window.requestAnimationFrame(callback),
      cancel: id => window.cancelAnimationFrame(id),
    }, () => policy.current.windowState.focused ? profiles[detail].fps : 30, (delta, now, frameMs) => {
      if (!shouldPlay()) { reconcile(); return; }
      const before = performance.now();
      elapsed.current += delta / 1000;
      draw(detail === 'full' && policy.current.windowState.focused);
      if (!start) start = now;
      paints++;
      totalPaintMs += performance.now() - before;
      totalFrameMs += frameMs;
      if (now - start < 1000) return;
      const fps = (paints - 1) * 1000 / (now - start);
      const averagePaint = totalPaintMs / paints;
      const averageFrame = totalFrameMs / paints;
      metrics = { fps: Math.round(fps), frameMs: Number(averageFrame.toFixed(1)), paintMs: Number(averagePaint.toFixed(1)) };

      if (policy.current.mode === 'automatic' && policy.current.windowState.focused) {
        slowSamples = averageFrame > 24 || averagePaint > 10 ? slowSamples + 1 : 0;
        if (slowSamples >= 2 && detail !== 'economy') {
          detail = detail === 'full' ? 'balanced' : 'economy';
          slowSamples = 0;
          resize();
        }
      }
      resetSample();
      report('running');
    });

    function resetSample() {
      start = paints = totalPaintMs = totalFrameMs = 0;
    }

    function draw(trails = false) {
      if (!context || !scene || lost || width <= 0 || height <= 0) return;
      paintOrb(context, scene, width, height, elapsed.current, detail, trails);
    }

    function reconcile() {
      const running = shouldPlay();
      loop.setRunning(running);
      if (!running) resetSample();
      const state = !context || lost ? 'canvas-unavailable' : !motionAllowed() ? 'static' :
        running ? 'running' : 'paused';
      surface.dataset.orb = state;
      report(state);
    }

    function resize() {
      // The containing page can be scaling during entry. Use layout size for the backing buffer.
      width = canvas!.clientWidth;
      height = canvas!.clientHeight;
      if (context && !lost && width > 0 && height > 0) {
        const profile = profiles[detail];
        ratio = Math.min(window.devicePixelRatio || 1, profile.dpr, profile.maxPixels / Math.max(width, height));
        const pixelsWide = Math.max(1, Math.round(width * ratio));
        const pixelsHigh = Math.max(1, Math.round(height * ratio));
        if (canvas!.width !== pixelsWide || canvas!.height !== pixelsHigh) {
          canvas!.width = pixelsWide;
          canvas!.height = pixelsHigh;
          if (scene) scene.painted = false;
        }
        context.setTransform(pixelsWide / width, 0, 0, pixelsHigh / height, 0, 0);
        draw();
      }
      reconcile();
    }

    function measureIntersection() {
      const rect = canvas!.getBoundingClientRect();
      withinViewport = rect.right > 0 && rect.bottom > 0 && rect.left < window.innerWidth && rect.top < window.innerHeight
        && rect.width > 0 && rect.height > 0;
      resize();
    }

    function initializeCanvas() {
      try {
        context = canvas!.getContext('2d');
        if (context) scene ??= createOrbScene();
      } catch {
        context = null;
      }
      resize();
    }

    function onContextLost() {
      lost = true;
      reconcile();
    }
    function onContextRestored() {
      lost = false;
      if (scene) scene.painted = false;
      initializeCanvas();
    }

    let resolution: MediaQueryList | undefined;
    function watchResolution() {
      resolution?.removeEventListener?.('change', onResolutionChanged);
      resolution = window.matchMedia?.(`(resolution: ${window.devicePixelRatio || 1}dppx)`);
      resolution?.addEventListener?.('change', onResolutionChanged);
    }
    function onResolutionChanged() {
      watchResolution();
      resize();
    }

    applyPolicy.current = () => {
      if (lastMode !== policy.current.mode) {
        lastMode = policy.current.mode;
        detail = lastMode === 'economy' ? 'economy' : 'full';
        slowSamples = 0;
        resetSample();
        resize();
      } else {
        reconcile();
      }
    };

    detail = lastMode === 'economy' ? 'economy' : 'full';
    initializeCanvas();
    measureIntersection();
    const intersection = typeof IntersectionObserver === 'function' ? new IntersectionObserver(([entry]) => {
      withinViewport = entry.isIntersecting;
      reconcile();
    }) : null;
    const observer = typeof ResizeObserver === 'function' ? new ResizeObserver(resize) : null;
    intersection?.observe(canvas);
    observer?.observe(canvas);
    watchResolution();
    window.addEventListener('resize', measureIntersection);
    if (!intersection) document.addEventListener('scroll', measureIntersection, { capture: true, passive: true });
    canvas.addEventListener('contextlost', onContextLost);
    canvas.addEventListener('contextrestored', onContextRestored);

    return () => {
      applyPolicy.current = undefined;
      loop.setRunning(false);
      intersection?.disconnect();
      observer?.disconnect();
      resolution?.removeEventListener?.('change', onResolutionChanged);
      window.removeEventListener('resize', measureIntersection);
      document.removeEventListener('scroll', measureIntersection, true);
      canvas.removeEventListener('contextlost', onContextLost);
      canvas.removeEventListener('contextrestored', onContextRestored);
      // Keep the actual last sample available in Settings after leaving Overview.
      if (orb.current?.state === 'running') report('unmounted');
    };
  }, [orb]);

  return <canvas className="sync-orb" ref={ref} aria-hidden="true" />;
}
