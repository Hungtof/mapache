# Agentes de IA (MCP)

[English](../ai-agents.md) · Español

Mapache incluye un servidor de
[Model Context Protocol (MCP)](https://modelcontextprotocol.io) dentro de
`mapache-cli` para que puedas trabajar junto a un agente de IA sobre el
mapa que tienes abierto. El agente puede inspeccionar tu vista actual,
buscar objetos, validar errores, consultar preajustes y proponer o
aplicar ediciones locales; tú ves cada cambio en tiempo real, puedes
deshacerlo con un clic y eres siempre quien revisa y sube los cambios a
OpenStreetMap.

> [!IMPORTANT]
> **Las ediciones con agentes de IA están sujetas a las reglas de
> OpenStreetMap.** Cambiar muchos objetos de golpe con ayuda de un agente
> cuenta como edición automatizada. Antes de subir cambios masivos,
> revisa el [código de conducta de ediciones
> automatizadas](https://wiki.openstreetmap.org/wiki/ES:Automated_Edits_code_of_conduct)
> y comprueba cada edición antes de subirla. Tú eres responsable de todo
> lo que subes a OSM.

## Cómo funciona

Es importante entender dos ideas antes de configurar tu cliente MCP:

1. **No ejecutas `mapache-cli mcp` a mano en una terminal.** Quien lo
   arranca es tu cliente MCP (tu editor, aplicación de chat o agente de
   línea de comandos), comunicándose con él mediante entrada y salida
   estándar (`stdio`). Tu tarea es indicarle al cliente qué comando
   lanzar.
2. **El servidor tiene dos modos automáticos** según si Mapache está
   abierto o cerrado:

```text
Cliente MCP ──(stdio)──> mapache-cli mcp ──(puente local con token)──> Mapache abierto (modo "app")
                                 │
                                 └── si Mapache está cerrado: sesión propia sin ventana (modo "own")
```

- **Con Mapache abierto (modo `app`, el habitual):** mientras Mapache
  está abierto, escucha en un puerto local privado (`127.0.0.1`) y
  escribe un archivo `bridge.json` con un token de acceso (legible solo
  por tu usuario) en la carpeta de ajustes de Mapache. Cuando el agente
  hace una llamada, `mapache-cli mcp` lee ese token y envía la operación
  a tu ventana abierta. Verás selecciones, encuadres y ediciones en vivo
  sobre el mapa.
- **Con Mapache cerrado (modo `own` o independiente):** si Mapache no
  está abierto, `mapache-cli mcp` abre su propia sesión sin interfaz
  gráfica, útil para inspeccionar archivos locales o probar flujos. Si
  abres Mapache después, la siguiente llamada del agente se conectará
  automáticamente a la ventana. Si cierras Mapache a mitad de una
  sesión, la siguiente llamada avisará de que se cerró y las posteriores
  pasarán al modo independiente hasta que vuelvas a abrirlo.

Cada respuesta de una herramienta MCP incluye un campo `"mode": "app"` o
`"mode": "own"` para que el agente (y tú) sepáis siempre dónde está
trabajando.

## Tutorial paso a paso

> [!TIP]
> Si es tu primera vez probando un agente en Mapache, recuerda que por
> defecto Mapache usa el **servidor de desarrollo de OSM** (un entorno
> de pruebas). Es el lugar ideal para experimentar sin afectar a
> openstreetmap.org.

### Paso 1. Comprobar que `mapache-cli` se ejecuta en tu equipo

`mapache-cli` viene incluido en todas las descargas oficiales de Mapache,
pero **no se añade al `PATH` del sistema de forma automática**. Antes de
configurar el cliente MCP, comprueba la ruta exacta del ejecutable y
verifica que tu sistema operativo le deja arrancar (esto evita bloqueos
silenciosos de seguridad en macOS o Windows):

- **Linux:** está en la misma carpeta donde descomprimiste `mapache`
  (por ejemplo, `/home/tu-usuario/mapache/mapache-cli`). Ejecuta en una
  terminal:

  ```sh
  /ruta/a/mapache-cli actions
  ```

- **Windows:** es `mapache-cli.exe` y está junto a `mapache.exe` en la
  carpeta donde descomprimiste el archivo ZIP (por ejemplo,
  `C:\Users\tu-usuario\Mapache\mapache-cli.exe`). Ejecuta en PowerShell
  o en Símbolo del sistema:

  ```powershell
  C:\ruta\a\mapache-cli.exe actions
  ```

- **macOS:** está dentro del paquete `Mapache.app`, en
  `/Applications/Mapache.app/Contents/MacOS/mapache-cli`. Ejecuta en
  Terminal:

  ```sh
  /Applications/Mapache.app/Contents/MacOS/mapache-cli actions
  ```

Si el comando imprime la lista de acciones de Mapache, el ejecutable está
listo. Si el sistema lo bloquea o no lo encuentra, consulta la sección
[Diferencias por sistema operativo](#diferencias-por-sistema-operativo)
más abajo antes de seguir.

### Paso 2. Copiar la configuración desde Mapache

![Ajustes → Automatización: activación de agentes de IA, permisos, clientes conectados y actividad reciente](images/ai-agents.jpg)

La forma más segura de evitar errores con rutas o comillas es dejar que
Mapache genere la configuración exacta para tu equipo:

1. Abre **Mapache**.
2. Abre **Ajustes → Automatización** (también puedes llegar desde el
   menú **Automatización → Agentes de IA** o buscando «Agentes de IA»
   con `Ctrl+K` / `⌘K`).
3. Comprueba que la opción **Permitir que los agentes de IA trabajen con
   los datos abiertos actualmente** está activada.
4. En **Qué pueden hacer los agentes**, elige los permisos iniciales:
   - Por defecto, el agente solo puede leer y editar los datos que ya
     tienes cargados en Mapache.
   - Marca **También abrir y guardar archivos** si quieres que pueda
     abrir archivos `.osm`/`.pbf` o exportar GeoJSON/cambios.
   - Marca **También usar la red (descargar datos, consultar)** si
     quieres que pueda buscar lugares, descargar áreas de OSM o consultar
     la wiki/Wikidata.
   - Mantén marcada **Preguntar antes de dejar entrar a cada agente** si
     quieres aprobar cada cliente al conectarse (recomendado).
5. Despliega **Conectar un cliente MCP**. Verás un selector con dos
   formatos:
   - **JSON:** pensado para clientes que se configuran con un archivo
     JSON (`mcpServers`). Mapache rellena automáticamente la ruta
     completa de `mapache-cli` en tu sistema (con las barras invertidas
     escapadas correctamente en Windows) y los argumentos `--allow`
     correspondientes a los permisos que elegiste arriba.
   - **Comando y argumentos:** pensado para clientes que piden rellenar
     dos campos en un formulario visual o registrar el servidor por
     línea de comandos.
6. Copia el bloque que corresponda a tu cliente.

### Paso 3. Añadir el servidor en tu cliente MCP

El archivo o menú exacto depende del cliente MCP que utilices (un editor
de código con IA, una aplicación de escritorio o un agente en terminal),
pero todos usan el protocolo estándar `stdio` con uno de estos dos
esquemas:

#### Opción A. Clientes con archivo de configuración JSON

Pega el fragmento generado por Mapache en el archivo de configuración
MCP de tu cliente. Si el cliente ya tiene otros servidores configurados
dentro de `"mcpServers"`, añade solo la entrada `"mapache"` dentro de
ese objeto en lugar de reemplazar el archivo completo.

Ejemplo en Linux:

```json
{
  "mcpServers": {
    "mapache": {
      "command": "/home/tu-usuario/mapache/mapache-cli",
      "args": ["mcp", "--allow", "none"]
    }
  }
}
```

Ejemplo en macOS:

```json
{
  "mcpServers": {
    "mapache": {
      "command": "/Applications/Mapache.app/Contents/MacOS/mapache-cli",
      "args": ["mcp", "--allow", "none"]
    }
  }
}
```

Ejemplo en Windows (fíjate en las dobles barras invertidas `\\` y en la
extensión `.exe`):

```json
{
  "mcpServers": {
    "mapache": {
      "command": "C:\\Users\\tu-usuario\\Mapache\\mapache-cli.exe",
      "args": ["mcp", "--allow", "none"]
    }
  }
}
```

> [!NOTE]
> Algunos clientes usan una clave raíz distinta de `"mcpServers"` (por
> ejemplo, `"servers"` con `"type": "stdio"` en ciertos editores). Si tu
> cliente sigue ese formato, conserva los mismos valores de `"command"`
> y `"args"` dentro de la estructura que te pida su documentación.

#### Dónde va la configuración en clientes habituales

A modo de referencia rápida, estas son las ubicaciones más comunes
(comprueba la documentación de tu cliente si usa una versión distinta):

| Cliente | Archivo o lugar de configuración | Clave / formato |
| --- | --- | --- |
| VS Code | `.vscode/mcp.json` (proyecto) o configuración de usuario | `"servers"` con `"type": "stdio"` |
| Cursor | `~/.cursor/mcp.json` (global) o `.cursor/mcp.json` (proyecto) | `"mcpServers"` |
| Windsurf | `~/.codeium/windsurf/mcp_config.json` | `"mcpServers"` |
| Zed | `settings.json` (ajustes de Zed) | `"context_servers"` |
| Gemini CLI | `~/.gemini/settings.json` | `"mcpServers"` |
| Codex CLI | `~/.codex/config.toml` o comando `codex mcp add` | Tabla TOML `[mcp_servers.mapache]` o comando + argumentos |

Por ejemplo, en VS Code (`.vscode/mcp.json`) el bloque queda así:

```json
{
  "servers": {
    "mapache": {
      "type": "stdio",
      "command": "/Applications/Mapache.app/Contents/MacOS/mapache-cli",
      "args": ["mcp", "--allow", "none"]
    }
  }
}
```

#### Opción B. Clientes con formulario gráfico o CLI

Si tu cliente tiene una pantalla para añadir servidores MCP manualmente,
selecciona el modo **Comando y argumentos** en Mapache y rellena:

- **Nombre:** `mapache`
- **Tipo / Transporte:** `stdio` (comando local)
- **Comando:** la ruta completa copiada de **Comando**
- **Argumentos:** `mcp --allow none` (o `mcp --allow files`,
  `mcp --allow network`, `mcp --allow files,network` según necesites)

Cuando termines de guardar la configuración, **reinicia el cliente MCP**
(o recarga su lista de servidores MCP) para que descubra las
herramientas de Mapache.

### Paso 4. Abrir datos en Mapache y hacer la primera prueba

1. Con Mapache abierto, abre un archivo local (`Ctrl+O` / `⌘O`) o pulsa
   **D** para descargar una zona pequeña en el mapa.
2. En tu cliente MCP, empieza con una petición de solo lectura para
   confirmar que todo está conectado:
   > «Mira qué tengo abierto ahora mismo en Mapache, resume los datos
   > cargados y dime si el validador detecta algún problema.»
3. En la primera llamada del cliente, **Mapache mostrará una ventana de
   confirmación**: *«¿Permitir que `<cliente>` trabaje con los datos que
   tienes abiertos?»*.
   - Puedes ajustar ahí mismo si le concedes acceso a archivos o a la
     red para esta sesión.
   - Si marcas **No volver a preguntar por `<cliente>` (con este
     acceso)**, Mapache recordará tu decisión para futuras sesiones
     (puedes revocarla en cualquier momento en **Ajustes →
     Automatización**).
   - Pulsa **Permitir**.
4. El agente recibirá la respuesta de tu sesión abierta (`"mode": "app"`).
   En la barra de estado de Mapache y en **Ajustes → Automatización →
   Conectados** verás el nombre del cliente conectado, junto a un botón
   **Desconectar**.

## Diferencias por sistema operativo

Aunque el protocolo MCP es idéntico en los tres sistemas, la ruta de
`mapache-cli`, los permisos de seguridad del sistema y la carpeta donde
se guarda `bridge.json` cambian según el sistema operativo.

| Aspecto | Linux | Windows | macOS |
| --- | --- | --- | --- |
| Ejecutable | `mapache-cli` junto a `mapache` | `mapache-cli.exe` junto a `mapache.exe` | `/Applications/Mapache.app/Contents/MacOS/mapache-cli` |
| Carpeta de `bridge.json` | `~/.config/mapache/` (o `$XDG_CONFIG_HOME/mapache/`) | `%APPDATA%\Mapache\` | `~/Library/Application Support/Mapache/` |
| Seguridad del primer arranque | Permiso de ejecución (`chmod +x`) y glibc 2.35+ | Windows SmartScreen puede bloquear el primer inicio | Gatekeeper bloquea binarios sin notarizar hasta autorizarlos |
| Detalle clave al configurar | No uses `~` en JSON; ojo con clientes en Flatpak o Snap | Escapa `\` como `\\` en JSON e incluye `.exe` | Usa ruta absoluta; las apps gráficas no heredan tu `PATH` de terminal |

### Linux

- **Ubicación del binario:** al descomprimir `mapache-linux-x86_64.tar.gz`
  (o `-arm64`), `mapache` y `mapache-cli` quedan en la misma carpeta.
  Si prefieres una ubicación estable, puedes mover ambos a
  `~/.local/bin/` o `/usr/local/bin/`.
- **Rutas absolutas sin `~`:** muchos clientes MCP lanzan el proceso
  directamente sin pasar por una shell, por lo que `~/mapache/mapache-cli`
  no se expande y falla. Escribe siempre `/home/tu-usuario/...` (o copia
  la ruta desde **Ajustes → Automatización**).
- **Permisos y dependencias:** si el sistema dice *Permission denied*,
  ejecuta `chmod +x /ruta/a/mapache-cli`. Igual que la app, requiere
  glibc 2.35 o posterior (Ubuntu 22.04, Debian 12 o más reciente).
- **Clientes en entornos aislados (Flatpak, Snap, contenedores):** si tu
  cliente MCP se ejecuta dentro de un contenedor o sandbox (por ejemplo,
  un editor instalado como Flatpak), es posible que no pueda ejecutar
  binarios del anfitrión o no pueda leer `~/.config/mapache/bridge.json`
  (Mapache crea ese archivo con permisos `0600`, solo para tu usuario).
  Si el agente funciona pero responde en modo `"own"` pese a tener
  Mapache abierto, comprueba que el cliente tenga acceso al mismo
  `$XDG_CONFIG_HOME` / `~/.config/mapache` y a la red local
  (`127.0.0.1`).
- **Compilación desde el código fuente:** si compilas Mapache tú mismo,
  recuerda compilar también el paquete CLI (`cargo build --release -p
  mapache-app -p mapache-cli`) para que ambos ejecutables estén en la
  misma carpeta `target/release/`.

### Windows

- **Ubicación del binario:** al descomprimir `mapache-windows-x86_64.zip`
  (o `-arm64`), `mapache.exe` y `mapache-cli.exe` están juntos. Te
  conviene mover esa carpeta a una ruta fija y sencilla (por ejemplo,
  `C:\Users\tu-usuario\Mapache\`) antes de copiar la configuración; si
  luego mueves la carpeta, tendrás que actualizar la ruta en tu cliente
  MCP.
- **Barras invertidas en JSON:** en JSON, una barra invertida simple
  (`\`) inicia una secuencia de escape y provoca un error de sintaxis.
  Usa siempre dobles barras invertidas (`C:\\Users\\...\\mapache-cli.exe`)
  o barras normales (`C:/Users/.../mapache-cli.exe`), y no olvides la
  extensión `.exe`. La vista JSON de **Ajustes → Automatización** ya
  escapa la ruta automáticamente.
- **Windows SmartScreen:** si lanzas `mapache-cli.exe` por primera vez
  desde un cliente MCP en segundo plano, SmartScreen o el antivirus
  pueden bloquearlo sin que veas ningún aviso claro. Ejecuta
  `mapache-cli.exe actions` una vez en PowerShell; si aparece
  SmartScreen, pulsa **Más información → Ejecutar de todas formas**.
- **WSL:** si Mapache corre en Windows y tu cliente MCP corre dentro de
  WSL (Linux), cada entorno tiene su propia carpeta de ajustes
  (`%APPDATA%\Mapache` frente a `~/.config/mapache`), por lo que el
  servidor MCP dentro de WSL no verá `bridge.json` de Windows. Para
  trabajar sobre la ventana abierta de Mapache, ejecuta el cliente MCP
  en el mismo sistema operativo que Mapache (o apunta al ejecutable de
  Windows `mapache-cli.exe` desde WSL si tu cliente lo admite).
- **Si prefieres usar `PATH`:** si añades la carpeta de Mapache a la
  variable de entorno `Path`, reinicia por completo el cliente MCP para
  que lea el nuevo entorno.

### macOS

- **Ubicación del binario:** si arrastraste Mapache a Aplicaciones, el
  ejecutable CLI está dentro del paquete de la app en:

  ```text
  /Applications/Mapache.app/Contents/MacOS/mapache-cli
  ```

  Si dejaste `Mapache.app` en otra carpeta (como Descargas), muévelo
  primero a `/Applications` para tener una ruta estable y vuelve a
  copiar la configuración desde Mapache.
- **Gatekeeper y privacidad:** la primera vez que se ejecuta
  `mapache-cli`, macOS puede impedir su lanzamiento igual que con la app
  principal. Cuando lo lanza un cliente MCP en segundo plano, esto suele
  verse solo como un error genérico o un tiempo de espera agotado. Para
  autorizarlo:
  1. Ejecuta `/Applications/Mapache.app/Contents/MacOS/mapache-cli
     actions` una vez desde Terminal.
  2. Si macOS lo bloquea, abre **Ajustes del Sistema → Privacidad y
     seguridad**, baja hasta el aviso sobre `mapache-cli` y pulsa
     **Permitir de todos modos** (o **Abrir igualmente**).
  3. Vuelve a ejecutar el comando en Terminal para confirmar que imprime
     la lista de acciones.
- **Usa siempre la ruta completa en el cliente MCP:** en macOS, las
  aplicaciones gráficas lanzadas desde el Dock o Spotlight no suelen
  cargar tu `~/.zshrc` ni tu `PATH` personalizado. Aunque añadas
  `mapache-cli` a tu `PATH` en Terminal, pon la ruta completa dentro de
  la configuración del cliente MCP.

## Permisos y límites de seguridad

Mapache separa los permisos según el modo en que trabaja el agente:

- **Con Mapache abierto (modo `app`):** mandan los controles de
  **Ajustes → Automatización** y las ventanas de confirmación de la app.
  - Por defecto, el agente solo puede leer y editar los datos cargados.
  - Si intenta usar una acción que requiere archivos (como `file.open` o
    `data.export_geojson`) o red (como `download` o `find_place`) y no
    tiene ese permiso, Mapache detiene la llamada y te pregunta al
    instante si quieres autorizarla (solo para esta conexión o a partir
    de ahora para todos los agentes).
  - Si un único paso del agente modifica **más de 500 objetos**, Mapache
    revierte el paso al instante y te pide confirmación explícita antes
    de volver a aplicarlo.
- **Con Mapache cerrado (modo `own`):** como no hay ventana para
  preguntarte, mandan los permisos pasados en `--allow` dentro de la
  configuración del cliente MCP:
  - `--allow none` (por defecto si se omite `--allow`): sin acceso a
    archivos ni a red.
  - `--allow files`: puede abrir, guardar y exportar archivos locales.
  - `--allow network`: puede descargar datos y consultar servicios
    externos.
  - `--allow files,network`: ambos permisos.

En **ambos modos** existen límites que el agente nunca puede saltarse:

- **Nunca sube nada a OpenStreetMap:** cualquier acción de subida
  (`osm.upload`, crear o comentar notas, comentar o cerrar conjuntos de
  cambios) se rechaza siempre. Solo tú puedes subir cambios desde la
  app.
- **Deshacer acotado y protección de sesión:** el agente solo puede
  deshacer sus propios pasos; no puede saltar por tu historial
  (`edit.history_go`), reiniciar la sesión (`session.reset`), fusionar
  capas (`layer.merge`) ni cerrar una capa con cambios sin guardar.
- **Sin acceso a diálogos de la interfaz:** no puede abrir **Ajustes**
  ni la ventana de **Revisar y subir**.

## Trabajar codo con codo con un agente

Una vez conectado con Mapache abierto:

- **El agente ve tu contexto:** con `get_view` (y suscribiéndose al
  recurso `mapache://view/current` en clientes compatibles), el agente
  conoce el rectángulo visible del mapa, las capas abiertas y qué
  objetos tienes seleccionados. Cuando cambias la vista o la selección,
  los clientes suscritos reciben una notificación automática.
- **Encuadre y selección en vivo:** el agente puede seleccionar objetos
  (`select`) o centrar el mapa en ellos (`frame`, `go_to`) para
  enseñarte exactamente de qué elemento está hablando.
- **Supervisión continua:** en la barra de estado ves qué agente está
  conectado. En **Ajustes → Automatización** puedes consultar
  **Conectados**, pulsar **Desconectar** en cualquier momento (sus
  ediciones previas permanecen y siguen pudiéndose deshacer) y revisar
  las últimas llamadas en **Actividad reciente**.
- **Ediciones marcadas claramente:**
  - En la pestaña **Historial**, cada paso hecho por un agente aparece
    identificado con su nombre.
  - En **Cambios por subir**, las ediciones de cada agente se muestran
    en su propio grupo debajo de las tuyas, con un botón **Deshacer sus
    cambios**. Si un objeto fue modificado tanto por ti como por un
    agente, aparece marcado para que lo distingas.
  - En **Revisar y subir**, Mapache te recuerda que un agente participó
    en parte de los cambios y te ofrece añadir una mención en el
    comentario del conjunto de cambios (tú decides si incluirla). A
    partir de 10 objetos, también ofrece marcar el conjunto de cambios
    como edición automatizada
    ([Comprobar y subir](checking-and-uploading.md)).

Para consultar la lista completa de herramientas MCP, recursos
(`mapache://preset/{id}`, `mapache://tag/{tag}`, `mapache://packs`,
`mapache://validator/checks`, `mapache://view/current`) y acciones
disponibles, consulta [Acciones y herramientas MCP](actions-and-mcp.md).
Si activas módulos opcionales (como Análisis, Edificios, Carriles,
Aceras, Ontologías o Vista 3D), sus acciones también quedan disponibles
automáticamente para el agente.

## Ejemplos prácticos para empezar

Aquí tienes algunas peticiones útiles para probar el flujo con tu agente
(empezando por consultas de solo lectura):

- **Revisar lo que tienes en pantalla (sin editar nada):**
  > «Inspecciona los objetos seleccionados en Mapache y dime si les falta
  > alguna etiqueta habitual según los preajustes.»
- **Encontrar trabajo de campo:**
  > «Busca en los datos cargados todas las tiendas (`shop=*`) que no
  > tengan `opening_hours`, selecciónalas y dime cuántas son.»
- **Validar y explicar problemas:**
  > «Ejecuta el validador sobre los datos cargados, agrupa los problemas
  > por tipo y muéstrame en el mapa los tres más importantes antes de
  > tocar nada.»
- **Analizar huecos de mapeo (con el módulo Análisis activado):**
  > «Usa el módulo de análisis para localizar calles sin direcciones en
  > el área visible y encuadra la zona con más huecos.»
- **Editar un detalle concreto con supervisión:**
  > «En las vías que tengo seleccionadas, comprueba si el preajuste
  > correcto es `highway/residential` y añade `surface=asphalt` solo a
  > las que no tengan `surface`; después muéstrame el resumen de cambios
  > pendientes.»

## Solución de problemas

- **El cliente MCP dice que no encuentra el comando (`ENOENT` /
  *command not found*):**
  - Usa la ruta absoluta completa de `mapache-cli` (o `mapache-cli.exe`
    en Windows) en lugar de `"mapache-cli"`. Cópiala desde **Ajustes →
    Automatización → Conectar un cliente MCP**.
  - En Linux y macOS, no uses `~` en JSON; usa `/home/...` o `/Users/...`
    o `/Applications/...`.
  - En Windows, asegúrate de duplicar las barras invertidas (`\\`) en el
    JSON e incluir `.exe`.
- **macOS bloquea `mapache-cli` o el cliente se queda colgado al iniciar:**
  - Ejecuta `/Applications/Mapache.app/Contents/MacOS/mapache-cli
    actions` en Terminal y autorízalo en **Ajustes del Sistema →
    Privacidad y seguridad**. Después reinicia el cliente MCP.
- **Windows bloquea `mapache-cli.exe`:**
  - Ejecuta `C:\ruta\a\mapache-cli.exe actions` en PowerShell y acepta
    el aviso de SmartScreen si aparece.
- **El agente responde, pero no ocurre nada en mi ventana de Mapache:**
  - Fíjate si las herramientas devuelven `"mode": "own"`. Eso significa
    que `mapache-cli mcp` no encontró una ventana abierta de Mapache.
  - Comprueba que Mapache está abierto y vuelve a pedirle algo al agente
    (la siguiente llamada se conectará a la ventana).
  - En Linux o Windows con WSL, comprueba que el cliente MCP y Mapache
    usan el mismo usuario y la misma carpeta de configuración donde vive
    `bridge.json` (y que el cliente no está aislado por Flatpak/Snap).
- **El agente dice que los agentes de IA están desactivados:**
  - Activa **Permitir que los agentes de IA trabajen con los datos
    abiertos actualmente** en **Ajustes → Automatización**.
- **«Los agentes de IA se conectan a la otra ventana de Mapache»:**
  - Solo la primera ventana abierta de Mapache atiende al puente MCP.
    Trabaja en esa ventana o ciérrala para que la segunda tome el relevo
    automáticamente (tarda unos segundos).
- **La primera llamada da error de tiempo de espera (*timeout*):**
  - En la primera llamada, Mapache espera tu respuesta en el diálogo de
    confirmación (hasta 5 minutos). Trae la ventana de Mapache al
    frente y comprueba si hay un aviso esperando tu clic en **Permitir**.
- **Una acción falla porque necesita archivos o red:**
  - Con Mapache abierto, acepta el permiso cuando Mapache te lo pregunte
    o actívalo en **Ajustes → Automatización**.
  - Con Mapache cerrado (modo `own`), actualiza los argumentos del
    cliente MCP a `["mcp", "--allow", "files"]`, `["mcp", "--allow",
    "network"]` o `["mcp", "--allow", "files,network"]` y reinicia el
    cliente.
- **En Ajustes → Automatización dice que esta compilación no incluye
  `mapache-cli`:**
  - Ocurre si compilaste solo `mapache-app` desde el código fuente o
    moviste el ejecutable sin llevar `mapache-cli` al lado. Compila
    ambos (`cargo build --release -p mapache-app -p mapache-cli`) o usa
    una descarga oficial.
