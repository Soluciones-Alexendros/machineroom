// Ayudas mínimas de DOM compartidas por las vistas (sin framework, Q5).

/** `el("p", { class: "x", data: { k: "v" } }, "texto", nodo)`. Nunca usa innerHTML. */
export function el(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (value === undefined || value === null || value === false) continue;
    if (key === "class") node.className = value;
    else if (key === "data") Object.assign(node.dataset, value);
    else node.setAttribute(key, value === true ? "" : value);
  }
  node.append(
    ...children.filter((child) => child !== null && child !== undefined)
  );
  return node;
}

/** Texto para mostrar un argv: la ruta de `mr` se abrevia a `mr`. */
export function shell(argv) {
  return argv
    .map((arg, index) =>
      index === 0 && arg.endsWith("/bin/mr")
        ? "mr"
        : /^[\w@%+=:,./~-]+$/.test(arg)
          ? arg
          : `'${arg.replaceAll("'", "'\\''")}'`
    )
    .join(" ");
}
