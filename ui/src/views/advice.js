// Bloque «Qué hacer ahora» de la vista Estado: los tres consejos más urgentes
// que calcula el backend (advice.rs). Cada uno lleva a una vista, abre una
// acción del catálogo o ejecuta un comando del panel.
import * as dialog from "../action-dialog.js";
import * as api from "../api.js";
import { el } from "../dom.js";
import * as store from "../store.js";

const $ = (selector) => document.querySelector(selector);
const SHOW = 3;

let handlers = {};
let lastKey = "";

function button(label, run, primary = false) {
  const node = el(
    "button",
    { type: "button", class: primary ? "primary" : "secondary" },
    label
  );
  node.addEventListener("click", run);
  return node;
}

function item(advice) {
  const buttons = [];
  const body = el("span", {}, advice.body);
  if (advice.action)
    buttons.push(
      button(
        advice.level === "info" ? "Hacerlo" : "Arreglar…",
        async () => {
          await dialog.open(advice.action);
          load(true);
        },
        true
      )
    );
  if (advice.command === "refresh")
    buttons.push(button("Comprobar ahora", () => handlers.refresh?.(), true));
  if (advice.command === "autostart")
    buttons.push(
      button(
        "Activar",
        async () => {
          try {
            await api.setAutostart(true);
            load(true);
          } catch (error) {
            body.textContent = `No se pudo activar: ${error?.message ?? error}`;
          }
        },
        true
      )
    );
  if (advice.route)
    buttons.push(
      button(advice.action ? "Ver detalle" : "Ir", () => {
        location.hash = `#/${advice.route}`;
      })
    );
  return el(
    "li",
    { class: `advice ${advice.level}`, data: { advice: advice.id } },
    el("div", { class: "text" }, el("strong", {}, advice.title), body),
    el("div", { class: "buttons" }, ...buttons)
  );
}

export async function load(force = false) {
  const snapshot = store.get();
  const key = snapshot
    ? `${snapshot.checked_at}|${snapshot.lamps.map((lamp) => lamp.led).join()}`
    : "none";
  if (!force && key === lastKey) return;
  lastKey = key;
  let list = [];
  try {
    list = await api.advice();
  } catch {
    list = [];
  }
  const box = $("#advice");
  box.hidden = !list.length;
  $("#advice-list").replaceChildren(...list.slice(0, SHOW).map(item));
}

export function setup(bindings) {
  handlers = bindings;
  store.subscribe(() => load());
  api.onActionDone(() => load(true));
  load(true);
}
