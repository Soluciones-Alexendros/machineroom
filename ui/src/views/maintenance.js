// Vista Mantenimiento: el catálogo cerrado de acciones y el historial.
import * as dialog from "../action-dialog.js";
import * as api from "../api.js";
import { el, shell } from "../dom.js";

const $ = (selector) => document.querySelector(selector);

const KIND = {
  none: "Solo lee",
  normal: "Con simulación y confirmación",
  reinforced: "Confirmación reforzada",
};

const TONE = {
  previewed: "ok",
  resolved: "ok",
  done: "ok",
  unresolved: "warn",
  failed: "bad",
};

const time = (seconds) =>
  new Date(seconds * 1000).toLocaleString("es-ES", {
    dateStyle: "short",
    timeStyle: "short",
  });

let plans = [];

/** Clave estable de una acción para ids del DOM: `reinstall-agent-opencode`. */
export const key = (action) =>
  [action.id, action.harness, action.version].filter(Boolean).join("-");

function card(plan) {
  const button = el(
    "button",
    {
      type: "button",
      class: plan.confirm === "reinforced" ? "danger" : "",
      data: { action: key(plan.action) },
    },
    plan.confirm === "none" ? "Ejecutar" : "Abrir…"
  );
  button.addEventListener("click", () => run(plan.action));
  return el(
    "article",
    { class: `action ${plan.confirm}` },
    el("h3", {}, plan.title),
    el("p", {}, plan.description),
    el(
      "p",
      { class: "muted" },
      KIND[plan.confirm],
      " · ",
      el("code", {}, shell(plan.command))
    ),
    button
  );
}

function entryRow(entry) {
  const [label] = [dialog.resultText(entry.result)];
  const verify = entry.verify
    ? el(
        "p",
        { class: "muted" },
        "Verificación: ",
        el("code", {}, shell(entry.verify.argv)),
        ` → salida ${entry.verify.code ?? "—"}`
      )
    : null;
  return el(
    "li",
    { class: "entry" },
    el(
      "details",
      {},
      el(
        "summary",
        {},
        el(
          "time",
          { datetime: new Date(entry.at * 1000).toISOString() },
          time(entry.at)
        ),
        el("span", { class: "title" }, entry.title),
        entry.preview ? el("span", { class: "badge" }, "simulación") : null,
        el("span", { class: `result ${TONE[entry.result] ?? "warn"}` }, label)
      ),
      el(
        "p",
        { class: "muted" },
        el("code", {}, shell(entry.run.argv)),
        ` → salida ${entry.run.code ?? "—"} en ${(entry.run.millis / 1000).toFixed(1)} s`
      ),
      verify,
      entry.run.tail?.length
        ? el("pre", { class: "output" }, entry.run.tail.join("\n"))
        : null
    )
  );
}

export async function loadJournal() {
  let entries = [];
  try {
    entries = await api.journal();
  } catch {
    entries = [];
  }
  $("#journal").replaceChildren(
    ...(entries.length
      ? entries.map(entryRow)
      : [
          el(
            "li",
            { class: "empty" },
            "Todavía no se ha ejecutado ninguna acción."
          ),
        ])
  );
}

export async function run(action) {
  await dialog.open(action);
  await loadJournal();
}

/** Planes cargados (para la paleta). */
export const catalog = () => plans;

export async function setup() {
  try {
    plans = await api.actions();
  } catch {
    plans = [];
  }
  $("#actions").replaceChildren(...plans.map(card));
  api.onActionDone(() => loadJournal());
  await loadJournal();
  return plans;
}
