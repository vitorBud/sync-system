import { useLayoutEffect, useRef } from 'react';
import { createFrameLoop } from '../../design-system/motion/frameLoop';
import { useMotionSettings, type OrbDiagnostics } from '../../design-system/motion/MotionProvider';
import { createFieldRenderer, fieldLayers, type FieldRenderer, type OrbDetail } from './drawField';
import type { FieldState } from './fieldMotion';

/** Esfera em frações do canvas: x e y de 0 a 1 a partir do canto superior esquerdo, r em fração da altura. */
export type OrbBody = { x: number; y: number; r: number };
export type OrbFrame = { bodies: OrbBody[]; count: number };

function toFrame(state: FieldState, aspect: number): OrbFrame {
  return {
    count: state.count,
    bodies: state.bodies.slice(0, state.count).map(body => ({ x: 0.5 + body.x / aspect, y: 0.5 - body.y, r: body.r })),
  };
}

const profiles = {
  // A esfera é desenhada abaixo da resolução da tela e ampliada pelo navegador: o desfoque faz parte do visual.
  full: { fps: 60, dpr: 0.36, maxPixels: 380 },
  balanced: { fps: 45, dpr: 0.33, maxPixels: 340 },
  economy: { fps: 30, dpr: 0.3, maxPixels: 300 },
} satisfies Record<OrbDetail, { fps: number; dpr: number; maxPixels: number }>;

/** Quadro do modo Reduzido: logo depois da batida, com os polos acesos e a onda saindo da esfera. */
const STATIC_TIME = 2.86;

/** onFrame recebe a posição das esferas a cada desenho, inclusive no quadro parado do modo Reduzido. */
export function SyncOrb({ onFrame }: { onFrame?: (frame: OrbFrame) => void } = {}) {
  const frameListener = useRef(onFrame);
  useLayoutEffect(() => { frameListener.current = onFrame; }, [onFrame]);
  const ref = useRef<HTMLCanvasElement>(null);
  // Começa com as esferas fundidas, como no repouso do ciclo.
  const elapsed = useRef(0.4);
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
    let context: WebGLRenderingContext | null = null;
    let lost = false;
    let scene: FieldRenderer | undefined;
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
        state, context: lost ? 'lost' : context && scene ? 'webgl' : 'unavailable',
        quality: detail, particles: scene ? fieldLayers[detail] : 0,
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

    function draw(grain = false) {
      if (!context || !scene || lost || width <= 0 || height <= 0) return;
      // Sem movimento, mostra sempre o mesmo quadro: as esferas no meio da separação.
      const state = scene.paint(canvas!.width, canvas!.height, motionAllowed() ? elapsed.current : STATIC_TIME, detail, grain);
      frameListener.current?.(toFrame(state, canvas!.width / Math.max(1, canvas!.height)));
    }

    function reconcile() {
      const running = shouldPlay();
      loop.setRunning(running);
      if (!running) resetSample();
      const state = !context || !scene || lost ? 'canvas-unavailable' : !motionAllowed() ? 'static' :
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
        }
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
        const options: WebGLContextAttributes = {
          alpha: true, premultipliedAlpha: true, antialias: false, depth: false, stencil: false,
          preserveDrawingBuffer: false, powerPreference: 'low-power',
        };
        context = canvas!.getContext('webgl', options)
          ?? canvas!.getContext('experimental-webgl', options) as WebGLRenderingContext | null;
        scene = context ? createFieldRenderer(context) : undefined;
      } catch {
        context = null;
        scene = undefined;
      }
      resize();
    }

    function onContextLost(event: Event) {
      // Sem preventDefault o WebView não devolve o contexto.
      event.preventDefault();
      lost = true;
      scene = undefined;
      reconcile();
    }
    function onContextRestored() {
      lost = false;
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
    canvas.addEventListener('webglcontextlost', onContextLost);
    canvas.addEventListener('webglcontextrestored', onContextRestored);

    return () => {
      applyPolicy.current = undefined;
      loop.setRunning(false);
      intersection?.disconnect();
      observer?.disconnect();
      resolution?.removeEventListener?.('change', onResolutionChanged);
      window.removeEventListener('resize', measureIntersection);
      document.removeEventListener('scroll', measureIntersection, true);
      canvas.removeEventListener('webglcontextlost', onContextLost);
      canvas.removeEventListener('webglcontextrestored', onContextRestored);
      scene?.dispose();
      // Keep the actual last sample available in Settings after leaving Overview.
      if (orb.current?.state === 'running') report('unmounted');
    };
  }, [orb]);

  return <canvas className="sync-orb" ref={ref} aria-hidden="true" />;
}
