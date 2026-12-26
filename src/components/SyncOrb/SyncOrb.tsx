import { useLayoutEffect, useRef } from 'react';
import { createFrameLoop } from '../../design-system/motion/frameLoop';
import { easePace } from '../../design-system/motion/rest';
import { useMotionSettings, type OrbDiagnostics } from '../../design-system/motion/MotionProvider';
import { createMesh, placeMesh, REACH, type Mesh } from './mesh';

type Detail = 'full' | 'balanced' | 'economy';
const profiles = {
  full: { fps: 45, dpr: 2, frequency: 7 },
  balanced: { fps: 30, dpr: 1.5, frequency: 7 },
  economy: { fps: 24, dpr: 1, frequency: 5 },
} satisfies Record<Detail, { fps: number; dpr: number; frequency: number }>;

/** Quadro do modo Reduzido. */
const STATIC_TIME = 6;
/** Do fundo para a frente: cada faixa de profundidade é um só traçado, com a própria opacidade. */
const layers = [0.1, 0.17, 0.34, 0.62, 0.95];

const meshes = new Map<number, Mesh>();
function meshOf(frequency: number) {
  let mesh = meshes.get(frequency);
  if (!mesh) meshes.set(frequency, mesh = createMesh(frequency));
  return mesh;
}

function paint(context: CanvasRenderingContext2D, size: number, ratio: number, mesh: Mesh, at: Float32Array) {
  const radius = size / 2 / REACH;
  const x = (index: number) => size / 2 + at[index * 4] * radius;
  const y = (index: number) => size / 2 + at[index * 4 + 1] * radius;
  context.clearRect(0, 0, size, size);
  const ember = context.createLinearGradient(0, 0, 0, size);
  ember.addColorStop(0, '#ff9a5c');
  ember.addColorStop(0.45, '#ff6a2c');
  ember.addColorStop(1, '#c9430f');
  context.strokeStyle = context.fillStyle = ember;
  context.lineWidth = Math.max(0.7, ratio * 0.72);
  const stroke = (pairs: Uint16Array, layer: number, loose: boolean) => {
    context.beginPath();
    for (let index = 0; index < pairs.length; index += 2) {
      const a = pairs[index];
      const b = pairs[index + 1];
      if (loose && Math.min(at[a * 4 + 3], at[b * 4 + 3]) < 0.22) continue;
      const depth = (at[a * 4 + 2] + at[b * 4 + 2]) / 2;
      if (Math.min(layers.length - 1, Math.floor((depth + 1) / 2 * layers.length)) !== layer) continue;
      context.moveTo(x(a), y(a));
      context.lineTo(x(b), y(b));
    }
    context.stroke();
  };
  layers.forEach((alpha, layer) => {
    context.globalAlpha = alpha;
    stroke(mesh.edges, layer, false);
    context.globalAlpha = alpha * 0.7;
    stroke(mesh.strands, layer, true);
  });
  // Nós só na metade da frente.
  context.globalAlpha = 0.9;
  const dot = ratio * 1.5;
  for (let index = 0; index < at.length / 4; index++) {
    if (at[index * 4 + 2] > 0.15) context.fillRect(x(index) - dot / 2, y(index) - dot / 2, dot, dot);
  }
  context.globalAlpha = 1;
}

/** Esfera em malha que representa este computador. É só visual: o nome e o estado ficam no botão que a envolve. */
export function SyncOrb() {
  const ref = useRef<HTMLCanvasElement>(null);
  const elapsed = useRef(STATIC_TIME);
  const { orb, window: windowState, mode, resting } = useMotionSettings();
  const policy = useRef({ windowState, mode, resting });
  const applyPolicy = useRef<() => void>(undefined);

  useLayoutEffect(() => {
    policy.current = { windowState, mode, resting };
    applyPolicy.current?.();
  }, [mode, windowState, resting]);

  useLayoutEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const surface = canvas.parentElement!;
    const context = canvas.getContext('2d');
    let size = 0;
    let ratio = 1;
    let withinViewport = false;
    let lastMode = policy.current.mode;
    let detail: Detail = lastMode === 'economy' ? 'economy' : 'full';
    let start = 0;
    let paints = 0;
    let totalPaintMs = 0;
    let totalFrameMs = 0;
    let slowSamples = 0;
    let placed = new Float32Array();
    let pace = 1;
    let metrics: Pick<OrbDiagnostics, 'fps' | 'frameMs' | 'paintMs'> = {};

    const report = (state: OrbDiagnostics['state']) => {
      orb.current = {
        state, context: context ? '2d' : 'unavailable', quality: detail,
        particles: meshOf(profiles[detail].frequency).edges.length / 2,
        size: `${Math.round(size)} × ${Math.round(size)}`, pixelRatio: Number(ratio.toFixed(2)), inView: withinViewport, ...metrics,
      };
    };
    const motionAllowed = () => !['off', 'reduced'].includes(policy.current.mode);
    const shouldPlay = () => Boolean(context && size > 0 && withinViewport && policy.current.windowState.visible && motionAllowed()
      && !(policy.current.resting && pace === 0));

    const loop = createFrameLoop({
      request: callback => window.requestAnimationFrame(callback),
      cancel: id => window.cancelAnimationFrame(id),
    }, () => Math.min(profiles[detail].fps, policy.current.windowState.focused ? 60 : 24), (delta, now, frameMs) => {
      if (!shouldPlay()) { reconcile(); return; }
      const before = performance.now();
      pace = easePace(pace, policy.current.resting, delta);
      elapsed.current += delta / 1000 * pace;
      draw();
      if (!start) start = now;
      paints++;
      totalPaintMs += performance.now() - before;
      totalFrameMs += frameMs;
      if (now - start < 1000) return;
      const averagePaint = totalPaintMs / paints;
      const averageFrame = totalFrameMs / paints;
      metrics = { fps: Math.round((paints - 1) * 1000 / (now - start)), frameMs: Number(averageFrame.toFixed(1)), paintMs: Number(averagePaint.toFixed(1)) };
      if (policy.current.mode === 'automatic' && policy.current.windowState.focused) {
        slowSamples = averageFrame > 24 || averagePaint > 8 ? slowSamples + 1 : 0;
        if (slowSamples >= 2 && detail !== 'economy') {
          detail = detail === 'full' ? 'balanced' : 'economy';
          slowSamples = 0;
          resize();
        }
      }
      resetSample();
      report('running');
    });

    function resetSample() { start = paints = totalPaintMs = totalFrameMs = 0; }

    function draw() {
      if (!context || size <= 0) return;
      const mesh = meshOf(profiles[detail].frequency);
      const length = mesh.points.length / 3 * 4;
      if (placed.length !== length) placed = new Float32Array(length);
      // Sem movimento, mostra sempre o mesmo quadro.
      placeMesh(mesh, motionAllowed() ? elapsed.current : STATIC_TIME, placed);
      paint(context, canvas!.width, ratio, mesh, placed);
    }

    function reconcile() {
      const running = shouldPlay();
      loop.setRunning(running);
      if (!running) resetSample();
      const state = !context ? 'canvas-unavailable' : !motionAllowed() ? 'static' : running ? 'running' : 'paused';
      surface.dataset.orb = state;
      report(state);
    }

    function resize() {
      // A página pode estar em escala durante a entrada: vale a medida de layout.
      size = canvas!.clientWidth;
      if (context && size > 0) {
        ratio = Math.min(window.devicePixelRatio || 1, profiles[detail].dpr);
        const pixels = Math.max(1, Math.round(size * ratio));
        if (canvas!.width !== pixels) canvas!.width = canvas!.height = pixels;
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

    applyPolicy.current = () => {
      if (lastMode === policy.current.mode) { reconcile(); return; }
      lastMode = policy.current.mode;
      detail = lastMode === 'economy' ? 'economy' : 'full';
      slowSamples = 0;
      resetSample();
      resize();
    };

    measureIntersection();
    const intersection = typeof IntersectionObserver === 'function' ? new IntersectionObserver(([entry]) => {
      withinViewport = entry.isIntersecting;
      reconcile();
    }) : null;
    const observer = typeof ResizeObserver === 'function' ? new ResizeObserver(resize) : null;
    intersection?.observe(canvas);
    observer?.observe(canvas);
    window.addEventListener('resize', measureIntersection);
    if (!intersection) document.addEventListener('scroll', measureIntersection, { capture: true, passive: true });
    // O navegador pode devolver um canvas vazio depois de perder o contexto.
    canvas.addEventListener('contextrestored', resize);

    return () => {
      applyPolicy.current = undefined;
      loop.setRunning(false);
      intersection?.disconnect();
      observer?.disconnect();
      window.removeEventListener('resize', measureIntersection);
      document.removeEventListener('scroll', measureIntersection, true);
      canvas.removeEventListener('contextrestored', resize);
      // A última amostra real continua disponível em Configurações.
      if (orb.current?.state === 'running') report('unmounted');
    };
  }, [orb]);

  return <canvas className="sync-orb" ref={ref} aria-hidden="true" />;
}
