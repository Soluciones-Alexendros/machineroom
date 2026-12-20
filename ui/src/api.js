// Puente con el backend (src-tauri). Solo comandos propios del panel; en los
// tests de frontend se sustituye `window.__TAURI__` por un simulacro.

const tauri = () => window.__TAURI__;

function invoke(command, args) {
  const call = tauri()?.core?.invoke;
  if (!call)
    return Promise.reject(new Error("la API de Tauri no está disponible"));
  return args === undefined ? call(command) : call(command, args);
}

/** Último snapshot conocido (puede venir de la cache), sin lanzar `mr doctor`. */
export const status = () => invoke("machineroom_status");

/** Comprobación completa; resuelve cuando termina. */
export const refresh = () => invoke("machineroom_refresh");

/** Informe del último estado: `markdown` o `json`, con `$HOME` abreviado. */
export const report = (format) => invoke("machineroom_report", { format });

/** Llama a `handler(snapshot)` con cada snapshot nuevo que emite el backend. */
export function onChange(handler) {
  const listen = tauri()?.event?.listen;
  if (!listen) return;
  listen("status://changed", (event) => handler(event.payload));
}
