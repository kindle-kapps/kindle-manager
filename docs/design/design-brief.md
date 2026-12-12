# Brief — Kindle Manager

**Qué es:** app de escritorio open source (Tauri, Windows) para gestionar un Kindle con jailbreak y KOReader por USB o SSH.
**Para quién:** lectores con Kindle liberado; saben lo justo de técnica, quieren ver su lector y llevarle libros y manga sin terminal.
**Tarea dominante:** comprobar que el Kindle está conectado y sano, y pasarle libros/manga. Secundaria: ver la pantalla en vivo y tocar ajustes de KOReader.

## Huellas verificables
1. Framebuffer de **600 × 800 en escala de grises de 8 bits** (stride 608) mostrado en vivo (`Screen.tsx`, README fase 2).
2. **Refresco completo / ghosting** de la tinta electrónica: botón "Refresco completo" en Pantalla en vivo.
3. **Portadas y carpetas `.sdr`**: la biblioteca se presenta como estantería (`LibraryShelves.tsx`).
4. **Manga CBZ de derecha a izquierda**, páginas dobles divididas (`Manga.tsx`).
5. **Claves reales de KOReader** (`settings.reader.lua`), firmware 5.16.2.1.1, código de modelo 0K9, bloqueo de Amazon por `/etc/hosts`.

## Restricciones
- Español. Escritorio ≥ 1024 px. Sin fuentes externas en tiempo de ejecución (solo sistema o empaquetadas OFL). Lucide ya disponible. WCAG 2.2 AA.
- No tocar backend ni lógica.

## Tensión
Mostrar el estado técnico de un dispositivo rooteado (SSH, firmware, bloqueos) sin que parezca un panel de servidor, porque el objeto es un lector de libros de tinta.

## Supuestos
- No hay marca ni logo aprobados.
- El modo oscuro actual no es requisito (el usuario lee en oscuro en el Kindle, pero no lo pidió para la app).
