// Vista Aprender: probador de enrutado. Escribe lo que pedirías a un agente y
// mira qué skill se activaría (`mr route --json --top 3`).
import * as api from "../api.js";
import { el } from "../dom.js";

const $ = (selector) => document.querySelector(selector);

const EXAMPLES = [
  "revisa la accesibilidad de mi web",
  "por dónde empiezo con este proyecto",
  "mi portátil va lento",
  "audita la seguridad del login",
];

function result(entry, best) {
  const width =
    best > 0 ? Math.max(4, Math.round((entry.score / best) * 100)) : 0;
  // CSSOM, no atributo `style`: la CSP del panel no admite estilos en línea.
  const fill = el("span");
  fill.style.width = `${width}%`;
  return el(
    "li",
    { class: "route-result" },
    el("code", { class: "skill" }, entry.name),
    el("span", { class: "meter", "aria-hidden": "true" }, fill),
    el("span", { class: "score" }, Number(entry.score).toFixed(2))
  );
}

async function ask(text) {
  const out = $("#route-results");
  const note = $("#route-note");
  out.replaceChildren();
  note.textContent = "Buscando…";
  try {
    const answer = await api.route(text);
    const results = answer.results ?? [];
    if (answer.abstain || !results.length) {
      note.textContent =
        "Ninguna skill responde a esa frase. Prueba a decir qué quieres conseguir (auditar, planificar, arreglar…) y sobre qué.";
      return;
    }
    const best = results[0].score;
    out.replaceChildren(...results.map((entry) => result(entry, best)));
    note.textContent = `Se activaría ${results[0].name}. La puntuación es léxica: compara palabras, no es una probabilidad.`;
  } catch (error) {
    note.textContent = `No se pudo consultar: ${error?.message ?? error}`;
  }
}

export function setup() {
  const form = $("#route-form");
  const input = $("#route-input");
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    if (input.value.trim()) ask(input.value);
  });
  $("#route-examples").replaceChildren(
    ...EXAMPLES.map((text) => {
      const chip = el("button", { type: "button", class: "secondary" }, text);
      chip.addEventListener("click", () => {
        input.value = text;
        ask(text);
      });
      return el("li", {}, chip);
    })
  );
}
