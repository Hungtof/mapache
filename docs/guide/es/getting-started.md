# Cómo empezar

[English](../getting-started.md) · Español

Mapache está en beta: ya funciona bien para mapear en el día a día, pero
todavía tiene detalles por pulir. Si algo falla, cuéntamelo en un
[issue](https://github.com/oxcar/mapache/issues).

> [!NOTE]
> Al empezar, Mapache se conecta al **servidor de desarrollo de OSM** —un
> entorno de pruebas con datos de ejemplo—, así que nada de lo que hagas
> llega a openstreetmap.org. Tiene sus propias cuentas: para subir
> cambios ahí, crea una en
> [master.apis.dev.openstreetmap.org](https://master.apis.dev.openstreetmap.org/user/new)
> (tu cuenta de openstreetmap.org no sirve ahí). Cuando quieras trabajar con datos reales,
> añade tu cuenta de openstreetmap.org en **Ajustes → Servicios** y
> selecciónala.

## Descarga

Descarga Mapache desde su [sitio web](https://oxcar.github.io/mapache/?lang=es)
según tu sistema y procesador: macOS (Apple silicon o Intel), Windows o
Linux (`x86_64`, o `arm64` si tu procesador es ARM). Cada descarga
incluye las licencias de los componentes que usa Mapache
(`THIRD-PARTY-LICENSES.txt`; dentro de la app, en **Ayuda → Licencias de
terceros**, o **Mapache → Licencias de terceros** en macOS).

- **macOS**: descomprime `Mapache-macos-arm64.zip` (Apple silicon) o
  `Mapache-macos-x86_64.zip` (Intel) y mueve Mapache a la carpeta
  Aplicaciones. La primera vez, macOS puede bloquearlo: ve a **Ajustes
  del Sistema → Privacidad y seguridad** y haz clic en **Abrir
  igualmente** (en versiones anteriores, haz clic derecho sobre la app →
  **Abrir**).
- **Windows**: descomprime `mapache-windows-x86_64.zip` (o `-arm64` si tu
  equipo es ARM) y ejecuta `mapache.exe`. Si Windows SmartScreen lo
  detiene, haz clic en **Más información → Ejecutar de todas formas**.
- **Linux**: descomprime `mapache-linux-x86_64.tar.gz` (o `-arm64` si tu
  equipo es ARM) y ejecuta `mapache`. Necesita glibc 2.35 o posterior
  (Ubuntu 22.04, Debian 12 o más reciente). En un sistema más antiguo,
  [compílalo desde el código fuente (en inglés)](../../building.md).

## Primeros pasos

### La ventana de inicio

![La ventana de inicio: versión, aviso del servidor de desarrollo, archivos y descargas recientes y un consejo](images/start.jpg)

Al abrir Mapache, la **ventana de inicio** te ayuda a retomar el trabajo:

- **Ediciones sin guardar**: si una sesión se cerró de forma inesperada,
  puedes recuperar o descartar sus cambios sin guardar.
- **Seguir donde lo dejaste**: vuelve a abrir tus archivos y descarga de
  nuevo las mismas zonas con datos frescos, restaurando las imágenes de
  fondo. El mapa siempre se abre donde lo dejaste, haya trabajo que
  retomar o no.
- **Archivos, sesiones y descargas recientes**: abre archivos locales,
  sesiones guardadas (archivos `.mapache` que reúnen todas las capas,
  ediciones, imágenes y vista en un solo archivo) o vuelve a descargar
  una zona reciente con un clic. Cada servidor guarda su propio
  historial. Mientras las listas siguen vacías, **Abrir…** y **Descargar
  área…** te ayudan a empezar.
- **Novedades y consejos**: la primera vez que abres una versión nueva te
  muestra los cambios, incluye un consejo breve y te avisa si tus subidas
  apuntan al servidor de desarrollo (o a otro mapa).

La ventana de inicio se cierra en cuanto empiezas a trabajar. Puedes
volver a abrirla en **Ayuda → Ventana de inicio**, o desactivarla al
arrancar en **Ajustes → General → Al iniciar** (o con su propia casilla).
Si hay ediciones sin guardar para recuperar, Mapache te las ofrecerá
igualmente.

### Comprobación de actualizaciones

Mapache puede avisarte cuando salga una versión nueva. Viene desactivado
por defecto; actívalo en **Ajustes → General → Ayuda y actualizaciones** o con
**Avisarme de versiones nuevas** arriba en la ventana de inicio. Cuando
está activo, consulta GitHub al abrirse (y de nuevo 6 horas después si
vuelves a abrir la ventana de inicio desde el menú Ayuda) enviando solo
su número de versión, y muestra un enlace junto a tu versión cuando hay
una actualización.

### Tu primera edición

1. **Abre o descarga datos**: usa **Archivo → Abrir** (`Ctrl+O` / `⌘O`)
   para abrir archivos `.osm`, `.osm.bz2` o `.osm.pbf`, o pulsa **D**
   (**Descargar área…**), arrastra un rectángulo sobre el mapa y pulsa
   `Intro`.
2. **Edita**: selecciona, dibuja y etiqueta objetos ([Edición](editing.md),
   [Preajustes y etiquetas](presets-and-tags.md)).
3. **Revisa y sube tus cambios**: añade tu cuenta e inicia sesión en
   **Ajustes → Servicios**, luego revisa lo que cambiaste y súbelo
   ([Comprobar y subir](checking-and-uploading.md)).

## Si vienes de JOSM o iD

Mapache te permite conservar costumbres y recursos de ambos editores:

- **Si vienes de JOSM:**
  - **Atajos de teclado**: activa **Ajustes → Teclado y ratón → Atajos
    al estilo de JOSM** (puedes ver la lista completa en
    [Atajos de teclado](shortcuts.md#atajos-al-estilo-de-josm)).
  - **Control remoto**: los botones «Editar en JOSM» de
    openstreetmap.org, Osmose, MapRoulette y el Tasking Manager se abren
    directamente en Mapache ([Control remoto](remote-control.md)).
  - **Reglas, preajustes y estilos**: instala las reglas del validador
    de JOSM o tus archivos `.mapcss` / `.xml` de preajustes en
    **Ajustes → Packs** ([Comprobar y
    subir](checking-and-uploading.md#packs)), y añade estilos de mapa de
    JOSM en **Ajustes → Mapa → Obtener estilos de JOSM…**.
  - **Sesiones**: las sesiones `.mapache` cumplen el mismo papel que los
    `.joz` de JOSM, y los archivos `.osm` y `.osc` siguen siendo
    compatibles.
- **Si vienes de iD:**
  - **Preajustes**: todos los preajustes y campos de iD vienen incluidos
    de serie ([Preajustes y etiquetas](presets-and-tags.md)).
  - **Mover el mapa arrastrando**: en **Ajustes → Teclado y ratón →
    Ratón y panel táctil**, cambia el arrastre sobre mapa vacío a
    **Mover** (y, si usas portátil, también puedes mover el mapa con dos
    dedos en el panel táctil).

## Cuando algo falla

Los avisos y errores aparecen en la barra de estado, en la parte inferior
de la ventana, hasta que otro mensaje los reemplaza. Mapache también los
anota en su registro con la hora exacta y, si un servidor no respondió,
la URL solicitada y el error devuelto.

Haz clic en el icono del extremo izquierdo de la barra de estado para
abrir la ventana del registro (con lo más reciente al final), junto con
**Copiar** y **Mostrar en la carpeta**. El registro se guarda en
`mapache.log`, dentro de la carpeta de ajustes de Mapache
(`~/Library/Application Support/Mapache` en macOS, `%APPDATA%\Mapache` en
Windows, `~/.config/mapache` en Linux). Las claves y tokens de las URL se
omiten automáticamente, así que puedes pegarlo con tranquilidad en un
informe de problema.

Si Mapache se cierra solo, vuelve a abrirlo y mira el registro: ahí está
el error interno que lo cerró, si lo hubo, y lo que se estaba haciendo
antes (una descarga, cuántos datos llegaron). El registro está en inglés.
Si una línea dice que Mapache no se cerró bien ("didn't close properly")
y no hay ningún error encima, lo cerró otra cosa, por ejemplo la falta de
memoria. Pega esas líneas en un
[issue](https://github.com/oxcar/mapache/issues), desde el último
"started" anterior al cierre.

Si Mapache no puede abrir su ventana (por ejemplo, con un controlador
gráfico que no puede usar) o un error interno lo detiene, un mensaje lo
dice e indica dónde está el registro. Si Mapache no llega a iniciarse,
abre `mapache.log` de esa carpeta con un editor de texto y pega sus
últimas líneas en el issue.

En Windows y Linux, Mapache prueba las interfaces gráficas que puede
usar y se queda con una que funcione. Si aun así se cierra enseguida sin
ningún mensaje, vuelve a abrirlo: entonces deja de lado la que estaba
usando. Para elegir una tú en Windows, abre una línea de comandos en la
carpeta de `mapache.exe` y ejecuta `set WGPU_BACKEND=gl` y luego
`mapache.exe` (o `dx12` o `vulkan` en lugar de `gl`); en Linux, ábrelo
desde una terminal con `WGPU_BACKEND=gl` delante de su nombre (o
`vulkan`). Di en el issue cuál funcionó.
