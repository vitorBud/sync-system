type FrameScheduler = {
  request: (callback: FrameRequestCallback) => number;
  cancel: (id: number) => void;
};

const maxDeltaMs = 80;

// The deadline controls rendering cadence; simulation time comes from actual frame timestamps.
export function createFrameLoop(
  scheduler: FrameScheduler,
  framesPerSecond: () => number,
  paint: (deltaMs: number, due: number, frameMs: number) => void,
) {
  let request: number | null = null;
  let running = false;
  let lastFrame: number | undefined;
  let lastPaint: number | undefined;
  let nextPaint = 0;

  function tick(now: number) {
    request = null;
    if (!running) return;
    const frameMs = lastFrame === undefined ? 0 : now - lastFrame;
    lastFrame = now;
    if (lastPaint === undefined) {
      lastPaint = now;
      nextPaint = now;
    } else if (now + 0.5 >= nextPaint) {
      const interval = 1000 / framesPerSecond();
      nextPaint += interval;
      if (nextPaint < now + 1) nextPaint = now + interval;
      const delta = Math.min(Math.max(0, now - lastPaint), maxDeltaMs);
      lastPaint = now;
      paint(delta, now, frameMs);
    }
    if (running && request === null) request = scheduler.request(tick);
  }

  return {
    setRunning(active: boolean) {
      if (running === active) return;
      running = active;
      if (active) {
        request = scheduler.request(tick);
      } else {
        if (request !== null) scheduler.cancel(request);
        request = null;
        lastFrame = lastPaint = undefined;
      }
    },
  };
}
