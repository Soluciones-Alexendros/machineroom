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
        },
      },
    ]),
  ],
};

// Se ejecuta en la página antes que sus scripts.
function mockTauri(snapshot) {
  const listeners = [];
  window.__calls = [];
  window.__emit = (payload) =>
    listeners.forEach((handler) => handler({ payload }));
  window.__TAURI__ = {
    core: {
      invoke: async (command, args) => {
        window.__calls.push(command);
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
        throw new Error(`comando desconocido ${command}`);
      },
    },
    event: {
      listen: async (name, handler) =>
        name === "status://changed" && listeners.push(handler),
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
  assert.deepEqual(await page.evaluate(() => window.__calls), [
    "machineroom_status",
  ]);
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
    "Ir a Documentación3",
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
