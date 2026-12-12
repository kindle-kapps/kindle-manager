# Auditoría visual — 2026-12-12

Basada en capturas del modo navegador (simulador, 1366×820) y en `src/style.css`. No se revisó la app empaquetada ni el móvil (es app de escritorio).

## Patrones genéricos observados
1. **Plantilla de dashboard oscuro**: barra lateral + título gigante + subtítulo "Consulta…" + botón primario lima arriba a la derecha, igual en las 6 pantallas (`App.tsx`, `.page-title`). Nada dice "lector de tinta electrónica".
2. **Tarjetas iguales para todo**: misma `--radius: 16px`, mismo borde, misma superficie (`.card`); estado, sistema y lectura pesan lo mismo.
3. **Decoración sin función** en la ilustración del dispositivo: gradiente radial, anillos "orbitales", trama diagonal y dispositivo girado −8° (`.artwork`, `.orbital`).
4. **Stat tiles 2×2 con barra de progreso** (`.health-grid`): patrón por defecto de panel SaaS.
5. **Sin tokens**: 129 colores literales, 14 radios, 13 tamaños de letra (inventario). Variantes casi idénticas (`#475640`/`#465640`).
6. **Migas redundantes**: "Dispositivo › Mi Kindle" repite el título.
7. **Pantalla en vivo**: la función más propia de la app es un recuadro vacío genérico dentro de una tarjeta.

## Qué conservar
- Copys en español, concretos y correctos.
- Estructura de secciones (Mi Kindle, Pantalla, Biblioteca, Manga, Ajustes, Herramientas).
- Iconos Lucide (ya instalados).
- Foco visible y `accent-color` en controles.
