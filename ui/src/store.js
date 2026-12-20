// Último snapshot conocido, compartido por las vistas.

let snapshot = null;
const listeners = new Set();

export const get = () => snapshot;

export function set(next) {
  if (!next) return;
  snapshot = next;
  for (const listener of listeners) listener(snapshot);
}

/** Llama a `listener(snapshot)` ahora (si hay datos) y con cada cambio. */
export function subscribe(listener) {
  listeners.add(listener);
  if (snapshot) listener(snapshot);
  return () => listeners.delete(listener);
}
