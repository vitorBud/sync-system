import { useEffect, useRef, useState } from 'react';
import { createFrameLoop } from '../../design-system/motion/frameLoop';
import { easePace } from '../../design-system/motion/rest';
import { useMotionSettings } from '../../design-system/motion/MotionProvider';
import { createMindRenderer } from './syncMindScene';

export function SyncMind() {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const elapsed = useRef(1.8);
  const update = useRef<() => void>(undefined);
  const [fallback, setFallback] = useState(false);
  const { mode, window: windowState, resting } = useMotionSettings();
  const policy = useRef({ mode, windowState, resting });

  useEffect(() => {
    policy.current = { mode, windowState, resting };
    update.current?.();
  }, [mode, windowState, resting]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const surface = canvas.parentElement!;
    let renderer = createMindRenderer(canvas);
    let inView = true;
    let ready = false;
    let adaptive = false;
    let slow = 0;
    let pace = 1;
    let width = 0;
    let height = 0;
    setFallback(!renderer);

    const economy = () => policy.current.mode === 'economy' ||
      (policy.current.mode === 'automatic' && (adaptive || width < 375 || !policy.current.windowState.focused));
    const draw = () => {
      if (!renderer || !ready) return;
      try {
        renderer.draw(canvas.width, canvas.height, elapsed.current, economy());
      } catch {
        renderer.dispose();
        renderer = null;
        setFallback(true);
        loop.setRunning(false);
      }
    };
    const loop = createFrameLoop({
      request: frame => requestAnimationFrame(frame), cancel: id => cancelAnimationFrame(id),
    }, () => economy() || !policy.current.windowState.focused ? 30 : 45, (delta, _, frameMs) => {
      pace = easePace(pace, policy.current.resting, delta);
      elapsed.current += delta / 1000 * pace;
      if (pace === 0) { loop.setRunning(false); return; }
      const start = performance.now();
      draw();
      if (policy.current.mode === 'automatic' && !adaptive) {
        slow = frameMs > 28 || performance.now() - start > 9 ? slow + 1 : Math.max(0, slow - 1);
        if (slow >= 12) {
          adaptive = true;
          resize();
        }
      }
    });
    function reconcile() {
      const { mode, windowState, resting } = policy.current;
      const visible = ready && inView && windowState.visible;
      if (visible) draw();
      loop.setRunning(visible && renderer !== null && mode !== 'reduced' && mode !== 'off'
        && !(resting && pace === 0));
    }
    function resize() {
      const rect = surface.getBoundingClientRect();
      width = rect.width;
      height = rect.height;
      ready = width > 0 && height > 0;
      if (renderer && ready) {
        const ratio = Math.min(window.devicePixelRatio || 1, economy() ? 1 : 1.6,
          Math.sqrt((economy() ? 295_000 : 650_000) / (width * height)));
        const pixelsWide = Math.max(1, Math.round(width * ratio));
        const pixelsHigh = Math.max(1, Math.round(height * ratio));
        if (canvas!.width !== pixelsWide) canvas!.width = pixelsWide;
        if (canvas!.height !== pixelsHigh) canvas!.height = pixelsHigh;
      }
      reconcile();
    }
    const measure = () => {
      const bounds = surface.getBoundingClientRect();
      inView = bounds.bottom > 0 && bounds.top < window.innerHeight;
      reconcile();
    };
    const resizeObserver = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(resize);
    const visibility = typeof IntersectionObserver === 'undefined' ? null : new IntersectionObserver(entries => {
      inView = entries[0]?.isIntersecting ?? false;
      reconcile();
    });
    function lost(event: Event) {
      event.preventDefault();
      renderer = null;
      loop.setRunning(false);
      setFallback(true);
    }
    function restored() {
      renderer = createMindRenderer(canvas!);
      setFallback(!renderer);
      resize();
    }
    canvas.addEventListener('webglcontextlost', lost);
    canvas.addEventListener('webglcontextrestored', restored);
    resizeObserver?.observe(surface);
    visibility?.observe(surface);
    window.addEventListener('resize', resize);
    if (!visibility) window.addEventListener('scroll', measure, true);
    update.current = resize;
    resize();
    measure();
    return () => {
      update.current = undefined;
      loop.setRunning(false);
      resizeObserver?.disconnect();
      visibility?.disconnect();
      window.removeEventListener('resize', resize);
      window.removeEventListener('scroll', measure, true);
      canvas.removeEventListener('webglcontextlost', lost);
      canvas.removeEventListener('webglcontextrestored', restored);
      renderer?.dispose();
    };
  }, []);

  return <figure className="sync-mind" aria-label="SyncMind, representação visual da Memória">
    <div className="sync-mind-art" data-fallback={fallback || undefined}>
      <div className="sync-mind-orbits" aria-hidden="true" />
      <canvas ref={canvasRef} aria-hidden="true" />
    </div>
  </figure>;
}
