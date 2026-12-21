// Atajos globales. Los números solo cuentan fuera de campos de texto.

const typing = (target) =>
  target instanceof HTMLElement &&
  (target.isContentEditable ||
    /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName));

// Con un diálogo delante (paleta o acción) no se abre otra cosa por detrás.
const modal = () => document.querySelector("dialog[open]") !== null;

/** `bindings`: `{ palette, refresh, routes: [ruta, …], go(ruta) }`. */
export function setup({ palette, refresh, routes, go }) {
  addEventListener("keydown", (event) => {
    const ctrl = event.ctrlKey || event.metaKey;
    const key = event.key.toLowerCase();
    if (ctrl && key === "k") {
      event.preventDefault();
      if (!modal()) palette();
    } else if (ctrl && key === "r") {
      // Sin recargar la ventana: «Comprobar ahora».
      event.preventDefault();
      refresh();
    } else if (
      !ctrl &&
      !event.altKey &&
      !typing(event.target) &&
      !modal() &&
      /^[1-9]$/.test(event.key)
    ) {
      const route = routes[Number(event.key) - 1];
      if (route) {
        event.preventDefault();
        go(route);
      }
    }
  });
}
