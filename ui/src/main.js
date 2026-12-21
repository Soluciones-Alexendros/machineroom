// Panel de MachineRoom: arranque de vistas, paleta y atajos.
import * as keys from "./keys.js";
import * as palette from "./palette.js";
import * as router from "./router.js";
import * as advice from "./views/advice.js";
import * as diagnosis from "./views/diagnosis.js";
import * as learn from "./views/learn.js";
import * as maintenance from "./views/maintenance.js";
import * as status from "./views/status.js";

const THEMES = { system: "Sistema", light: "Claro", dark: "Oscuro" };

router.setup();
palette.setup();

router.routes().forEach(({ route, label }, index) =>
  palette.register({
    id: `go-${route}`,
    label: `Ir a ${label}`,
    hint: String(index + 1),
    run: () => router.go(route, { focus: true }),
  })
);
palette.register({
  id: "refresh",
  label: "Comprobar ahora",
  hint: "Ctrl R",
  run: () => {
    router.go("estado");
    status.refresh();
  },
});
for (const [choice, name] of Object.entries(THEMES)) {
  palette.register({
    id: `theme-${choice}`,
    label: `Tema: ${name}`,
    run: () => window.machineroomTheme?.choose(choice),
  });
}

palette.register({
  id: "copy-report",
  label: "Copiar informe de diagnóstico",
  run: () => diagnosis.copyReport("markdown"),
});

keys.setup({
  palette: palette.open,
  refresh: status.refresh,
  routes: router.routes().map(({ route }) => route),
  go: (route) => router.go(route, { focus: true }),
});

diagnosis.setup();
status.setup();
advice.setup({ refresh: status.refresh });
learn.setup();
maintenance.setup().then((plans) => {
  for (const plan of plans) {
    palette.register({
      id: `action-${maintenance.key(plan.action)}`,
      label: `Acción: ${plan.title}`,
      run: () => {
        router.go("mantenimiento");
        maintenance.run(plan.action);
      },
    });
  }
});
