
## Ejemplos de input y output

Los ejemplos siguientes cubren los cuatro modos de actuación con el nivel de detalle esperado. Cada ejemplo incluye findings completos, resumen ejecutivo, objetivos trazables, handoff y el plan-markdown íntegro según la plantilla estandarizada.

---

### Ejemplo 1 — Modo `mejora-incremental`

**Input**
```
/web-design-system-audit Alexendros/archivo-510 https://archivo510.example.com
```

**Output**

**1. Resumen ejecutivo**

- **Repositorio y commit**: Alexendros/archivo-510 @ a1b2c3d4e5f6789012345678abcdef0123456789
- **Website analizado**: https://archivo510.example.com
- **Framework / enfoque detectado**: Tailwind CSS + componentes ad-hoc (sin librería de componentes de terceros)
- **Modo de actuación recomendado**: `mejora-incremental`
- **Justificación breve del modo**: Existen tokens parciales en `tailwind.config.ts` y una carpeta `components` con piezas reutilizables. El website refleja la misma paleta cálida. La deuda principal es tokenización incompleta, estilos inline residuales y estados de interacción incompletos. No hay evidencia de que el enfoque actual sea insostenible ni de que se necesite un cambio de framework.
- **Hallazgos por severidad**: blocker 0 / major 3 / minor 4
- **Bloqueantes de handoff**: ninguno

**2. findings**

| id  | repo | commit | layer | severity | confidence | title | evidence | what_is_missing | blocks_handoff |
| --- | ---- | ------ | ----- | -------- | ---------- | ----- | -------- | --------------- | -------------- |
| A-1 | Alexendros/archivo-510 | a1b2c3d4e5f6789012345678abcdef0123456789 | tokens-and-foundations | major | high | Colores de marca hardcodeados en componentes | components/ProductCard.tsx:42 `color: "#c4a484"` | Token de color de marca en el tema de Tailwind | false |
| A-2 | Alexendros/archivo-510 | a1b2c3d4e5f6789012345678abcdef0123456789 | implementation-quality | major | high | Estilos definidos como objeto style dentro de JSX | components/Button.tsx:18 `style={{ padding: "12px 24px", borderRadius: "8px" }}` | Clase utilitaria o variante de componente | false |
| A-3 | Alexendros/archivo-510 | a1b2c3d4e5f6789012345678abcdef0123456789 | tokens-and-foundations | major | high | Escala de spacing incompleta y no documentada | tailwind.config.ts: theme.spacing solo define 4 valores personalizados | Escala completa de spacing documentada y usable | false |
| A-4 | Alexendros/archivo-510 | a1b2c3d4e5f6789012345678abcdef0123456789 | accessibility-and-states | minor | high | Estado focus-visible ausente en botones primarios | components/Button.tsx: no existe clase ni estilo para `:focus-visible` | Estilo de focus visible consistente con la marca | false |
| A-5 | Alexendros/archivo-510 | a1b2c3d4e5f6789012345678abcdef0123456789 | component-inventory | minor | medium | Componente Card sin variante de estado loading | components/Card.tsx: solo implementa default y hover | Variante loading | false |
| A-6 | Alexendros/archivo-510 | a1b2c3d4e5f6789012345678abcdef0123456789 | consistency-and-alignment | minor | high | Website y código comparten paleta pero difieren en radios | https://archivo510.example.com (radios 6px) vs components/Button.tsx (8px) | Consistencia de border-radius entre código y sitio | false |
| A-7 | Alexendros/archivo-510 | a1b2c3d4e5f6789012345678abcdef0123456789 | accessibility-and-states | minor | medium | Contraste del texto secundario no verificado sistemáticamente | components/ProductCard.tsx: texto `#8a7a6a` sobre fondo `#f5f0e8` | Verificación de contraste WCAG AA | false |

**3. Modo de actuación y objetivos**

- **Modo elegido**: mejora-incremental
- **Framework objetivo**: mantener Tailwind CSS + componentes propios
- **Objetivos recomendados para SDD**:
  - A-1, A-3 → Completar y documentar la escala de color (incluyendo ink/paper/copper) y de spacing como tokens de Tailwind.
  - A-2 → Extraer todos los estilos inline de los componentes de UI a clases utilitarias o variantes.
  - A-4, A-5 → Completar estados focus-visible, disabled y loading en los componentes interactivos prioritarios.
  - A-6 → Unificar los valores de border-radius entre el código y el website desplegado.

**4. handoff**

| repo | commit | fecha | hechos | desconocido | no_objetivos | candidatos_a_spec | restriccion_fija | criterio_de_hecho | modo_recomendado |
| ---- | ------ | ----- | ------ | ----------- | ------------ | ----------------- | ---------------- | ----------------- | ---------------- |
| Alexendros/archivo-510 | a1b2c3d4e5f6789012345678abcdef0123456789 | 2026-11-06 | Tokens parciales en tailwind.config.ts; estilos inline en Button y ProductCard; website usa la misma paleta cálida ink/paper/copper; radios inconsistentes entre código y sitio | Componentes de formularios no leídos; soporte dark mode no verificado; contraste sistemático no medido | implementar componentes; generar código de producción; abrir SDD; modificar repo; rediseñar sin evidencia | pendiente-usuario | Tailwind + componentes propios; paleta cálida (ink/paper/copper) | pendiente-usuario | mejora-incremental |

**5. Plan-markdown**

```markdown
# Plan de actuación — web-design-system-audit

## Metadatos
- repo: Alexendros/archivo-510
- commit: a1b2c3d4e5f6789012345678abcdef0123456789
- fecha: 2026-11-06
- modo: mejora-incremental
- framework_objetivo: mantener Tailwind CSS + componentes propios
- referencias_oficiales:
  - https://tailwindcss.com/docs/theme
  - https://tailwindcss.com/docs/customizing-colors
  - https://tailwindcss.com/docs/customizing-spacing
  - https://tailwindcss.com/docs/hover-focus-and-other-states

## Hallazgos que impulsan este plan
- A-1: Colores de marca hardcodeados en componentes
- A-2: Estilos definidos como objeto style dentro de JSX
- A-3: Escala de spacing incompleta y no documentada
- A-4: Estado focus-visible ausente en botones primarios
- A-5: Componente Card sin variante de estado loading
- A-6: Website y código difieren en valores de border-radius
- A-7: Contraste del texto secundario no verificado sistemáticamente

## Objetivos (trazables)
1. [A-1, A-3] Completar la escala de color (ink/paper/copper) y de spacing como tokens de Tailwind y eliminar valores hardcodeados.
2. [A-2] Extraer todos los estilos inline de componentes de UI a clases utilitarias o variantes.
3. [A-4, A-5] Completar estados focus-visible, disabled y loading en los componentes interactivos prioritarios.
4. [A-6] Unificar los valores de border-radius entre el código fuente y el website desplegado.

## Alcance
- Incluye: tokenización completa, extracción de estilos inline, completar estados de interacción, unificación de radios.
- Excluye: implementación de componentes finales, generación de código de producción, apertura de SDD, modificación del repositorio, cambio de framework, auditoría WCAG completa.

## Criterios de hecho (Definition of Done)
- Existe un tema de Tailwind con la escala completa de color (incluyendo la paleta ink/paper/copper) y de spacing.
- Ningún componente de UI contiene valores hexadecimales o medidas hardcodeadas en atributos `style`.
- Los componentes Button y Card exponen estados focus-visible, disabled y loading de forma visible y consistente.
- Los valores de border-radius usados en el código coinciden con los observados en el website.

## Restricciones fijas
- Mantener Tailwind CSS como sistema de utilidades.
- Conservar la paleta cálida actual (ink / paper / copper).
- No introducir librerías de componentes de terceros.

## Desconocido / fuera de alcance de esta auditoría
- Componentes de formularios no leídos.
- Soporte real de dark mode.
- Medición sistemática de contraste WCAG en todas las combinaciones de color.
- Comportamiento exacto bajo diferentes viewports y densidades de píxel.

## Próximo paso recomendado
- Entregar este plan como input a plan-spec-driven.
```

---

### Ejemplo 2 — Modo `migracion-framework`

**Input**
```
/web-design-system-audit Soluciones-Alexendros/alignux-landing shadcn/ui
```

**Output**

**1. Resumen ejecutivo**

- **Repositorio y commit**: Soluciones-Alexendros/alignux-landing @ f9e8d7c6b5a4938271605f4e3d2c1b0a9876543210
- **Website analizado**: no proporcionado
- **Framework / enfoque detectado**: CSS modules + estilos ad-hoc + uso esporádico de clases Tailwind
- **Modo de actuación recomendado**: `migracion-framework`
- **Justificación breve del modo**: No existen design tokens ni un sistema de componentes reutilizable. Hay mezcla de enfoques (CSS modules + Tailwind suelto + estilos inline) y ausencia total de inventario de UI. El usuario declaró preferencia explícita por shadcn/ui y el stack es React + compatible con Tailwind. La migración es la vía más limpia y alineada con la preferencia declarada.
- **Hallazgos por severidad**: blocker 1 / major 5 / minor 2
- **Bloqueantes de handoff**: A-1

**2. findings**

| id  | repo | commit | layer | severity | confidence | title | evidence | what_is_missing | blocks_handoff |
| --- | ---- | ------ | ----- | -------- | ---------- | ----- | -------- | --------------- | -------------- |
| A-1 | Soluciones-Alexendros/alignux-landing | f9e8d7c6b5a4938271605f4e3d2c1b0a9876543210 | tokens-and-foundations | blocker | high | No existen design tokens ni tema centralizado | tailwind.config.js / tailwind.config.ts ausente; app/globals.css solo contiene resets y tipografía base | Sistema de tokens | true |
| A-2 | Soluciones-Alexendros/alignux-landing | f9e8d7c6b5a4938271605f4e3d2c1b0a9876543210 | implementation-quality | major | high | Estilos inline generalizados en páginas y componentes | app/page.tsx:27 `style={{ marginTop: "48px", color: "#1a1a1a" }}` | Separación de estilo y marcado | false |
| A-3 | Soluciones-Alexendros/alignux-landing | f9e8d7c6b5a4938271605f4e3d2c1b0a9876543210 | component-inventory | major | high | No existen componentes de UI reutilizables | No hay carpeta `components/ui` ni equivalente; cada página redefine botones y tarjetas | Inventario mínimo de componentes | false |
| A-4 | Soluciones-Alexendros/alignux-landing | f9e8d7c6b5a4938271605f4e3d2c1b0a9876543210 | implementation-quality | major | high | Mezcla de CSS modules y clases Tailwind sueltas | styles/Button.module.css existe junto a `className="flex gap-4"` en el mismo árbol de componentes | Enfoque de estilo único y coherente | false |
| A-5 | Soluciones-Alexendros/alignux-landing | f9e8d7c6b5a4938271605f4e3d2c1b0a9876543210 | accessibility-and-states | major | medium | Estados de interacción prácticamente ausentes | No se encontraron estilos ni variantes para disabled, loading o focus-visible en los elementos interactivos leídos | Sistema de estados de interacción | false |
| A-6 | Soluciones-Alexendros/alignux-landing | f9e8d7c6b5a4938271605f4e3d2c1b0a9876543210 | tokens-and-foundations | minor | high | Tipografía base definida solo con valores absolutos | app/globals.css: `font-size: 16px; line-height: 1.5` sin escala | Escala tipográfica tokenizada | false |
| A-7 | Soluciones-Alexendros/alignux-landing | f9e8d7c6b5a4938271605f4e3d2c1b0a9876543210 | consistency-and-alignment | minor | medium | No existe documentación ni guía de estilo en el repositorio | README.md no menciona design system ni convenciones de UI | Guía de estilo o design system documentado | false |

**3. Modo de actuación y objetivos**

- **Modo elegido**: migracion-framework
- **Framework objetivo**: shadcn/ui + Tailwind CSS (preferencia explícita del usuario + ausencia total de sistema actual + stack React compatible)
- **Objetivos recomendados para SDD**:
  - A-1, A-6 → Establecer tokens base (color, tipografía, spacing, radii) como fuente única de verdad mediante el sistema de theming de shadcn/ui + Tailwind.
  - A-3 → Definir el conjunto mínimo de componentes de UI necesarios para la landing (Button, Card, Input, Badge, Navigation).
  - A-2, A-4, A-5 → Migrar estilos inline, CSS modules y estados de interacción al nuevo sistema de componentes y utilidades.

**4. handoff**

| repo | commit | fecha | hechos | desconocido | no_objetivos | candidatos_a_spec | restriccion_fija | criterio_de_hecho | modo_recomendado |
| ---- | ------ | ----- | ------ | ----------- | ------------ | ----------------- | ---------------- | ----------------- | ---------------- |
| Soluciones-Alexendros/alignux-landing | f9e8d7c6b5a4938271605f4e3d2c1b0a9876543210 | 2026-11-06 | Sin tokens; estilos inline generalizados; ausencia de componentes reutilizables; preferencia explícita del usuario por shadcn/ui; stack React | Website no analizado; componentes de navegación y formularios no leídos; requisitos de dark mode e i18n desconocidos | implementar componentes; generar código de producción; abrir SDD; modificar repo; rediseñar sin evidencia | pendiente-usuario | Preferencia shadcn/ui declarada por el usuario; stack compatible con Tailwind + React | pendiente-usuario | migracion-framework |

**5. Plan-markdown**

```markdown
# Plan de actuación — web-design-system-audit

## Metadatos
- repo: Soluciones-Alexendros/alignux-landing
- commit: f9e8d7c6b5a4938271605f4e3d2c1b0a9876543210
- fecha: 2026-11-06
- modo: migracion-framework
- framework_objetivo: shadcn/ui + Tailwind CSS
- referencias_oficiales:
  - https://ui.shadcn.com/docs
  - https://ui.shadcn.com/docs/installation
  - https://ui.shadcn.com/docs/components
  - https://tailwindcss.com/docs/installation
  - https://tailwindcss.com/docs/theme
  - https://www.radix-ui.com/primitives/docs/overview/introduction

## Hallazgos que impulsan este plan
- A-1: No existen design tokens ni tema centralizado
- A-2: Estilos inline generalizados en páginas y componentes
- A-3: No existen componentes de UI reutilizables
- A-4: Mezcla de CSS modules y clases Tailwind sueltas
- A-5: Estados de interacción prácticamente ausentes
- A-6: Tipografía base definida solo con valores absolutos
- A-7: No existe documentación ni guía de estilo en el repositorio

## Objetivos (trazables)
1. [A-1, A-6] Establecer tokens base (color, tipografía, spacing, radii) como fuente única de verdad.
2. [A-3] Definir el conjunto mínimo de componentes de UI necesarios para la landing.
3. [A-2, A-4, A-5] Migrar estilos inline, CSS modules y estados de interacción al nuevo sistema de componentes y utilidades.

## Alcance
- Incluye: definición de tokens, selección del conjunto mínimo de componentes, estrategia de migración de estilos y estados.
- Excluye: implementación de componentes finales, generación de código de producción, apertura de SDD, modificación del repositorio.

## Criterios de hecho (Definition of Done)
- Existe un sistema de tokens accesible desde Tailwind y desde los componentes de shadcn/ui.
- Se ha definido por escrito el inventario mínimo de componentes (Button, Card, Input, Badge, Navigation) con sus variantes prioritarias.
- Ningún estilo crítico de la landing permanece como valor hardcodeado en atributos `style` o en CSS modules sueltos.
- Los componentes prioritarios exponen al menos los estados default, hover, focus-visible, disabled y loading.

## Restricciones fijas
- Framework objetivo: shadcn/ui + Tailwind CSS (preferencia explícita del usuario).
- Stack React existente debe respetarse.
- No introducir otras librerías de componentes.

## Desconocido / fuera de alcance de esta auditoría
- Website en producción no analizado.
- Componentes de navegación y formularios no leídos.
- Requisitos exactos de dark mode o de internacionalización.
- Contenido y estructura final de todas las secciones de la landing.

## Próximo paso recomendado
- Entregar este plan como input a plan-spec-driven.
```

---

### Ejemplo 3 — Modo `creacion-design-system`

**Input**
```
/web-design-system-audit Alexendros/vapelog
```

**Output**

**1. Resumen ejecutivo**

- **Repositorio y commit**: Alexendros/vapelog @ 7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d
- **Website analizado**: no proporcionado
- **Framework / enfoque detectado**: Proyecto muy temprano. Solo existe un `globals.css` mínimo y páginas casi sin estilo. No hay Tailwind configurado ni componentes de UI.
- **Modo de actuación recomendado**: `creacion-design-system`
- **Justificación breve del modo**: El repositorio no contiene tokens, componentes reutilizables ni guía de estilo. Es un proyecto en fase inicial con UI mínima. Crear el design system desde cero es la opción más limpia y evita deuda técnica temprana.
- **Hallazgos por severidad**: blocker 2 / major 3 / minor 1
- **Bloqueantes de handoff**: A-1, A-2

**2. findings**

| id  | repo | commit | layer | severity | confidence | title | evidence | what_is_missing | blocks_handoff |
| --- | ---- | ------ | ----- | -------- | ---------- | ----- | -------- | --------------- | -------------- |
| A-1 | Alexendros/vapelog | 7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d | tokens-and-foundations | blocker | high | No existe ningún sistema de tokens ni tema | No hay tailwind.config.*, theme.*, tokens.* ni variables CSS de diseño | Sistema de tokens fundacionales | true |
| A-2 | Alexendros/vapelog | 7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d | component-inventory | blocker | high | No existen componentes de UI | Carpeta components/ ausente o vacía de piezas de interfaz | Inventario mínimo de componentes | true |
| A-3 | Alexendros/vapelog | 7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d | implementation-quality | major | high | Estilos mínimos y no estructurados | app/globals.css contiene solo reset y una regla de body | Separación clara entre reset, tokens y componentes | false |
| A-4 | Alexendros/vapelog | 7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d | tokens-and-foundations | major | high | Tipografía y color sin escala | globals.css define color y font-size con valores absolutos únicos | Escala tipográfica y de color | false |
| A-5 | Alexendros/vapelog | 7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d | accessibility-and-states | major | medium | No hay estados de interacción definidos | No existen estilos ni variantes para hover, focus, disabled o loading | Sistema de estados | false |
| A-6 | Alexendros/vapelog | 7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d | consistency-and-alignment | minor | medium | No existe documentación de diseño | README no menciona convenciones visuales ni de componentes | Guía de estilo inicial | false |

**3. Modo de actuación y objetivos**

- **Modo elegido**: creacion-design-system
- **Framework objetivo**: shadcn/ui + Tailwind CSS (mejor equilibrio entre control, accesibilidad, velocidad de desarrollo y ecosistema React para un producto nuevo)
- **Objetivos recomendados para SDD**:
  - A-1, A-4 → Definir tokens fundacionales (color, tipografía, spacing, radii, shadows) y la estructura de carpetas del design system.
  - A-2, A-5 → Seleccionar y documentar el conjunto inicial de componentes (Button, Input, Card, Badge, Toast) con sus estados básicos.
  - A-3, A-6 → Establecer la convención de organización de estilos y una guía de estilo mínima.

**4. handoff**

| repo | commit | fecha | hechos | desconocido | no_objetivos | candidatos_a_spec | restriccion_fija | criterio_de_hecho | modo_recomendado |
| ---- | ------ | ----- | ------ | ----------- | ------------ | ----------------- | ---------------- | ----------------- | ---------------- |
| Alexendros/vapelog | 7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d | 2026-11-06 | Proyecto muy temprano; sin tokens; sin componentes de UI; estilos mínimos no estructurados | Website no existe o no proporcionado; requisitos de marca visual aún no fijados; stack exacto de routing y estado no verificado en profundidad | implementar componentes; generar código de producción; abrir SDD; modificar repo; rediseñar sin evidencia | pendiente-usuario | Proyecto nuevo; se recomienda shadcn/ui + Tailwind como punto de partida | pendiente-usuario | creacion-design-system |

**5. Plan-markdown**

```markdown
# Plan de actuación — web-design-system-audit

## Metadatos
- repo: Alexendros/vapelog
- commit: 7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d
- fecha: 2026-11-06
- modo: creacion-design-system
- framework_objetivo: shadcn/ui + Tailwind CSS
- referencias_oficiales:
  - https://ui.shadcn.com/docs
  - https://ui.shadcn.com/docs/installation
  - https://ui.shadcn.com/docs/components
  - https://tailwindcss.com/docs/installation
  - https://tailwindcss.com/docs/theme
  - https://www.radix-ui.com/primitives/docs/overview/introduction

## Hallazgos que impulsan este plan
- A-1: No existe ningún sistema de tokens ni tema
- A-2: No existen componentes de UI
- A-3: Estilos mínimos y no estructurados
- A-4: Tipografía y color sin escala
- A-5: No hay estados de interacción definidos
- A-6: No existe documentación de diseño

## Objetivos (trazables)
1. [A-1, A-4] Definir tokens fundacionales (color, tipografía, spacing, radii, shadows) y la estructura de carpetas del design system.
2. [A-2, A-5] Seleccionar y documentar el conjunto inicial de componentes (Button, Input, Card, Badge, Toast) con sus estados básicos.
3. [A-3, A-6] Establecer la convención de organización de estilos y una guía de estilo mínima.

## Alcance
- Incluye: definición de tokens, estructura de carpetas, inventario inicial de componentes, convenciones de estilo y guía mínima.
- Excluye: implementación de componentes finales, generación de código de producción, apertura de SDD, modificación del repositorio, definición de marca visual definitiva.

## Criterios de hecho (Definition of Done)
- Existe un sistema de tokens documentado y accesible desde Tailwind.
- Se ha definido por escrito el inventario inicial de componentes con variantes y estados prioritarios.
- Existe una estructura de carpetas clara para el design system y una guía de estilo mínima en el repositorio (o en el artefacto de SDD).

## Restricciones fijas
- Framework objetivo recomendado: shadcn/ui + Tailwind CSS.
- El design system debe ser usable desde un proyecto React.
- No introducir otras librerías de componentes en esta fase.

## Desconocido / fuera de alcance de esta auditoría
- Website aún no disponible.
- Requisitos exactos de marca (colores definitivos, tipografías, tono visual).
- Stack completo de routing, estado y data-fetching.
- Necesidades de internacionalización o de temas múltiples.

## Próximo paso recomendado
- Entregar este plan como input a plan-spec-driven.
```

---

### Ejemplo 4 — Modo `correcciones`

**Input**
```
/web-design-system-audit Soluciones-Alexendros/clienteafirma-ui https://clienteafirma.example.com daisyui
```

**Output**

**1. Resumen ejecutivo**

- **Repositorio y commit**: Soluciones-Alexendros/clienteafirma-ui @ 3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f
- **Website analizado**: https://clienteafirma.example.com
- **Framework / enfoque detectado**: DaisyUI + Tailwind CSS ya configurado y en uso
- **Modo de actuación recomendado**: `correcciones`
- **Justificación breve del modo**: El sistema de diseño está presente, es coherente en su mayor parte y está alineado con el website. Los hallazgos son localizados (un problema de contraste, un estilo inline residual y un estado disabled incompleto). No justifica migración ni creación desde cero.
- **Hallazgos por severidad**: blocker 0 / major 1 / minor 3
- **Bloqueantes de handoff**: ninguno

**2. findings**

| id  | repo | commit | layer | severity | confidence | title | evidence | what_is_missing | blocks_handoff |
| --- | ---- | ------ | ----- | -------- | ---------- | ----- | -------- | --------------- | -------------- |
| A-1 | Soluciones-Alexendros/clienteafirma-ui | 3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f | accessibility-and-states | major | high | Badge de estado de error con contraste insuficiente | components/StatusBadge.tsx:18 clase `badge-error` + texto claro sobre fondo rojo claro; https://clienteafirma.example.com muestra el mismo problema | Cumplimiento de contraste WCAG AA | false |
| A-2 | Soluciones-Alexendros/clienteafirma-ui | 3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f | implementation-quality | minor | high | Un estilo inline residual en componente de alerta | components/Alert.tsx:31 `style={{ marginBottom: "1rem" }}` | Uso exclusivo de clases utilitarias o de DaisyUI | false |
| A-3 | Soluciones-Alexendros/clienteafirma-ui | 3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f | accessibility-and-states | minor | high | Estado disabled del Button incompleto visualmente | components/Button.tsx: variante disabled solo reduce opacity, sin cambio de cursor ni de color de borde | Estado disabled completo y consistente | false |
| A-4 | Soluciones-Alexendros/clienteafirma-ui | 3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f | consistency-and-alignment | minor | medium | Pequeña diferencia de spacing entre código y website en el header | https://clienteafirma.example.com header padding 20px vs código 24px | Consistencia de spacing en header | false |

**3. Modo de actuación y objetivos**

- **Modo elegido**: correcciones
- **Framework objetivo**: mantener DaisyUI + Tailwind CSS
- **Objetivos recomendados para SDD**:
  - A-1 → Corregir el contraste del badge de estado de error hasta cumplir WCAG AA.
  - A-2 → Eliminar el estilo inline residual del componente Alert.
  - A-3 → Completar el estado disabled del componente Button (cursor, color y borde).
  - A-4 → Unificar el spacing del header entre código y website.

**4. handoff**

| repo | commit | fecha | hechos | desconocido | no_objetivos | candidatos_a_spec | restriccion_fija | criterio_de_hecho | modo_recomendado |
| ---- | ------ | ----- | ------ | ----------- | ------------ | ----------------- | ---------------- | ----------------- | ---------------- |
| Soluciones-Alexendros/clienteafirma-ui | 3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f | 2026-11-06 | DaisyUI + Tailwind configurados y en uso; sistema mayoritariamente coherente; hallazgos localizados de contraste, un inline residual y estado disabled incompleto | Otros componentes de formulario no revisados en profundidad; comportamiento en temas oscuros no verificado | implementar componentes; generar código de producción; abrir SDD; modificar repo; rediseñar sin evidencia | pendiente-usuario | Mantener DaisyUI + Tailwind; no cambiar de framework | pendiente-usuario | correcciones |

**5. Plan-markdown**

```markdown
# Plan de actuación — web-design-system-audit

## Metadatos
- repo: Soluciones-Alexendros/clienteafirma-ui
- commit: 3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f
- fecha: 2026-11-06
- modo: correcciones
- framework_objetivo: mantener DaisyUI + Tailwind CSS
- referencias_oficiales:
  - https://daisyui.com/docs/install/
  - https://daisyui.com/components/
  - https://tailwindcss.com/docs/installation
  - https://tailwindcss.com/docs/hover-focus-and-other-states
  - https://www.w3.org/WAI/WCAG21/Understanding/contrast-minimum.html

## Hallazgos que impulsan este plan
- A-1: Badge de estado de error con contraste insuficiente
- A-2: Un estilo inline residual en componente de alerta
- A-3: Estado disabled del Button incompleto visualmente
- A-4: Pequeña diferencia de spacing entre código y website en el header

## Objetivos (trazables)
1. [A-1] Corregir el contraste del badge de estado de error hasta cumplir WCAG AA.
2. [A-2] Eliminar el estilo inline residual del componente Alert.
3. [A-3] Completar el estado disabled del componente Button (cursor, color y borde).
4. [A-4] Unificar el spacing del header entre código y website.

## Alcance
- Incluye: corrección de contraste, eliminación de estilo inline residual, completado del estado disabled y unificación de spacing del header.
- Excluye: implementación de nuevos componentes, generación de código de producción, apertura de SDD, modificación del repositorio, cambio de framework, auditoría de accesibilidad completa.

## Criterios de hecho (Definition of Done)
- El badge de error cumple el ratio de contraste mínimo WCAG AA (4.5:1 para texto normal).
- El componente Alert no contiene atributos `style` con valores de presentación.
- El estado disabled del Button modifica de forma visible cursor, color de fondo/borde y opacidad de forma consistente.
- El padding/spacing del header en el código coincide con el observado en el website.

## Restricciones fijas
- Mantener DaisyUI + Tailwind CSS.
- No cambiar de framework ni introducir nuevas librerías de componentes.
- Las correcciones deben ser compatibles con el tema actual de DaisyUI.

## Desconocido / fuera de alcance de esta auditoría
- Otros componentes de formulario no revisados en profundidad.
- Comportamiento completo en tema oscuro.
- Posibles problemas de contraste en otras combinaciones de color no muestreadas.

## Próximo paso recomendado
- Entregar este plan como input a plan-spec-driven.
```
