// Tests del frontend del panel sin WebKitGTK: sirve `ui/src` como estático y
// sustituye `window.__TAURI__` por un simulacro con snapshots de prueba.
//
//   node --test ui/tests/*.test.mjs
//
// Necesita `playwright` con Chromium (en Arch: `npm i -g playwright` y
// `npx playwright install chromium`). Sin él, la prueba falla con un mensaje
// claro: no se da por buena.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../src/", import.meta.url));
const TYPES = {
  ".html": "text/html",
  ".js": "text/javascript",
  ".css": "text/css",
};

function loadPlaywright() {
  const require = createRequire(import.meta.url);
  try {
    return require("playwright");
  } catch {
    throw new Error(
      "playwright no está instalado: ver la cabecera de este fichero"
    );
  }
}

const lamp = (id, label, led, findings = []) => ({
  id,
  label,
  led,
  summary: {
    green: "Correcto, en reposo",
    blue: "En funcionamiento",
    amber: "Hay avisos",
    red: "Hay errores",
  }[led],
  findings,
  checks: [
    ...findings,
    {
      id: `${id}-ok`,
      outcome: "pass",
      severity: "info",
      detail: "todo en orden",
      title: `Comprobación sana de ${label}`,
    },
  ],
});

const SNAPSHOT = {
  runtime: "/home/op/.local/share/machineroom/current",
  version: "12.5.0",
  checked_at: Math.floor(Date.now() / 1000) - 600,
  cached: true,
  delta: {
    new: ["opencode/opencode-mcp"],
    resolved: ["runtime/runtime-digest"],
  },
  lamps: [
    lamp("runtime", "Runtime", "blue"),
    lamp("claude-code", "Claude Code", "green"),
    lamp("grok-build", "Grok Build", "amber", [
      {
        id: "discovery-duplicates",
        outcome: "fail",
        severity: "warning",
        detail: "2 skills visibles",
      },
    ]),
    lamp("opencode", "OpenCode", "red", [
      {
        id: "opencode-mcp",
        outcome: "fail",
        severity: "error",
        detail: "<b>apunta</b> a otro runtime",
        title: "Servidor MCP en OpenCode",
        why: "OpenCode debe apuntar el MCP al runtime activo.",
        doc: "docs/install.md#verificación",
        fix: {
          scope: "harness",
          summary: "Reinstalar la instalación única.",
          argv: ["mr", "install", "--harness", "all", "--user", "--verify"],
          dry_run: ["mr", "install", "--harness", "all", "--user", "--dry-run"],
          action: { id: "reinstall-agent", harness: "all" },
        },
      },
    ]),
  ],
};

// Se ejecuta en la página antes que sus scripts.
function mockTauri(snapshot) {
  const listeners = {};
  const MR = "/rt/bin/mr";
  const PLANS = {
    "diagnose-runtime": {
      title: "Diagnosticar el runtime",
      confirm: "none",
      command: [MR, "diagnose", "--runtime", "/rt", "--json"],
    },
    "reinstall-agent": {
      title: "Reinstalar todos los agentes",
      confirm: "normal",
      command: [MR, "install", "--harness", "all", "--user", "--verify"],
      preview: [MR, "install", "--harness", "all", "--user", "--dry-run"],
      verify: [MR, "doctor", "--harness", "all", "--user"],
    },
    "update-apply": {
      title: "Actualizar MachineRoom",
      confirm: "reinforced",
      confirm_word: "actualizar",
      command: [MR, "update", "--apply", "--json"],
      preview: [MR, "update", "--check", "--json"],
    },
    rollback: {
      title: "Volver a la versión anterior",
      confirm: "reinforced",
      confirm_word: "revertir",
      command: [MR, "rollback", "--json"],
    },
  };
  const plan = (action) => ({
    action,
    description: "descripción",
    preview: null,
    verify: null,
    confirm_word: null,
    mutates: PLANS[action.id].confirm !== "none",
    ...PLANS[action.id],
  });
  const journal = [];
  window.__calls = [];
  window.__runs = [];
  window.__emit = (payload, name = "status://changed") =>
    (listeners[name] ?? []).forEach((handler) => handler({ payload }));
  window.__TAURI__ = {
    core: {
      invoke: async (command, args) => {
        window.__calls.push(command);
        // Los tests fuerzan errores del backend (Tauri rechaza con un texto).
        const failure = window.__fail?.[command];
        if (failure) throw failure;
        if (window.__gate?.[command]) await window.__gate[command];
        if (command === "machineroom_status") return snapshot;
        if (command === "machineroom_report") {
          window.__reportArgs = args;
          return `informe ${args.format}`;
        }
        if (command === "machineroom_refresh") {
          return {
            ...snapshot,
            cached: false,
            checked_at: Math.floor(Date.now() / 1000),
          };
        }
        if (command === "machineroom_actions")
          return Object.keys(PLANS).map((id) => plan({ id }));
        if (command === "machineroom_action_plan") return plan(args.action);
        if (command === "machineroom_journal") return [...journal];
        if (command === "machineroom_advice") {
          const list = [
            {
              id: "fix/opencode/opencode-mcp",
              level: "error",
              title: "OpenCode: Servidor MCP en OpenCode",
              body: "Reinstalar. Se puede arreglar desde el panel.",
              route: "diagnostico/opencode/opencode-mcp",
              action: { id: "reinstall-agent", harness: "all" },
              command: null,
            },
            {
              id: "autostart",
              level: "info",
              title: "Arranca el panel con la sesión",
              body: "Se queda en la bandeja.",
              route: null,
              action: null,
              command: "autostart",
            },
            {
              id: "update-check",
              level: "info",
              title: "Busca si hay una versión nueva",
              body: "Solo consulta.",
              route: null,
              action: { id: "diagnose-runtime" },
              command: null,
            },
            {
              id: "learn-route",
              level: "info",
              title: "Prueba qué skill responde",
              body: "",
              route: "aprender",
              action: null,
              command: null,
            },
          ];
          return window.__autostart
            ? list.filter((a) => a.id !== "autostart")
            : list;
        }
        if (command === "machineroom_autostart") {
          window.__autostart = args.enable;
          return args.enable;
        }
        if (command === "machineroom_route") {
          window.__routeArgs = args;
          if (args.text.includes("xyzzy"))
            return { outcome: "out_of_scope", abstain: true, results: [] };
          return {
            outcome: "pass",
            abstain: false,
            query: args.text,
            results: [
              { name: "web-compliance", score: 5.66 },
              { name: "web-performance", score: 1.18 },
            ],
          };
        }
        if (command === "machineroom_action_run") {
          window.__runs.push(args);
          const p = plan(args.action);
          const argv = args.preview ? p.preview : p.command;
          window.__emit(
            { stream: "stdout", text: `ejecutando ${argv[1]}` },
            "action://line"
          );
          await new Promise((resolve) => setTimeout(resolve, 50));
          const result = args.preview
            ? "previewed"
            : p.confirm === "none"
              ? "done"
              : "resolved";
          const outcome = {
            action: args.action,
            title: p.title,
            preview: args.preview,
            result,
            run: { argv, code: 0, millis: 1200, tail: ["{}"], outcome: null },
            verify: null,
          };
          const entry = { at: Math.floor(Date.now() / 1000), ...outcome };
          journal.unshift(entry);
          window.__emit(entry, "action://done");
          return outcome;
        }
        throw new Error(`comando desconocido ${command}`);
      },
    },
    event: {
      listen: async (name, handler) => (listeners[name] ??= []).push(handler),
    },
  };
}

let server;
let browser;
let base;

before(async () => {
  server = createServer(async (request, response) => {
    const path = normalize(
      join(root, new URL(request.url, "http://x").pathname)
    );
    const file = path.endsWith("/") ? join(path, "index.html") : path;
    try {
      if (!file.startsWith(root)) throw new Error("fuera de ui/src");
      const body = await readFile(file);
      response.writeHead(200, {
        "content-type": TYPES[extname(file)] ?? "application/octet-stream",
      });
      response.end(body);
    } catch {
      response.writeHead(404).end();
    }
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  base = `http://127.0.0.1:${server.address().port}/`;
  browser = await loadPlaywright().chromium.launch();
});

after(async () => {
  await browser?.close();
  server?.close();
});

async function open(snapshot = SNAPSHOT, hash = "") {
  const page = await browser.newPage();
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.addInitScript(mockTauri, snapshot);
  await page.goto(base + hash);
  await page.waitForSelector(".lamp", { state: "attached" });
  return { page, errors };
}

test("abre al instante desde la cache, sin lanzar una comprobación completa", async () => {
  const { page, errors } = await open();
  assert.deepEqual(await page.locator(".lamp h2").allTextContents(), [
    "Runtime",
    "Claude Code",
    "Grok Build",
    "OpenCode",
  ]);
  assert.deepEqual(
    await page
      .locator(".lamp")
      .evaluateAll((cards) => cards.map((card) => card.dataset.led)),
    ["blue", "green", "amber", "red"]
  );
  const meta = await page.locator("#meta").textContent();
  assert.match(meta, /versión 12\.5\.0/);
  assert.match(meta, /hace 10 min/);
  assert.match(meta, /dato guardado/);
  // Solo lecturas baratas: estado guardado, catálogo e historial; nunca doctor.
  assert.deepEqual(
    [...new Set(await page.evaluate(() => window.__calls))].sort(),
    [
      "machineroom_actions",
      "machineroom_advice",
      "machineroom_journal",
      "machineroom_status",
    ]
  );
  // El detalle de doctor se pinta como texto, nunca como HTML.
  assert.equal(await page.locator(".finding b").count(), 0);
  assert.deepEqual(errors, []);
  await page.close();
});

test("los eventos del backend repintan los pilotos", async () => {
  const { page } = await open();
  await page.evaluate((snapshot) => {
    window.__emit({
      ...snapshot,
      cached: false,
      lamps: snapshot.lamps.map((l) => ({ ...l, led: "green", findings: [] })),
    });
  }, SNAPSHOT);
  assert.deepEqual(
    await page
      .locator(".lamp")
      .evaluateAll((cards) => [
        ...new Set(cards.map((card) => card.dataset.led)),
      ]),
    ["green"]
  );
  assert.doesNotMatch(
    await page.locator("#meta").textContent(),
    /dato guardado/
  );
  await page.close();
});

test("Ctrl+R comprueba sin recargar la ventana", async () => {
  const { page } = await open();
  await page.evaluate(() => (window.__marker = true));
  await page.keyboard.press("Control+r");
  await page.waitForFunction(() =>
    window.__calls.includes("machineroom_refresh")
  );
  assert.equal(await page.evaluate(() => window.__marker), true);
  await page.close();
});

test("la paleta filtra sin acentos y ejecuta con Intro", async () => {
  const { page } = await open();
  await page.keyboard.press("Control+k");
  assert.equal(
    await page.locator("#palette").evaluate((dialog) => dialog.open),
    true
  );
  await page.keyboard.type("documentacion");
  assert.deepEqual(await page.locator("#palette-list li").allTextContents(), [
    "Ir a Documentación5",
  ]);
  await page.keyboard.press("Enter");
  assert.equal(
    await page.locator("#palette").evaluate((dialog) => dialog.open),
    false
  );
  assert.equal(await page.locator("#view-docs").isHidden(), false);
  assert.equal(new URL(page.url()).hash, "#/docs");
  await page.keyboard.press("Control+k");
  await page.keyboard.type("tema oscuro");
  await page.keyboard.press("Enter");
  assert.equal(
    await page.evaluate(() => document.documentElement.dataset.theme),
    "dark"
  );
  await page.close();
});

test("los números cambian de vista y el hash abre la vista enlazada", async () => {
  const { page } = await open(SNAPSHOT, "#/docs/install.md#arch");
  assert.equal(
    await page.locator("#tab-docs").getAttribute("aria-selected"),
    "true"
  );
  await page.keyboard.press("1");
  assert.equal(
    await page.locator("#tab-status").getAttribute("aria-selected"),
    "true"
  );
  assert.equal(await page.locator("#view-docs").isHidden(), true);
  await page.close();
});

test("sin snapshot todavía, dice que está comprobando por primera vez", async () => {
  const page = await browser.newPage();
  await page.addInitScript(mockTauri, null);
  await page.goto(base);
  await page.waitForFunction(() =>
    document.querySelector("#meta").textContent.includes("primera vez")
  );
  assert.equal(await page.locator(".lamp").count(), 0);
  await page.close();
});

test("Diagnóstico explica, propone el remedio y enlaza la documentación", async () => {
  const { page, errors } = await open(SNAPSHOT, "#/diagnostico");
  assert.equal(
    await page.locator("#tab-diagnosis").getAttribute("aria-selected"),
    "true"
  );
  // Por defecto solo los problemas, agrupados por piloto.
  assert.deepEqual(
    await page.locator("#diag-groups .group h2").allTextContents(),
    ["Grok Build", "OpenCode"]
  );
  const row = page.locator("#check-opencode--opencode-mcp");
  assert.match(
    await row.locator("summary").textContent(),
    /Servidor MCP en OpenCode/
  );
  assert.match(await row.locator("summary").textContent(), /nuevo/);
  await row.locator("summary").click();
  assert.match(await row.locator(".why").textContent(), /runtime activo/);
  assert.equal(
    await row.locator(".detail b").count(),
    0,
    "el detalle es texto"
  );
  const commands = await row.locator(".command code").allTextContents();
  assert.deepEqual(commands.slice(0, 2), [
    "mr install --harness all --user --dry-run",
    "mr install --harness all --user --verify",
  ]);
  assert.match(commands[2], /select\(\.id == "opencode-mcp"\)/);
  assert.equal(
    await row.locator("a").getAttribute("href"),
    "#/docs/install.md#verificación"
  );
  assert.match(
    await page.locator("#diag-delta").textContent(),
    /1 nuevo · 1 resuelto: runtime\/runtime-digest/
  );
  assert.deepEqual(errors, []);
  await page.close();
});

test("Diagnóstico filtra, busca sin acentos y copia el informe", async () => {
  const { page } = await open(SNAPSHOT, "#/diagnostico");
  await page.locator('[data-filter="all"]').click();
  assert.equal(await page.locator("#diag-groups .check").count(), 6);
  await page.locator('[data-filter="errors"]').click();
  assert.equal(await page.locator("#diag-groups .check").count(), 1);
  await page.locator('[data-filter="all"]').click();
  await page.locator("#diag-search").fill("comprobacion sana de claude");
  assert.deepEqual(
    await page.locator("#diag-groups .check summary code").allTextContents(),
    ["claude-code-ok"]
  );
  await page.locator("#copy-report").click();
  await page.waitForFunction(() => window.__reportArgs);
  assert.deepEqual(await page.evaluate(() => window.__reportArgs), {
    format: "markdown",
  });
  await page.close();
});

test("un hallazgo de Estado lleva a su ficha en Diagnóstico", async () => {
  const { page } = await open();
  await page.locator('.lamp[data-lamp="grok-build"] .findings a').click();
  await page.waitForFunction(
    () =>
      document.querySelector("#tab-diagnosis").getAttribute("aria-selected") ===
      "true"
  );
  await page.waitForFunction(
    () =>
      document.querySelector("#check-grok-build--discovery-duplicates")?.open
  );
  await page.close();
});

test("Arreglar desde Diagnóstico simula, confirma, ejecuta y queda en el historial", async () => {
  const { page, errors } = await open(
    SNAPSHOT,
    "#/diagnostico/opencode/opencode-mcp"
  );
  const row = page.locator("#check-opencode--opencode-mcp");
  await page.waitForFunction(
    () => document.querySelector("#check-opencode--opencode-mcp")?.open
  );
  await row.locator(".fix-run").click();
  const dialog = page.locator("#action-dialog");
  await dialog.waitFor();
  assert.equal(
    await dialog.locator("h2").textContent(),
    "Reinstalar todos los agentes"
  );
  assert.equal(
    await dialog.locator("#action-command").textContent(),
    "mr install --harness all --user --verify"
  );
  await dialog.locator("#action-preview").click();
  await page.waitForFunction(() =>
    document
      .querySelector("#action-dialog .result")
      .textContent.includes("Simulación")
  );
  assert.match(
    await dialog.locator(".output").textContent(),
    /ejecutando install/
  );
  await dialog.locator("#action-run").click();
  await page.waitForFunction(() =>
    document
      .querySelector("#action-dialog .result")
      .textContent.startsWith("Resuelto")
  );
  assert.deepEqual(await page.evaluate(() => window.__runs), [
    { action: { id: "reinstall-agent", harness: "all" }, preview: true },
    { action: { id: "reinstall-agent", harness: "all" }, preview: false },
  ]);
  await dialog.locator("#action-close").click();
  await page.keyboard.press("3");
  await page.waitForFunction(
    () => document.querySelectorAll("#journal .entry").length === 2
  );
  assert.match(
    await page.locator("#journal .entry").first().textContent(),
    /Reinstalar todos los agentes.*Resuelto/
  );
  assert.deepEqual(errors, []);
  await page.close();
});

test("Mantenimiento: lo que solo lee corre solo y lo arriesgado pide escribir la palabra", async () => {
  const { page, errors } = await open(SNAPSHOT, "#/mantenimiento");
  await page.waitForSelector('[data-action="diagnose-runtime"]');
  await page.locator('[data-action="diagnose-runtime"]').click();
  await page.waitForFunction(
    () =>
      document.querySelector("#action-dialog .result")?.textContent === "Hecho"
  );
  await page.locator("#action-close").click();

  await page.locator('[data-action="update-apply"]').click();
  const run = page.locator("#action-run");
  assert.equal(await run.isDisabled(), true);
  await page.locator("#action-confirm").fill("actualiza");
  assert.equal(await run.isDisabled(), true);
  await page.locator("#action-confirm").fill("Actualizar");
  assert.equal(await run.isDisabled(), false);
  await run.click();
  await page.waitForFunction(() =>
    document
      .querySelector("#action-dialog .result")
      .textContent.startsWith("Resuelto")
  );
  await page.locator("#action-close").click();

  // Sin simulación: no hay botón «Simular».
  await page.locator('[data-action="rollback"]').click();
  assert.equal(await page.locator("#action-preview").count(), 0);
  await page.keyboard.press("Escape");
  assert.equal(
    await page.locator("#action-dialog").evaluate((node) => node.open),
    false
  );
  assert.deepEqual(
    (await page.evaluate(() => window.__runs)).map((run) => run.action.id),
    ["diagnose-runtime", "update-apply"]
  );
  await page.keyboard.press("Control+k");
  await page.keyboard.type("accion volver");
  assert.deepEqual(await page.locator("#palette-list li").allTextContents(), [
    "Acción: Volver a la versión anterior",
  ]);
  assert.deepEqual(errors, []);
  await page.close();
});

test("Qué hacer ahora enseña los tres consejos más urgentes y actúa", async () => {
  const { page, errors } = await open();
  await page.waitForSelector("#advice:not([hidden]) .advice");
  assert.deepEqual(
    await page
      .locator("#advice-list .advice")
      .evaluateAll((items) => items.map((item) => item.dataset.advice)),
    ["fix/opencode/opencode-mcp", "autostart", "update-check"]
  );
  await page
    .locator('[data-advice="autostart"] button', { hasText: "Activar" })
    .click();
  await page.waitForFunction(
    () => !document.querySelector('[data-advice="autostart"]')
  );
  assert.equal(await page.evaluate(() => window.__autostart), true);
  await page
    .locator('[data-advice="fix/opencode/opencode-mcp"] button', {
      hasText: "Arreglar",
    })
    .click();
  await page.locator("#action-dialog").waitFor();
  assert.equal(
    await page.locator("#action-dialog h2").textContent(),
    "Reinstalar todos los agentes"
  );
  await page.locator("#action-close").click();
  await page
    .locator('[data-advice="fix/opencode/opencode-mcp"] button', {
      hasText: "Ver detalle",
    })
    .click();
  await page.waitForFunction(
    () => document.querySelector("#check-opencode--opencode-mcp")?.open
  );
  assert.deepEqual(errors, []);
  await page.close();
});

test("Aprender prueba frases contra el enrutador", async () => {
  const { page, errors } = await open(SNAPSHOT, "#/aprender");
  await page.locator("#route-examples button").first().click();
  await page.waitForSelector(".route-result");
  assert.deepEqual(
    await page.locator(".route-result .skill").allTextContents(),
    ["web-compliance", "web-performance"]
  );
  assert.equal(
    await page
      .locator(".route-result .meter span")
      .first()
      .evaluate((node) => node.style.width),
    "100%"
  );
  assert.match(
    await page.locator("#route-note").textContent(),
    /Se activaría web-compliance/
  );
  await page.locator("#route-input").fill("xyzzy");
  await page.keyboard.press("Enter");
  await page.waitForFunction(() =>
    document
      .querySelector("#route-note")
      .textContent.startsWith("Ninguna skill")
  );
  assert.equal(await page.locator(".route-result").count(), 0);
  assert.deepEqual(await page.evaluate(() => window.__routeArgs), {
    text: "xyzzy",
  });
  assert.deepEqual(errors, []);
  await page.close();
});

const text = (page, selector) => page.locator(selector).textContent();

test("los errores del backend se dicen y no se quedan pegados", async () => {
  const { page, errors } = await open();
  await page.evaluate(
    () => (window.__fail = { machineroom_refresh: "doctor roto" })
  );
  await page.locator("#refresh").click();
  await page.waitForSelector('.lamp[data-lamp="panel"]');
  assert.match(await text(page, ".lamp .summary"), /doctor roto/);
  assert.equal(await text(page, "#meta"), "Error al comprobar");
  assert.equal(await page.locator("#refresh").isDisabled(), false);
  await page.evaluate(() => (window.__fail = {}));
  await page.locator("#refresh").click();
  await page.waitForSelector('.lamp[data-lamp="opencode"]');
  assert.match(await text(page, "#meta"), /hace un momento/);

  // El autoarranque que falla lo dice en su consejo.
  await page.evaluate(
    () => (window.__fail = { machineroom_autostart: "sin permiso" })
  );
  await page.locator('[data-advice="autostart"] button').click();
  await page.waitForFunction(() =>
    document
      .querySelector('[data-advice="autostart"]')
      ?.textContent.includes("sin permiso")
  );
  assert.deepEqual(errors, []);
  await page.close();
});

test("el panel abre aunque fallen todas las lecturas del backend", async () => {
  const page = await browser.newPage();
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.addInitScript(mockTauri, SNAPSHOT);
  await page.addInitScript(() => {
    window.__fail = new Proxy({}, { get: () => "no responde" });
  });
  await page.goto(`${base}#/aprender`);
  await page.waitForSelector('.lamp[data-lamp="panel"]', { state: "attached" });
  await page.locator("#route-input").fill("hola");
  await page.keyboard.press("Enter");
  await page.waitForFunction(() =>
    document.querySelector("#route-note").textContent.includes("no responde")
  );
  assert.equal(await page.locator("#actions > *").count(), 0);
  assert.match(await text(page, "#journal"), /Todavía no se ha ejecutado/);
  await page.keyboard.press("Tab");
  await page.locator("#tab-diagnosis").click();
  await page.evaluate(() => document.querySelector("#copy-json").click());
  await page.waitForFunction(() =>
    document.querySelector("#diag-toast").textContent.includes("no responde")
  );
  assert.deepEqual(errors, []);
  await page.close();
});

test("el enlace a una ficha la abre una vez y no roba el foco después", async () => {
  const { page } = await open(SNAPSHOT, "#/diagnostico/opencode/opencode-ok");
  // La ficha sana no está en «Problemas»: el enlace enseña todo.
  await page.waitForFunction(
    () => document.querySelector("#check-opencode--opencode-ok")?.open
  );
  assert.equal(
    await page.locator('[data-filter="all"]').getAttribute("aria-checked"),
    "true"
  );
  await page.locator("#diag-search").click();
  await page.keyboard.type("opencode");
  assert.equal(await page.locator("#diag-search").inputValue(), "opencode");
  // Tampoco cuando llega una comprobación nueva del backend.
  await page.evaluate((snapshot) => window.__emit(snapshot), SNAPSHOT);
  assert.equal(
    await page.evaluate(() => document.activeElement.id),
    "diag-search"
  );
  await page.locator("#diag-search").fill("nada coincide");
  assert.match(await text(page, "#diag-groups"), /Ninguna comprobación/);
  await page.close();
});

test("los filtros y el tema se manejan con las flechas", async () => {
  const { page } = await open(SNAPSHOT, "#/diagnostico");
  await page.locator('[data-filter="problems"]').focus();
  await page.keyboard.press("ArrowRight");
  const focused = () =>
    page.evaluate(() => [
      document.activeElement.dataset.filter,
      document.activeElement.getAttribute("aria-checked"),
    ]);
  assert.deepEqual(await focused(), ["errors", "true"]);
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("ArrowLeft");
  assert.deepEqual(await focused(), ["all", "true"]);

  await page.locator('[data-theme-choice="system"]').focus();
  await page.keyboard.press("ArrowRight");
  assert.equal(
    await page.evaluate(() => document.documentElement.dataset.theme),
    "light"
  );
  await page.locator("#tab-diagnosis").focus();
  await page.keyboard.press("ArrowRight");
  assert.equal(new URL(page.url()).hash, "#/mantenimiento");
  await page.close();
});

test("la paleta se mueve con las flechas y se cierra con un clic fuera", async () => {
  const { page } = await open();
  const active = () => text(page, '#palette-list [aria-selected="true"]');
  await page.keyboard.press("Control+k");
  const first = await active();
  await page.keyboard.press("ArrowUp");
  assert.notEqual(await active(), first);
  await page.keyboard.press("ArrowDown");
  assert.equal(await active(), first);
  await page.keyboard.type("no hay nada así");
  assert.equal(await text(page, "#palette-list"), "Ningún comando coincide");
  await page.keyboard.press("Enter");
  await page.mouse.click(2, 2);
  assert.equal(await page.locator("#palette").evaluate((d) => d.open), false);
  await page.locator("#open-palette").click();
  await page.locator("#palette-list li", { hasText: "Aprender" }).click();
  assert.equal(new URL(page.url()).hash, "#/aprender");
  await page.close();
});

test("con una acción en marcha no se abre otra ni se cambia de vista", async () => {
  const { page, errors } = await open(SNAPSHOT, "#/mantenimiento");
  await page.evaluate(() => {
    let release;
    window.__gate = {
      machineroom_action_run: new Promise((resolve) => (release = resolve)),
    };
    window.__release = release;
  });
  await page.locator('[data-action="diagnose-runtime"]').click();
  await page.waitForFunction(
    () =>
      document.querySelector("#action-dialog .result")?.textContent ===
      "Ejecutando…"
  );
  await page.keyboard.press("Escape");
  await page.keyboard.press("1");
  await page.keyboard.press("Control+k");
  assert.equal(await page.locator("#palette").evaluate((d) => d.open), false);
  assert.equal(new URL(page.url()).hash, "#/mantenimiento");
  // Aunque algo lo pida por debajo, el diálogo sigue siendo el de la primera.
  await page.evaluate(() =>
    document.querySelector('[data-action="rollback"]').click()
  );
  await page.waitForTimeout(50);
  assert.equal(
    await text(page, "#action-dialog h2"),
    "Diagnosticar el runtime"
  );
  await page.evaluate(() => {
    window.__emit({ stream: "stdout", text: "sigue" }, "action://line");
    window.__release();
  });
  await page.waitForFunction(
    () =>
      document.querySelector("#action-dialog .result")?.textContent === "Hecho"
  );
  assert.match(await text(page, "#action-dialog .output"), /sigue/);
  await page.locator("#action-close").click();
  assert.deepEqual(
    (await page.evaluate(() => window.__runs)).map((run) => run.action.id),
    ["diagnose-runtime"]
  );
  assert.deepEqual(errors, []);
  await page.close();
});

test("una acción que no se puede preparar o que falla lo explica", async () => {
  const { page, errors } = await open(SNAPSHOT, "#/mantenimiento");
  const dialog = page.locator("#action-dialog");
  await page.evaluate(
    () => (window.__fail = { machineroom_action_plan: "versión no válida" })
  );
  await page.locator('[data-action="diagnose-runtime"]').click();
  await dialog.waitFor();
  assert.match(await dialog.textContent(), /No se puede preparar.*versión/);
  await page.locator("#action-close").click();
  await page.evaluate(
    () => (window.__fail = { machineroom_action_run: "ya hay una acción" })
  );
  await page.locator('[data-action="diagnose-runtime"]').click();
  await page.waitForFunction(() =>
    document
      .querySelector("#action-dialog .result")
      ?.textContent.startsWith("No se ejecutó: ya hay una acción")
  );
  await page.locator("#action-close").click();

  // Desde la paleta: lleva a Mantenimiento y abre el mismo diálogo.
  await page.evaluate(() => (window.__fail = {}));
  await page.keyboard.press("1");
  await page.keyboard.press("Control+k");
  await page.keyboard.type("accion volver");
  await page.keyboard.press("Enter");
  await dialog.waitFor();
  assert.equal(
    await dialog.locator("h2").textContent(),
    "Volver a la versión anterior"
  );
  assert.equal(new URL(page.url()).hash, "#/mantenimiento");
  assert.deepEqual(errors, []);
  await page.close();
});

test("el historial enseña la verificación y lo que no quedó resuelto", async () => {
  const { page } = await open(SNAPSHOT, "#/mantenimiento");
  await page.evaluate(() => {
    const invoke = window.__TAURI__.core.invoke;
    const run = { argv: ["/rt/bin/mr", "doctor"], code: null, millis: 50 };
    window.__TAURI__.core.invoke = async (command, args) =>
      command === "machineroom_journal"
        ? [
            {
              at: 1,
              title: "Reinstalar",
              result: "unresolved",
              run: { ...run, code: 0, tail: ["fin"] },
              verify: run,
            },
            { at: 1, title: "Futura", result: "otra", run },
          ]
        : invoke(command, args);
    window.__emit({}, "action://done");
  });
  await page.waitForFunction(
    () => document.querySelectorAll("#journal .entry").length === 2
  );
  const rows = await page.locator("#journal .entry").allTextContents();
  assert.match(
    rows[0],
    /No resuelto.*Verificación: mr doctor → salida —.*fin/s
  );
  assert.match(rows[1], /Futura.*otra/s);
  await page.close();
});
