export function windowCanPaint(documentHidden: boolean, nativeVisible: boolean | null): boolean {
  return !documentHidden && nativeVisible !== false;
}

// A failed or stale Tauri query must never be mistaken for a hidden window.
export function latestVisibility(
  read: () => Promise<boolean>,
  receive: (visible: boolean | null, source: 'native' | 'fallback') => void,
) {
  let sequence = 0;
  let disposed = false;
  return {
    refresh() {
      const id = ++sequence;
      void Promise.resolve().then(read).then(
        visible => { if (!disposed && id === sequence) receive(visible, 'native'); },
        () => { if (!disposed && id === sequence) receive(null, 'fallback'); },
      );
    },
    dispose() {
      disposed = true;
    },
  };
}
