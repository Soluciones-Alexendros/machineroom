// Atajos globales. Los números solo cuentan fuera de campos de texto.

const typing = (target) =>
  target instanceof HTMLElement &&
  (target.isContentEditable ||
    /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName));

/** `bindings`: `{ palette, refresh, routes: [ruta, …], go(ruta) }`. */
export function setup({ palette, refresh, routes, go }) {
  addEventListener("keydown", (event) => {
    const ctrl = event.ctrlKey || event.metaKey;
    const key = event.key.toLowerCase();
    if (ctrl && key === "k") {
      event.preventDefault();
      palette();
    } else if (ctrl && key === "r") {
      // Sin recargar la ventana: «Comprobar ahora».
      event.preventDefault();
      refresh();
    } else if (
      !ctrl &&
      !event.altKey &&
      !typing(event.target) &&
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
