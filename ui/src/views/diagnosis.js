// Vista Diagnóstico: todas las comprobaciones con su explicación, remedio,
// comando para reproducirlas y enlace a la documentación. «Arreglar» solo
// aparece cuando el backend reconoce el remedio como acción del catálogo.
import * as dialog from "../action-dialog.js";
import * as api from "../api.js";
import { copy } from "../clipboard.js";
import { shell } from "../dom.js";
import * as store from "../store.js";

const $ = (selector) => document.querySelector(selector);

const FILTERS = {
  problems: (check) =>
    check.severity === "error" || check.severity === "warning",
  errors: (check) => check.severity === "error",
  warnings: (check) => check.severity === "warning",
  all: () => true,
};

const BADGE = {
  error: "Error",
  warning: "Aviso",
};

let filter = "problems";
let query = "";

const normalize = (text) =>
  String(text ?? "")
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();

function badge(check) {
  if (BADGE[check.severity]) return BADGE[check.severity];
  return check.outcome === "not_applicable" ? "No aplica" : "Correcto";
}

/** `docs/install.md#x` → `#/docs/install.md#x` (contrato de la pestaña Documentación). */
export function docLink(doc) {
  return `#/docs/${String(doc).replace(/^docs\//, "")}`;
}

export function reproduce(snapshot, check) {
  return `mr doctor --harness all --user --source "${snapshot.runtime}" --json | jq '.checks[] | select(.id == "${check.id}")'`;
}

function el(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (key === "class") node.className = value;
    else if (key === "data") Object.assign(node.dataset, value);
    else node.setAttribute(key, value);
  }
  node.append(
    ...children.filter((child) => child !== null && child !== undefined)
  );
  return node;
}

function copyButton(label, text) {
  const button = el("button", { type: "button", class: "copy" }, label);
  button.addEventListener("click", async () =>
    toast((await copy(text)) ? "Copiado" : "No se pudo copiar")
  );
  return button;
}

function commandBlock(label, argvOrText) {
  const text = Array.isArray(argvOrText) ? shell(argvOrText) : argvOrText;
  return el(
    "div",
    { class: "command" },
    el("pre", { tabindex: "0" }, el("code", {}, text)),
    copyButton(label, text)
  );
}

function fixBlock(fix) {
  if (!fix) return null;
  const box = el(
    "div",
    { class: `fix ${fix.scope}` },
    el("p", {}, el("strong", {}, "Remedio: "), fix.summary)
  );
  if (fix.action) {
    const button = el(
      "button",
      { type: "button", class: "fix-run" },
      "Arreglar…"
    );
    button.addEventListener("click", () => dialog.open(fix.action));
    box.append(button);
  }
  if (fix.argv) {
    if (fix.dry_run)
      box.append(
        el("p", { class: "muted" }, "Vista previa sin cambios:"),
        commandBlock("Copiar vista previa", fix.dry_run)
      );
    box.append(
      el("p", { class: "muted" }, "Arreglo:"),
      commandBlock("Copiar arreglo", fix.argv)
    );
  } else {
    box.append(
      el(
        "p",
        { class: "muted" },
        "Este arreglo no lo ejecuta el panel: hazlo tú desde la terminal."
      )
    );
  }
  return box;
}

function checkRow(snapshot, lamp, check, isNew) {
  const key = `${lamp.id}/${check.id}`;
  const summary = el(
    "summary",
    {},
    el(
      "span",
      { class: `badge ${check.severity}`, data: { outcome: check.outcome } },
      badge(check)
    ),
    el("span", { class: "title" }, check.title ?? check.id),
    el("code", {}, check.id),
    isNew ? el("span", { class: "badge new" }, "nuevo") : null
  );
  const body = el(
    "div",
    { class: "body" },
    check.why ? el("p", { class: "why" }, check.why) : null,
    el(
      "p",
      { class: "detail" },
      el("strong", {}, "Detalle: "),
      check.detail || "—"
    ),
    fixBlock(check.fix),
    el("p", { class: "muted" }, "Reproducir en la terminal:"),
    commandBlock("Copiar comando", reproduce(snapshot, check)),
    check.doc
      ? el(
          "p",
          {},
          el("a", { href: docLink(check.doc) }, "Leer en la documentación")
        )
      : null
  );
  const row = el(
    "details",
    { class: "check", id: `check-${key.replace("/", "--")}`, data: { key } },
    summary,
    body
  );
  return row;
}

function render(snapshot) {
  const keep = filter;
  const matchesQuery = (check) =>
    !query ||
    [check.id, check.title, check.detail, check.why].some((text) =>
      normalize(text).includes(query)
    );
  const fresh = new Set(snapshot.delta?.new ?? []);
  const open = new Set(
    [...document.querySelectorAll("#diag-groups details[open]")].map(
      (row) => row.dataset.key
    )
  );
  const groups = [];
  for (const lamp of snapshot.lamps) {
    const checks = (lamp.checks?.length ? lamp.checks : lamp.findings).filter(
      (check) => FILTERS[keep](check) && matchesQuery(check)
    );
    if (!checks.length) continue;
    const rows = checks.map((check) => {
      const row = checkRow(
        snapshot,
        lamp,
        check,
        fresh.has(`${lamp.id}/${check.id}`)
      );
      if (open.has(row.dataset.key)) row.open = true;
      return row;
    });
    groups.push(
      el(
        "section",
        { class: "group", data: { lamp: lamp.id } },
        el(
          "h2",
          {},
          el("span", {
            class: `led ${lamp.led}`,
            role: "img",
            "aria-label": lamp.summary,
          }),
          lamp.label
        ),
        ...rows
      )
    );
  }
  if (!groups.length) {
    groups.push(
      el(
        "p",
        { class: "empty" },
        keep === "problems" && !query
          ? "Sin problemas: todas las comprobaciones pasan."
          : "Ninguna comprobación coincide."
      )
    );
  }
  $("#diag-groups").replaceChildren(...groups);
  const { new: added = [], resolved = [] } = snapshot.delta ?? {};
  const parts = [];
  if (added.length)
    parts.push(`${added.length} nuevo${added.length > 1 ? "s" : ""}`);
  if (resolved.length)
    parts.push(
      `${resolved.length} resuelto${resolved.length > 1 ? "s" : ""}: ${resolved.join(", ")}`
    );
  $("#diag-delta").textContent = parts.length
    ? `Desde la comprobación anterior: ${parts.join(" · ")}`
    : "";
  showLinked();
}

// Ficha enlazada que falta por enseñar. Se enseña una vez por navegación: cada
// repintado (al escribir en el buscador, con cada comprobación) no debe volver
// a llevarse el foco.
let linked = null;

/** `#/diagnostico/<piloto>/<check>` abre y enseña ese check. */
function followHash() {
  const [, route, lamp, check] = location.hash.split("/");
  linked = route === "diagnostico" && lamp && check ? { lamp, check } : null;
  showLinked();
}

function showLinked() {
  if (!linked || !store.get()) return;
  const { lamp, check } = linked;
  linked = null;
  let row = document.getElementById(`check-${lamp}--${check}`);
  if (!row && filter !== "all") {
    setFilter("all");
    row = document.getElementById(`check-${lamp}--${check}`);
  }
  if (!row) return;
  row.open = true;
  row.scrollIntoView({ block: "center" });
  row.querySelector("summary").focus();
}

function setFilter(next) {
  filter = next;
  for (const button of document.querySelectorAll("[data-filter]")) {
    const checked = button.dataset.filter === next;
    button.setAttribute("aria-checked", String(checked));
    button.tabIndex = checked ? 0 : -1;
  }
  const snapshot = store.get();
  if (snapshot) render(snapshot);
}

let timer;
function toast(text) {
  const node = $("#diag-toast");
  node.textContent = text;
  clearTimeout(timer);
  timer = setTimeout(() => (node.textContent = ""), 2000);
}

async function copyReport(format) {
  try {
    toast(
      (await copy(await api.report(format)))
        ? "Informe copiado"
        : "No se pudo copiar"
    );
  } catch (error) {
    toast(`No se pudo generar el informe: ${error?.message ?? error}`);
  }
}

export { copyReport };

export function setup() {
  for (const button of document.querySelectorAll("[data-filter]")) {
    button.addEventListener("click", () => setFilter(button.dataset.filter));
    button.addEventListener("keydown", (event) => {
      const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[
        event.key
      ];
      if (!step) return;
      event.preventDefault();
      const all = [...document.querySelectorAll("[data-filter]")];
      const next = all[(all.indexOf(button) + step + all.length) % all.length];
      setFilter(next.dataset.filter);
      next.focus();
    });
  }
  $("#diag-search").addEventListener("input", (event) => {
    query = normalize(event.target.value.trim());
    const snapshot = store.get();
    if (snapshot) render(snapshot);
  });
  $("#copy-report").addEventListener("click", () => copyReport("markdown"));
  $("#copy-json").addEventListener("click", () => copyReport("json"));
  document.addEventListener("machineroom:route", (event) => {
    if (event.detail === "diagnostico") followHash();
  });
  setFilter(filter);
  store.subscribe(render);
  followHash();
}
