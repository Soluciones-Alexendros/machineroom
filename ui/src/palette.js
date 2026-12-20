// Paleta de comandos (Ctrl+K): vistas, acciones y tema desde el teclado.

const commands = [];
const $ = (selector) => document.querySelector(selector);
let shown = [];
let active = 0;

/** `{ id, label, hint?, run }`; `hint` es el atajo que se enseña a la derecha. */
export function register(command) {
  commands.push(command);
}

const normalize = (text) =>
  text
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();

export function matches(query) {
  const words = normalize(query).split(/\s+/).filter(Boolean);
  return commands.filter((command) =>
    words.every((word) => normalize(command.label).includes(word))
  );
}

function draw() {
  const list = $("#palette-list");
  list.replaceChildren(
    ...shown.map((command, index) => {
      const item = document.createElement("li");
      item.id = `palette-${command.id}`;
      item.setAttribute("role", "option");
      item.setAttribute("aria-selected", String(index === active));
      item.textContent = command.label;
      if (command.hint) {
        const hint = document.createElement("kbd");
        hint.textContent = command.hint;
        item.append(hint);
      }
      item.addEventListener("click", () => execute(index));
      return item;
    })
  );
  if (!shown.length) {
    const empty = document.createElement("li");
    empty.className = "empty";
    empty.textContent = "Ningún comando coincide";
    list.append(empty);
  }
  $("#palette-input").setAttribute(
    "aria-activedescendant",
    shown[active] ? `palette-${shown[active].id}` : ""
  );
}

function filter() {
  shown = matches($("#palette-input").value);
  active = 0;
  draw();
}

function execute(index) {
  const command = shown[index];
  if (!command) return;
  close();
  command.run();
}

export function open() {
  const dialog = $("#palette");
  if (dialog.open) return;
  $("#palette-input").value = "";
  filter();
  dialog.showModal();
  $("#palette-input").focus();
}

export function close() {
  const dialog = $("#palette");
  if (dialog.open) dialog.close();
}

export function setup() {
  $("#open-palette").addEventListener("click", open);
  $("#palette-input").addEventListener("input", filter);
  $("#palette-input").addEventListener("keydown", (event) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (step && shown.length) {
      event.preventDefault();
      active = (active + step + shown.length) % shown.length;
      draw();
    } else if (event.key === "Enter") {
      event.preventDefault();
      execute(active);
    }
  });
  // Clic fuera del contenido cierra.
  $("#palette").addEventListener("click", (event) => {
    if (event.target === $("#palette")) close();
  });
}
