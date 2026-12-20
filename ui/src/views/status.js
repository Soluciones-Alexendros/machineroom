// Vista Estado: pilotos por agente. El backend entrega el Snapshot ya
// clasificado; aquí solo se pinta y se dice de cuándo es el dato.
import * as api from "../api.js";
import { ago, clock } from "../time.js";

const LED_TEXT = {
  green: "Correcto, en reposo",
  blue: "En funcionamiento",
  amber: "Avisos",
  red: "Errores",
};

const $ = (selector) => document.querySelector(selector);

let latest = null;
let busy = false;

function findingItem(finding) {
  const item = document.createElement("li");
  item.className = `finding ${finding.severity}`;
  const id = document.createElement("code");
  id.textContent = finding.id;
  item.append(id, ` ${finding.detail}`);
  return item;
}

function lampCard(lamp) {
  const card = $("#lamp-template").content.firstElementChild.cloneNode(true);
  const led = card.querySelector(".led");
  led.classList.add(lamp.led);
  led.setAttribute("role", "img");
  led.setAttribute("aria-label", LED_TEXT[lamp.led] ?? lamp.led);
  card.dataset.led = lamp.led;
  card.dataset.lamp = lamp.id;
  card.querySelector("h2").textContent = lamp.label;
  card.querySelector(".summary").textContent = lamp.summary;
  const list = card.querySelector(".findings");
  for (const finding of lamp.findings) {
    if (finding.outcome !== "pass") list.append(findingItem(finding));
  }
  if (!list.children.length) list.remove();
  return card;
}

function meta() {
  if (!latest) return;
  const version = latest.version
    ? `versión ${latest.version}`
    : "versión desconocida";
  const when = latest.checked_at
    ? `comprobado ${ago(latest.checked_at)} (${clock(latest.checked_at)})`
    : "sin comprobar";
  const parts = [latest.runtime, version, when];
  if (latest.cached) parts.push("dato guardado, comprobando…");
  else if (busy) parts.push("comprobando…");
  $("#meta").textContent = parts.join(" · ");
  $("#meta").dataset.cached = String(Boolean(latest.cached));
}

export function render(snapshot) {
  if (!snapshot) return;
  latest = snapshot;
  $("#lamps").replaceChildren(...snapshot.lamps.map(lampCard));
  meta();
}

function renderError(message) {
  $("#lamps").replaceChildren(
    lampCard({
      id: "panel",
      label: "Panel",
      led: "red",
      summary: `No se pudo comprobar el estado: ${message}`,
      findings: [],
    })
  );
  $("#meta").textContent = "Error al comprobar";
}

/** Comprobación completa a demanda («Comprobar ahora», Ctrl+R, paleta, bandeja). */
export async function refresh() {
  if (busy) return;
  busy = true;
  const button = $("#refresh");
  button.disabled = true;
  if (latest) meta();
  else $("#meta").textContent = "Comprobando…";
  try {
    render(await api.refresh());
  } catch (error) {
    renderError(String(error?.message ?? error));
  } finally {
    busy = false;
    button.disabled = false;
    meta();
  }
}

export async function setup() {
  $("#refresh").addEventListener("click", refresh);
  api.onChange(render);
  try {
    const snapshot = await api.status();
    if (snapshot) render(snapshot);
    else $("#meta").textContent = "Comprobando por primera vez…";
  } catch (error) {
    renderError(String(error?.message ?? error));
  }
  // Solo refresca el texto «hace N min»; el backend avisa de los cambios.
  setInterval(meta, 30_000);
}
