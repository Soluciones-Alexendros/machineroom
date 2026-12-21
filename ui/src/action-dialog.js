// Diálogo de acción: plan → vista previa → confirmación → ejecución → verificación.
// El panel solo envía `{ id, … }`; el argv lo decide el backend (actions.rs).
import * as api from "./api.js";
import { el, shell } from "./dom.js";

const RESULT = {
  previewed: ["Simulación terminada", "ok"],
  resolved: ["Resuelto: la verificación pasa", "ok"],
  unresolved: [
    "No resuelto: el comando terminó pero la verificación no pasa",
    "warn",
  ],
  failed: ["Falló el comando", "bad"],
  done: ["Hecho", "ok"],
};

let dialog;
let output;
let running = false;

function append(line) {
  if (!output || !running) return;
  const row = el("span", { class: line.stream }, `${line.text}\n`);
  output.append(row);
  output.scrollTop = output.scrollHeight;
}

function build() {
  dialog = el("dialog", { id: "action-dialog", class: "action-dialog" });
  dialog.addEventListener("cancel", (event) => {
    if (running) event.preventDefault();
  });
  document.body.append(dialog);
  api.onActionLine(append);
}

export function resultText(result) {
  return (RESULT[result] ?? [result, "warn"])[0];
}

/**
 * Abre el diálogo de `action` (`{ id, … }`). Resuelve con el último resultado o
 * null. Si ya hay uno abierto, se queda el que está: puede tener una acción en marcha.
 */
export async function open(action) {
  if (!dialog) build();
  if (dialog.open) return null;
  let plan;
  try {
    plan = await api.actionPlan(action);
  } catch (error) {
    if (!dialog.open)
      alertInDialog(
        `No se puede preparar la acción: ${error?.message ?? error}`
      );
    return null;
  }
  if (dialog.open) return null;
  return new Promise((resolve) => {
    let last = null;
    output = el("pre", {
      class: "output",
      "aria-live": "polite",
      tabindex: "0",
    });
    const result = el("p", { class: "result", role: "status" });
    const word = plan.confirm_word;
    const input = word
      ? el("input", {
          type: "text",
          id: "action-confirm",
          autocomplete: "off",
          "aria-describedby": "action-confirm-help",
        })
      : null;
    const runButton = el(
      "button",
      {
        type: "button",
        id: "action-run",
        class: plan.confirm === "reinforced" ? "danger" : "",
      },
      plan.confirm === "none" ? "Ejecutar" : "Ejecutar de verdad"
    );
    const previewButton = plan.preview
      ? el(
          "button",
          { type: "button", id: "action-preview", class: "secondary" },
          "Simular"
        )
      : null;
    const closeButton = el(
      "button",
      { type: "button", id: "action-close", class: "secondary" },
      "Cerrar"
    );
    const gate = () => {
      runButton.disabled =
        running || (word ? input.value.trim().toLowerCase() !== word : false);
      if (previewButton) previewButton.disabled = running;
      closeButton.disabled = running;
    };
    const go = async (preview) => {
      running = true;
      output.replaceChildren();
      result.textContent = preview ? "Simulando…" : "Ejecutando…";
      result.className = "result";
      gate();
      try {
        last = await api.runAction(plan.action, preview);
        const [text, tone] = RESULT[last.result] ?? [last.result, "warn"];
        result.textContent = text;
        result.className = `result ${tone}`;
        if (!output.childNodes.length && last.run?.tail?.length)
          output.textContent = last.run.tail.join("\n");
      } catch (error) {
        result.textContent = `No se ejecutó: ${error?.message ?? error}`;
        result.className = "result bad";
      } finally {
        running = false;
        gate();
      }
    };
    runButton.addEventListener("click", () => go(false));
    previewButton?.addEventListener("click", () => go(true));
    closeButton.addEventListener("click", () => dialog.close());
    input?.addEventListener("input", gate);
    dialog.addEventListener(
      "close",
      () => {
        output = null;
        resolve(last);
      },
      { once: true }
    );
    const parts = [
      el("h2", {}, plan.title),
      el("p", {}, plan.description),
      el("p", { class: "muted" }, "Comando:"),
      el(
        "pre",
        { tabindex: "0" },
        el("code", { id: "action-command" }, shell(plan.command))
      ),
      plan.preview
        ? el(
            "p",
            { class: "muted" },
            "«Simular» ejecuta antes ",
            el("code", {}, shell(plan.preview)),
            ", que no cambia nada."
          )
        : plan.confirm !== "none"
          ? el("p", { class: "muted" }, "Esta acción no tiene simulación.")
          : null,
      plan.verify
        ? el(
            "p",
            { class: "muted" },
            "Después se verifica con ",
            el("code", {}, shell(plan.verify)),
            "."
          )
        : null,
      word
        ? el(
            "label",
            { class: "confirm", for: "action-confirm" },
            el(
              "span",
              { id: "action-confirm-help" },
              "Para confirmar, escribe ",
              el("strong", {}, word),
              ":"
            ),
            input
          )
        : null,
      output,
      result,
      el("div", { class: "actions" }, previewButton, runButton, closeButton),
    ];
    dialog.replaceChildren(...parts.filter(Boolean));
    gate();
    dialog.showModal();
    (input ?? previewButton ?? runButton).focus();
    if (plan.confirm === "none") go(false);
  });
}

function alertInDialog(text) {
  dialog.replaceChildren(
    el("p", { class: "result bad" }, text),
    el(
      "div",
      { class: "actions" },
      el("button", { type: "button", id: "action-close" }, "Cerrar")
    )
  );
  dialog
    .querySelector("#action-close")
    .addEventListener("click", () => dialog.close());
  dialog.showModal();
}
