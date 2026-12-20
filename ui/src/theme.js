"use strict";

// Tema claro/oscuro elegido a mano (también desde la paleta de comandos). Se carga en <head> para aplicar el tema
// antes del primer pintado; "system" sigue a prefers-color-scheme.
(() => {
  const KEY = "machineroom.theme";
  const CHOICES = ["system", "light", "dark"];

  function stored() {
    try {
      const value = localStorage.getItem(KEY);
      return CHOICES.includes(value) ? value : "system";
    } catch {
      return "system";
    }
  }

  function apply(choice) {
    if (choice === "system") delete document.documentElement.dataset.theme;
    else document.documentElement.dataset.theme = choice;
    for (const button of document.querySelectorAll("[data-theme-choice]")) {
      const checked = button.dataset.themeChoice === choice;
      button.setAttribute("aria-checked", String(checked));
      button.tabIndex = checked ? 0 : -1;
    }
  }

  function choose(choice) {
    try {
      localStorage.setItem(KEY, choice);
    } catch {
      // Sin almacenamiento el tema vale para esta sesión.
    }
    apply(choice);
  }

  apply(stored());
  window.machineroomTheme = { choose };

  document.addEventListener("DOMContentLoaded", () => {
    const buttons = [...document.querySelectorAll("[data-theme-choice]")];
    for (const button of buttons) {
      button.addEventListener("click", () =>
        choose(button.dataset.themeChoice)
      );
      button.addEventListener("keydown", (event) => {
        const step = {
          ArrowRight: 1,
          ArrowDown: 1,
          ArrowLeft: -1,
          ArrowUp: -1,
        }[event.key];
        if (!step) return;
        event.preventDefault();
        const next =
          buttons[
            (buttons.indexOf(button) + step + buttons.length) % buttons.length
          ];
        choose(next.dataset.themeChoice);
        next.focus();
      });
    }
    apply(stored());
  });
})();
