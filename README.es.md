# Kindle Manager

[English](README.md) · Español

Aplicación de escritorio para Windows 11 de 64 bits y Linux. Gestiona un Kindle con KOReader por USB o por wifi. La captura en vivo está preparada para el Kindle Basic de 8.ª generación, incluido el código de serie `0K9`.

## Instalar Kindle Manager

[Kindle Manager 0.5.0](https://github.com/kindle-kapps/kindle-manager/releases/tag/v0.5.0) · [Sumas de verificación SHA-256](https://github.com/kindle-kapps/kindle-manager/releases/download/v0.5.0/SHA256SUMS.txt)

Elige una descarga para tu PC de 64 bits. En Linux, ejecuta los comandos desde la carpeta donde guardaste el archivo.

### Windows 11 (x64)

Descarga [Kindle-Manager-0.5.0.exe](https://github.com/kindle-kapps/kindle-manager/releases/download/v0.5.0/Kindle-Manager-0.5.0.exe) y ábrelo con doble clic. La aplicación es portátil y usa WebView2. SmartScreen puede mostrar un aviso porque el ejecutable no está firmado. Puedes comparar el resultado de `Get-FileHash .\Kindle-Manager-0.5.0.exe` en PowerShell con la suma de verificación anterior. Para abrir archivos CBR, instala UnRAR o WinRAR.

### Linux (x86-64)

**Debian o Ubuntu** · Descarga el [paquete Debian](https://github.com/kindle-kapps/kindle-manager/releases/download/v0.5.0/Kindle-Manager-0.5.0-amd64.deb), ejecuta el siguiente comando y abre **Kindle Manager** desde el menú de aplicaciones.

```bash
sudo apt install ./Kindle-Manager-0.5.0-amd64.deb
```

**AppImage** · Descarga la [AppImage](https://github.com/kindle-kapps/kindle-manager/releases/download/v0.5.0/Kindle-Manager-0.5.0-x86_64.AppImage). Instala FUSE 2, curl, util-linux y el cliente de OpenSSH con el gestor de paquetes de tu distribución. Después ejecuta estos comandos.

```bash
chmod +x Kindle-Manager-0.5.0-x86_64.AppImage
./Kindle-Manager-0.5.0-x86_64.AppImage
```

Para abrir archivos CBR, instala unrar, unrar-free, 7zip con soporte RAR o bsdtar. Para K-Remote, usa xdotool en X11 o wtype en Wayland. Si el compositor bloquea los teclados virtuales, usa una sesión X11. Compartir pantalla depende de WebKit y de los permisos del escritorio.

### Conectar el Kindle

Para explorar la aplicación sin conectar el lector, elige **Simulador** en la barra lateral.

1. Selecciona **Dispositivo** y abre el **Asistente de conexión**.
2. Sal de KOReader desde su menú y conecta el Kindle con un cable USB de datos. En Linux, monta el volumen **Kindle** con el gestor de archivos o pulsa **Montar Kindle** en la aplicación (requiere udisks2).
3. Para usar la wifi, pulsa **Instalar clave por USB**. La aplicación usa o crea la clave `~/.ssh/kindle_ed25519` y copia solo la parte pública al Kindle.
4. Expulsa el Kindle, desconecta el cable y abre KOReader. Activa **Ajustes → Red → SSH server**. Conecta ambos dispositivos a la misma red wifi y pulsa **Probar conexión**.

Si la aplicación no encuentra el Kindle, abre **Introducir IP si falla la búsqueda automática** en el **Asistente de conexión**, escribe la IP del Kindle y vuelve a pulsar **Probar conexión**.

La aplicación recuerda la IP y comprueba la identidad SSH del Kindle en conexiones posteriores. Si esperas un cambio de identidad tras reinstalar KOReader, vuelve a conectar el Kindle por USB. Marca **Volver a vincular si cambió la identidad SSH del Kindle** antes de pulsar **Instalar clave por USB**.

Elige **English** o **Español** en la barra lateral.

Puedes descargar el lanzador, las 27 aplicaciones o los scripts independientes de PC desde [KApps 2.2.0](https://github.com/kindle-kapps/koreader-apps/releases/tag/v2.2.0).

## Probar cada fase

| Fase | Qué puedes probar |
| --- | --- |
| 1 · Dispositivo | Abre **Mi Kindle** en el simulador, cambia el nombre y muestra u oculta la serie. Para hardware, conecta el USB con KOReader cerrado o activa SSH y pulsa **Buscar mi Kindle**. El panel consulta el estado cada diez segundos. |
| 2 · Pantalla | En **Pantalla en vivo**, ajusta la escala, pausa, reanuda y guarda un PNG. La captura del 0K9 usa escala de grises, 600 × 800 píxeles y 608 bytes por fila. Solicita una captura cada 550 ms si el Kindle y la red responden a tiempo. |
| 3 · Biblioteca | Abre la estantería y entra en una sección desde la vista previa de su carpeta. Pulsa una portada para ver su ficha, mover el libro o renombrarlo. Añade un archivo o arrástralo desde el gestor de archivos. **Limpieza** agrupa los archivos auxiliares de macOS e informes de Amazon. |
| 4 · Manga | Selecciona un CBZ o una carpeta de imágenes, activa la división de páginas dobles y pulsa **Vista previa**. Guarda un CBZ en el PC o conviértelo y envíalo a la biblioteca. La cola procesa varios tomos en paralelo. |
| 5 · Ajustes | En **Ajustes de KOReader**, modifica una opción de lectura, revisa el resumen y guarda. Abre **Copias** para restaurar los valores anteriores. En el Kindle real, guardar ajustes reinicia KOReader. Reactiva su servidor SSH si queda apagado al abrir de nuevo. |
| 6 · Herramientas | En el simulador, crea y restaura un ZIP, exporta los subrayados de muestra y abre los gráficos de lectura. Para restaurar un ZIP en el Kindle real, cierra KOReader y usa USB. Para cambiar el bloqueo de Amazon, el Kindle debe estar conectado por SSH. |
| 7 · Simulador | Abre la aplicación y recorre las secciones con **Simulador** activo. |

El simulador guarda sus propios datos en el perfil local de la aplicación. Incluye una lectura con notas, ajustes Lua, archivos de ejemplo, estadísticas y un framebuffer de muestra. Las acciones realizadas en el simulador operan sobre esos datos.

## Hardware y formatos

- **USB.** La aplicación identifica el volumen FAT32 Kindle asociado al dispositivo USB de Amazon. Con KOReader abierto, sal de la aplicación y reconecta el cable para que aparezca el volumen.
- **Wifi.** Se usa SSH como `root` en el puerto 2222 con autenticación por clave. La búsqueda prueba la IP guardada y, cuando se solicita una búsqueda, busca ese puerto en la red privada /24 del PC. El cliente abre canales SSH para leer o transferir archivos sin depender de un servidor SFTP.
- **Biblioteca.** Cada carpeta se presenta como una sección de la estantería con una vista previa de hasta cuatro elementos. La búsqueda filtra la sección actual. Las portadas pueden venir de KOReader, de la primera página válida de un CBZ o de la portada incluida en un EPUB o MOBI/AZW3 sin DRM. Los libros sin imagen tienen una cubierta con su título. Los archivos KFX y AZW de la tienda aparecen protegidos. [Metadatos de portada en EPUB](https://kb.daisy.org/publishing/docs/epub/cover), [metadatos MOBI](https://github.com/kovidgoyal/calibre/blob/master/format_docs/pdb/mobi.txt).
- **Manga.** Los MOBI deben proceder de KCC y estar sin protección. Las páginas se ordenan de forma natural, se ajustan a 600 × 800 sin deformar y se guardan como JPEG de calidad 88 dentro de un CBZ sin compresión. Las dobles se dividen de derecha a izquierda. El envío crea también los ajustes del tomo en su carpeta `.sdr`.
- **Copias.** Un ZIP incluye los ajustes de KOReader, estadísticas, parches y datos de lectura de la biblioteca. Las credenciales y los archivos protegidos quedan fuera. El ZIP registra los archivos guardados en el Kindle. Cierra KOReader y usa USB si necesitas copiar los últimos cambios que aún estaban en memoria.
- **Bloqueo de Amazon.** Al quitar un bloqueo existente, la app guarda el bloque para poder volver a activarlo. Si se retiró por otro medio y la app nunca pudo guardarlo, se necesita recuperar la lista original desde el Kindle antes de reactivarla.

## Arquitectura

`src/` contiene la interfaz React y TypeScript. `src-tauri/src/` contiene las operaciones asíncronas en Rust.

- `device.rs` define `DeviceTransport`, la sesión SSH con russh y el acceso a un volumen local para USB y el simulador.
- `status.rs`, `screen.rs` y `library.rs` gestionan el panel, el framebuffer y los archivos.
- `manga.rs` extrae y prepara las páginas. `jobs.rs` coordina los trabajos en segundo plano, su progreso y la cancelación en los puntos seguros.
- `settings.rs` aplica los cambios con KOReader cerrado. En el dispositivo se usa LuaJIT y el serializador de KOReader para conservar las demás opciones. Se valida el archivo temporal antes de sustituir el original. Tras enviar la operación al Kindle, el script termina en el dispositivo aunque se interrumpa la conexión SSH.
- `tools.rs` gestiona copias, estadísticas y notas. La escritura de `/etc/hosts` pasa por una función que guarda una copia, verifica el resultado e intenta desmontar el modo de escritura en todas las salidas del script. La aplicación nunca ofrece actualizar el firmware ni restablecer el Kindle.

Las [notas de diseño](docs/design/) están en español.

### Añadir modelos

Amplía los códigos de `Model::from_serial` en [device.rs](src-tauri/src/device.rs). Para las series recientes, usa el código de tres caracteres que empieza en el índice 3. Comprueba `G000K9…` con el código `0K9` como referencia. Las series que empiezan por `B` o `9` usan un código anterior de dos caracteres. Si añades captura para otro modelo, verifica por separado la resolución, profundidad de color y stride antes de habilitarla. [Códigos de KOReader](https://github.com/koreader/koreader/blob/master/frontend/device/kindle/device.lua), [tabla de KindleTool](https://github.com/NiLuJe/KindleTool/blob/master/KindleTool/kindle_tool.h).

### Tienda de apps para KOReader

En **K-Apps → Conexión con PC** puedes iniciar K-Dashboard para enviar estadísticas mediante el SSH ya emparejado. Para compartir pantalla, elige una ventana en Manager y abre **K-Dashboard → Pantalla del PC** en el Kindle. Toca la imagen para salir del visor. Pulsa **Detener** en el PC para dejar de compartir. Se refleja la imagen cada 3–60 segundos a 600 × 800 en 16 tonos de gris. El escritorio del PC conserva su tamaño. Si se pierde la conexión puede quedar el último fotograma en `koreader/settings/kapps-screen.png`.

K-Remote arranca en modo de prueba. Detén el mando y desmarca la prueba para enviar los atajos predefinidos a la ventana activa. K-Clipboard intercambia hasta 32 KiB de texto. Pulsa **Hacia PC** en el lector antes de recibir. Puedes borrar los archivos de intercambio desde el Kindle. Un punto en la barra lateral indica que hay servicios activos. Puedes cambiar de sección mientras funcionan.

El **Catálogo de apps** instala las apps incluidas por USB o SSH. **Buscar en GitHub** descarga el catálogo público de [koreader-apps](https://github.com/kindle-kapps/koreader-apps) para la sesión y conserva las versiones locales más recientes. Revisa la ficha antes de instalar. Al desinstalar, el plugin pasa a `koreader/km-removed`. Reinicia KOReader desde su menú tras instalar, actualizar o quitar apps. En **Lanzador** puedes enviar el idioma, las columnas, el orden y la visibilidad de las versiones. Cierra y vuelve a abrir K-Apps para aplicar los ajustes.

Para regenerar el catálogo incluido, prepara los plugins y el índice con Git y ejecuta `python scripts/catalog.py RUTA_A_KAPPS`. El archivo resultante es `src-tauri/resources/catalog.zip`.

### Compilar y ejecutar las pruebas

Instala Node.js y Rust. En Windows, usa MSVC y las herramientas de compilación de C++ de Visual Studio. En Linux, instala los paquetes de desarrollo de Ubuntu que figuran en el [flujo de CI](.github/workflows/ci.yml). Ejecuta estos comandos desde la carpeta del proyecto.

```powershell
npm ci
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri dev
npm run tauri build -- --no-bundle
```

En Windows, el ejecutable se encuentra en `src-tauri/target/release/kindle-manager.exe`. Para generar los paquetes de Linux, ejecuta `npx tauri build` en Linux y abre `src-tauri/target/release/bundle/`.

### Verificación en Windows

Se comprobó la detección por wifi del Kindle Basic 0K9 y la captura en vivo de 600 × 800 en la aplicación de Windows. Las pruebas automatizadas cubren modelos, framebuffer, manga, Lua y los flujos de copia, restauración, notas y estadísticas del simulador. Queda por medir la frecuencia de captura por wifi y comprobar en hardware la instalación de la clave por USB, la reapertura de KOReader al editar ajustes y los cambios de sistema. El control remoto táctil opcional queda fuera de esta versión.

## Seguridad

La clave `kindle_ed25519` que crea la app **no tiene contraseña** y da acceso `root` al Kindle por wifi. Guárdala solo en tu PC y apaga el servidor SSH de KOReader cuando no lo uses.

## Licencia

[MIT](LICENSE).
