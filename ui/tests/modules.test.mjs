// Módulos del frontend sin DOM (o con lo justo simulado), sin navegador.
//
//   node --test ui/tests/modules.test.mjs
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { ago, clock } from "../src/time.js";
import { shell } from "../src/dom.js";
import { copy } from "../src/clipboard.js";
import * as api from "../src/api.js";
import * as keys from "../src/keys.js";
import * as palette from "../src/palette.js";
import * as store from "../src/store.js";

const MINUTE = 60;
const HOUR = 60 * MINUTE;

beforeEach(() => {
  globalThis.window = {};
});

test("la antigüedad cambia de unidad sin saltos raros", () => {
  const now = 1_000_000;
  for (const [seconds, text] of [
    [0, "hace un momento"],
    [-30, "hace un momento"], // reloj adelantado
    [44, "hace un momento"],
    [45, "hace 1 min"],
    [59 * MINUTE + 20, "hace 59 min"],
    [59 * MINUTE + 40, "hace 1 h"],
    [47 * HOUR, "hace 47 h"],
    [48 * HOUR, "hace 2 días"],
  ])
    assert.equal(ago(now - seconds, now), text, `${seconds} s`);
  assert.equal(ago(0, now), "sin comprobar");
  assert.equal(ago(undefined, now), "sin comprobar");
  assert.match(clock(now), /^\d{1,2}:\d{2}$/);
});

test("el comando que se copia es seguro de pegar en una terminal", () => {
  assert.equal(shell(["/rt/bin/mr", "doctor", "--fast"]), "mr doctor --fast");
  assert.equal(shell(["mr", "/x/bin/mr"]), "mr /x/bin/mr");
  assert.equal(
    shell(["mr", "a b", "$(rm)", "", "it's", "ñ"]),
    "mr 'a b' '$(rm)' '' 'it'\\''s' 'ñ'"
  );
});

test("el almacén avisa a cada vista hasta que se da de baja", () => {
  const seen = [];
  const off = store.subscribe((snapshot) => seen.push(snapshot.id));
  store.set(null); // sin datos no pisa lo que hubiera
  assert.equal(store.get(), null);
  store.set({ id: 1 });
  store.set(undefined);
  assert.deepEqual(store.get(), { id: 1 });
  const late = [];
  store.subscribe((snapshot) => late.push(snapshot.id));
  off();
  store.set({ id: 2 });
  assert.deepEqual(seen, [1]);
  assert.deepEqual(late, [1, 2]);
});

test("cada función del puente llama a su comando con sus argumentos", async () => {
  await assert.rejects(api.status(), /API de Tauri no está disponible/);
  api.onChange(() => assert.fail("sin eventos no hay avisos"));

  const listeners = {};
  window.__TAURI__ = {
    core: { invoke: async (...args) => args },
    event: { listen: (name, handler) => (listeners[name] = handler) },
  };
  const action = { id: "rollback" };
  for (const [call, expected] of [
    [api.status(), ["machineroom_status"]],
    [api.refresh(), ["machineroom_refresh"]],
    [api.report("json"), ["machineroom_report", { format: "json" }]],
    [api.actions(), ["machineroom_actions"]],
    [api.actionPlan(action), ["machineroom_action_plan", { action }]],
    [
      api.runAction(action, true),
      ["machineroom_action_run", { action, preview: true }],
    ],
    [api.journal(), ["machineroom_journal"]],
    [api.advice(), ["machineroom_advice"]],
    [api.setAutostart(false), ["machineroom_autostart", { enable: false }]],
    [api.route("hola"), ["machineroom_route", { text: "hola" }]],
  ])
    assert.deepEqual(await call, expected);

  const got = [];
  api.onChange((payload) => got.push(["change", payload]));
  api.onActionLine((payload) => got.push(["line", payload]));
  api.onActionDone((payload) => got.push(["done", payload]));
  for (const name of ["status://changed", "action://line", "action://done"])
    listeners[name]({ payload: name });
  assert.deepEqual(got, [
    ["change", "status://changed"],
    ["line", "action://line"],
    ["done", "action://done"],
  ]);
});

test("la paleta busca por palabras, en cualquier orden y sin acentos", () => {
  for (const label of ["Ir a Diagnóstico", "Tema oscuro", "Comprobar ahora"])
    palette.register({ id: label, label, run() {} });
  const labels = (query) => palette.matches(query).map(({ label }) => label);
  assert.equal(labels("").length, 3);
  assert.deepEqual(labels("  DIAGNOSTICO ir "), ["Ir a Diagnóstico"]);
  assert.deepEqual(labels("tema ahora"), []);
});

test("copiar usa el respaldo cuando la API asíncrona falla", async (t) => {
  const written = [];
  const clipboard = { writeText: async (text) => written.push(text) };
  t.mock.getter(globalThis, "navigator", () => ({ clipboard }));
  assert.equal(await copy("a"), true);
  assert.deepEqual(written, ["a"]);

  clipboard.writeText = () => Promise.reject(new Error("sin permiso"));
  for (const works of [true, false]) {
    const area = {
      style: {},
      setAttribute() {},
      select() {
        this.selected = true;
      },
      remove() {
        this.removed = true;
      },
    };
    globalThis.document = {
      createElement: () => area,
      body: { append() {} },
      execCommand: () => works,
    };
    assert.equal(await copy("b"), works);
    assert.ok(area.value === "b" && area.selected && area.removed);
  }
  delete globalThis.document;
});

test("los atajos no roban teclas a los campos de texto", () => {
  class Field {
    constructor(tagName, isContentEditable = false) {
      Object.assign(this, { tagName, isContentEditable });
    }
  }
  globalThis.HTMLElement = Field;
  let dialog = null;
  globalThis.document = { querySelector: () => dialog };
  let press;
  globalThis.addEventListener = (name, handler) => (press = handler);
  const done = [];
  keys.setup({
    palette: () => done.push("paleta"),
    refresh: () => done.push("comprobar"),
    routes: ["estado", "diagnostico"],
    go: (route) => done.push(route),
  });
  const body = new Field("BODY");
  const key = (event) => {
    let prevented = false;
    press({
      target: body,
      preventDefault: () => (prevented = true),
      ...event,
    });
    return prevented;
  };
  assert.ok(key({ key: "K", ctrlKey: true }));
  assert.ok(key({ key: "r", metaKey: true }));
  assert.ok(key({ key: "2" }));
  assert.ok(!key({ key: "9" })); // no hay novena vista
  assert.ok(!key({ key: "1", altKey: true }));
  assert.ok(!key({ key: "1", ctrlKey: true }));
  assert.ok(!key({ key: "k" }));
  for (const target of [new Field("INPUT"), new Field("DIV", true)])
    assert.ok(!key({ key: "1", target }));
  assert.deepEqual(done, ["paleta", "comprobar", "diagnostico"]);
  // Con un diálogo abierto solo queda «Comprobar ahora» (y nunca se recarga).
  dialog = {};
  assert.ok(key({ key: "k", ctrlKey: true }));
  assert.ok(!key({ key: "1" }));
  assert.ok(key({ key: "r", ctrlKey: true }));
  assert.deepEqual(done.slice(3), ["comprobar"]);
  delete globalThis.document;
});
