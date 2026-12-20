"use strict";

// Panel de estado de MachineRoom. El backend (src-tauri) ejecuta `mr doctor`
// y devuelve un Snapshot ya clasificado; aquí solo se pinta.

const REFRESH_MS = 30_000;
const LED_TEXT = {
  green: "Correcto, en reposo",
  blue: "En funcionamiento",
  amber: "Avisos",
  red: "Errores",
};

const invoke = window.__TAURI__?.core?.invoke;
const $ = (selector) => document.querySelector(selector);

let busy = false;

function timeNow() {
  return new Date().toLocaleTimeString("es-ES", {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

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
  card.querySelector("h2").textContent = lamp.label;
  card.querySelector(".summary").textContent = lamp.summary;
  const list = card.querySelector(".findings");
  for (const finding of lamp.findings) {
    if (finding.outcome !== "pass") list.append(findingItem(finding));
  }
  if (!list.children.length) list.remove();
  return card;
}

function render(snapshot) {
  $("#lamps").replaceChildren(...snapshot.lamps.map(lampCard));
  const version = snapshot.version
    ? `versión ${snapshot.version}`
    : "versión desconocida";
  $("#meta").textContent =
    `${snapshot.runtime} · ${version} · comprobado a las ${timeNow()}`;
}

function renderError(message) {
  const lamp = {
    label: "Panel",
    led: "red",
    summary: `No se pudo comprobar el estado: ${message}`,
    findings: [],
  };
  $("#lamps").replaceChildren(lampCard(lamp));
  $("#meta").textContent = `Error a las ${timeNow()}`;
}

async function refresh() {
  if (busy) return;
  busy = true;
  const button = $("#refresh");
  button.disabled = true;
  $("#meta").textContent = "Comprobando…";
  try {
    if (!invoke) throw new Error("la API de Tauri no está disponible");
    render(await invoke("machineroom_status"));
  } catch (error) {
    renderError(String(error?.message ?? error));
  } finally {
    busy = false;
    button.disabled = false;
  }
}

function selectTab(tab) {
  for (const other of document.querySelectorAll('[role="tab"]')) {
    const selected = other === tab;
    other.setAttribute("aria-selected", String(selected));
    other.tabIndex = selected ? 0 : -1;
    document.getElementById(other.getAttribute("aria-controls")).hidden =
      !selected;
  }
  tab.focus();
  document.dispatchEvent(
    new CustomEvent("machineroom:tab", { detail: tab.id })
  );
}

function setupTabs() {
  const tabs = [...document.querySelectorAll('[role="tab"]')];
  for (const tab of tabs) {
    tab.addEventListener("click", () => selectTab(tab));
    tab.addEventListener("keydown", (event) => {
      const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
      if (!step) return;
      event.preventDefault();
      const next = tabs[(tabs.indexOf(tab) + step + tabs.length) % tabs.length];
      selectTab(next);
    });
  }
}

setupTabs();
$("#refresh").addEventListener("click", refresh);
refresh();
setInterval(() => {
  if (!document.hidden) refresh();
}, REFRESH_MS);
