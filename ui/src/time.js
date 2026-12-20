// Antigüedad legible de una comprobación ("hace 3 min").

export function ago(checkedAt, now = Date.now() / 1000) {
  if (!checkedAt) return "sin comprobar";
  const seconds = Math.max(0, Math.floor(now - checkedAt));
  if (seconds < 45) return "hace un momento";
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `hace ${minutes} min`;
  const hours = Math.round(minutes / 60);
  if (hours < 48) return `hace ${hours} h`;
  return `hace ${Math.round(hours / 24)} días`;
}

export function clock(checkedAt) {
  return new Date(checkedAt * 1000).toLocaleTimeString("es-ES", {
    hour: "2-digit",
    minute: "2-digit",
  });
}
