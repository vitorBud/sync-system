/** Sem ninguém interagindo por este tempo, os efeitos de ambiente param até a próxima interação. */
export const REST_AFTER_MS = 20_000;
const signals = ['pointermove', 'pointerdown', 'wheel', 'keydown', 'focus'] as const;

type Timers = { set: (run: () => void, ms: number) => unknown; clear: (id: never) => void; now: () => number };

/** Avisa quando a pessoa para de interagir e quando volta. Um movimento do mouse só anota a hora. */
export function watchRest(target: Pick<EventTarget, 'addEventListener' | 'removeEventListener'>, receive: (resting: boolean) => void,
  timers: Timers = { set: (run, ms) => window.setTimeout(run, ms), clear: id => window.clearTimeout(id), now: () => performance.now() }) {
  let last = timers.now();
  let resting = false;
  let timer: unknown;
  function check() {
    const left = last + REST_AFTER_MS - timers.now();
    if (left > 0) { timer = timers.set(check, left); return; }
    resting = true;
    receive(true);
  }
  function active() {
    last = timers.now();
    if (!resting) return;
    resting = false;
    receive(false);
    timer = timers.set(check, REST_AFTER_MS);
  }
  for (const signal of signals) target.addEventListener(signal, active, { capture: true, passive: true });
  timer = timers.set(check, REST_AFTER_MS);
  return () => {
    timers.clear(timer as never);
    for (const signal of signals) target.removeEventListener(signal, active, { capture: true });
  };
}

/** Ritmo de um efeito, de 0 a 1. Ele desacelera até parar em vez de congelar no meio. */
export function easePace(pace: number, resting: boolean, deltaMs: number) {
  const next = pace + ((resting ? 0 : 1) - pace) * (1 - Math.exp(-deltaMs / 320));
  return resting && next < .02 ? 0 : next;
}
