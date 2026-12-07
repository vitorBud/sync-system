import { useEffect, useRef } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { native } from '../../platform/window';
import { createOrbScene, paintOrb } from './drawOrb';
import type { OrbMotion } from './motion';

type OrbState = 'idle' | 'local-activity' | 'syncing' | 'processing' | 'transferring' | 'assistant' | 'error';

export function SyncOrb({ motion, state = 'idle' }: { motion: OrbMotion; state?: OrbState }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const elapsed = useRef(7.2);

  useEffect(() => {
    const canvas = ref.current;
    const context = canvas?.getContext('2d');
    if (!canvas || !context) return;

    const scene = createOrbScene();
    const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)');
    const frameInterval = 1000 / (motion === 'reduced' ? 15 : 30);
    const timeScale = motion === 'reduced' ? 0.36 : 1;
    let visible = false;
    let focused = document.hasFocus();
    let nativeFocused = !native;
    let minimized = false;
    let stopped = false;
    let nativeCheck = 0;
    let removeNativeFocus: (() => void) | undefined;
    let width = 0;
    let height = 0;
    let lastPaint: number | null = null;
    let frame: number | null = null;

    function draw(trails: boolean) {
      paintOrb(context!, scene, width, height, elapsed.current, trails);
    }

    function shouldAnimate() {
      return motion !== 'off' && !reduceMotion.matches && visible && (native ? nativeFocused : focused)
        && !minimized && !document.hidden && width > 0 && height > 0;
    }

    function animate(now: number) {
      frame = null;
      if (stopped || !shouldAnimate()) {
        lastPaint = null;
        return;
      }
      if (lastPaint === null) {
        lastPaint = now;
      } else if (now - lastPaint >= frameInterval - 1) {
        elapsed.current += Math.min(now - lastPaint, 80) / 1000 * timeScale;
        lastPaint = now;
        draw(motion === 'system');
      }
      frame = window.requestAnimationFrame(animate);
    }

    function reconcile() {
      if (shouldAnimate()) {
        if (frame === null) frame = window.requestAnimationFrame(animate);
      } else {
        if (frame !== null) window.cancelAnimationFrame(frame);
        frame = null;
        lastPaint = null;
      }
    }

    function resize() {
      const rect = canvas!.getBoundingClientRect();
      width = rect.width;
      height = rect.height;
      if (width > 0 && height > 0) {
        const ratio = Math.min(window.devicePixelRatio || 1, 1.65, 750 / Math.max(width, height));
        const pixelsWide = Math.round(width * ratio);
        const pixelsHigh = Math.round(height * ratio);
        if (canvas!.width !== pixelsWide || canvas!.height !== pixelsHigh) {
          canvas!.width = pixelsWide;
          canvas!.height = pixelsHigh;
        }
        context!.setTransform(ratio, 0, 0, ratio, 0, 0);
        draw(false);
      }
      reconcile();
    }

    const desktop = native ? getCurrentWindow() : null;

    function readDesktopFocus() {
      if (!desktop) return;
      const check = ++nativeCheck;
      void Promise.all([desktop.isFocused(), desktop.isMinimized()]).then(([active, hidden]) => {
        if (stopped || check !== nativeCheck) return;
        nativeFocused = active;
        minimized = hidden;
        reconcile();
      }).catch(() => {
        if (stopped || check !== nativeCheck) return;
        nativeFocused = false;
        reconcile();
      });
    }

    function onFocus() {
      focused = true;
      readDesktopFocus();
      reconcile();
    }

    function onBlur() {
      focused = false;
      nativeCheck++;
      nativeFocused = false;
      reconcile();
    }

    if (desktop) {
      void desktop.onFocusChanged(({ payload: active }) => {
        if (stopped) return;
        if (!active) {
          nativeCheck++;
          nativeFocused = false;
          reconcile();
        } else {
          readDesktopFocus();
        }
      }).then(remove => {
        if (stopped) remove();
        else removeNativeFocus = remove;
      }).catch(() => { /* Browser focus and native snapshots still gate playback. */ });
      readDesktopFocus();
    }

    const intersection = new IntersectionObserver(([entry]) => {
      if (stopped) return;
      visible = entry.isIntersecting;
      reconcile();
    });
    const observer = new ResizeObserver(() => { if (!stopped) resize(); });
    intersection.observe(canvas);
    observer.observe(canvas);
    resize();
    document.addEventListener('visibilitychange', reconcile);
    window.addEventListener('focus', onFocus);
    window.addEventListener('blur', onBlur);
    window.addEventListener('resize', resize);
    reduceMotion.addEventListener('change', reconcile);

    return () => {
      stopped = true;
      if (frame !== null) window.cancelAnimationFrame(frame);
      intersection.disconnect();
      observer.disconnect();
      removeNativeFocus?.();
      document.removeEventListener('visibilitychange', reconcile);
      window.removeEventListener('focus', onFocus);
      window.removeEventListener('blur', onBlur);
      window.removeEventListener('resize', resize);
      reduceMotion.removeEventListener('change', reconcile);
    };
  }, [motion]);

  return <canvas className="sync-orb" ref={ref} data-state={state} aria-hidden="true" />;
}
