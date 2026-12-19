# Plantillas
Una sección por archivo. No mezcles archivos.
## brief.md
Objetivo. Actor y no-actores. Problema. Dentro y fuera. Restricciones fijas. Criterio de hecho. Stack fijado, rechazado o abierto. UNKNOWN no críticos.
## research.md
Mínimo 3 fuentes. Cada una: título, URL, fecha de consulta, qué afirma, qué se descarta. Si no hay búsqueda: una línea NO VERIFICADO y cero recomendaciones de stack.
## options.md
Opciones A, B y C. Tabla: encaje, complejidad, riesgo, mantenimiento, sacrificio. Recomendación y por qué pierden las otras. Sin diseño detallado.
## spec.md
Solo qué y por qué. Sin stack salvo restricción fija.
Contexto y objetivo. Actores. Historias en forma como / quiero / para. Reglas. Criterios: Dado / Cuando / Entonces / No hace / Verificación. Calidad como escenario: estímulo, respuesta, medida. Interfaces externas. Datos que entran y salen, sin modelo físico. Supuestos. Fuera de alcance. Trazabilidad: cada criterio apunta a una historia.
## design.md
Contexto C4: personas y sistemas externos. Contenedores que existen. Componentes solo de lo no obvio. Datos, contratos, errores, seguridad, observabilidad, pruebas, migración. Una decisión MADR por bloque: problema, fuerzas, opciones, resultado, consecuencias, confirmación. Riesgos abiertos.
## tasks.md
Cada tarea: id, depende de, archivo o área, hecho comprobable, no incluye. Prohibido implementar el feature, hacer el backend y equivalentes.
## decisions.md
Append-only. Fecha, fase, señal literal, decisión, archivo cambiado.
