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

/** Planes del catálogo cerrado de acciones (vista Mantenimiento). */
export const actions = () => invoke("machineroom_actions");

/** Plan de una acción (`{ id, … }`) sin ejecutarla. */
export const actionPlan = (action) =>
  invoke("machineroom_action_plan", { action });

/** Ejecuta la vista previa (`preview: true`) o la acción con su verificación. */
export const runAction = (action, preview) =>
  invoke("machineroom_action_run", { action, preview });

/** Historial de acciones, de la más reciente a la más antigua. */
export const journal = () => invoke("machineroom_journal");

function on(name, handler) {
  const listen = tauri()?.event?.listen;
  if (listen) listen(name, (event) => handler(event.payload));
}

/** Cada línea de salida de la acción en marcha: `{ stream, text }`. */
export const onActionLine = (handler) => on("action://line", handler);

/** Fin de una acción, con su entrada de historial. */
export const onActionDone = (handler) => on("action://done", handler);

/** Consejos «Qué hacer ahora», de más a menos urgente. */
export const advice = () => invoke("machineroom_advice");

/** Activa (`true`) o quita el autoarranque; resuelve con el estado final. */
export const setAutostart = (enable) =>
  invoke("machineroom_autostart", { enable });

/** Qué skill respondería a `text` (`mr route --json --top 3`). */
export const route = (text) => invoke("machineroom_route", { text });
