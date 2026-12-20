// Vistas por hash: `#/estado`, `#/docs` y, para la pestaña de documentación
// (paso 4), `#/docs/<ruta>#<ancla>`. Cada pestaña declara su `data-route`.

const tabs = () => [...document.querySelectorAll('[role="tab"]')];

export function current() {
  const route = location.hash.replace(/^#\/?/, "").split(/[/#]/)[0];
  return tabs().some((tab) => tab.dataset.route === route) ? route : "estado";
}

function show(route, focus) {
  for (const tab of tabs()) {
    const selected = tab.dataset.route === route;
    tab.setAttribute("aria-selected", String(selected));
    tab.tabIndex = selected ? 0 : -1;
    document.getElementById(tab.getAttribute("aria-controls")).hidden =
      !selected;
    if (selected && focus) tab.focus();
  }
  document.dispatchEvent(
    new CustomEvent("machineroom:route", { detail: route })
  );
}

/** Navega a una vista; `focus` lleva el foco a su pestaña. */
export function go(route, { focus = false } = {}) {
  if (current() !== route || !location.hash) {
    history.replaceState(null, "", `#/${route}`);
  }
  show(route, focus);
}

export function routes() {
  return tabs().map((tab) => ({
    route: tab.dataset.route,
    label: tab.textContent.trim(),
  }));
}

export function setup() {
  const all = tabs();
  for (const tab of all) {
    tab.addEventListener("click", () => go(tab.dataset.route, { focus: true }));
    tab.addEventListener("keydown", (event) => {
      const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
      if (!step) return;
      event.preventDefault();
      const next = all[(all.indexOf(tab) + step + all.length) % all.length];
      go(next.dataset.route, { focus: true });
    });
  }
  addEventListener("hashchange", () => show(current(), false));
  show(current(), false);
}
