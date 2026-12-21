# Edición

[English](../editing.md) · Español

Mapache no tiene modos: lo que hagas con el ratón decide si seleccionas,
mueves, dibujas o desplazas el mapa. Al editar, las vías quedan
conectadas de verdad (compartiendo nodos), no solo tocándose.

![La ventana principal: una calle seleccionada, las herramientas junto al mapa, sus campos y etiquetas a la derecha y las capas a la izquierda](images/editing.jpg)

## La ventana

- **Panel izquierdo (`Ctrl+B` / `⌘B`)**: pestañas de **Capas**,
  **Vista**, **Problemas**, **Cambios por subir**, **Historial** y
  **Análisis** (cuando el módulo de análisis está activado). Las
  pestañas siguen a la vista con el panel oculto: haz clic en una para
  abrir el panel en ella, o en la pestaña abierta para ocultarlo. En
  **Capas**, las capas de datos, de referencia y de imágenes comparten
  una misma lista: haz clic en el ojo para mostrarlas u ocultarlas,
  doble clic para renombrarlas, `X` para cerrarlas (el archivo no se
  borra) y clic derecho para más opciones.
- **Panel derecho (`Ctrl+Alt+B` / `⌥⌘B`)**: muestra las propiedades,
  campos del preajuste y etiquetas de la selección actual. Sin nada
  seleccionado muestra consejos de atajos; **Ayuda > Consejos de
  atajos** los oculta o los vuelve a mostrar. Pulsa `Ctrl+\` / `⌘\`
  para mostrar u ocultar ambos paneles a la vez.
- **Herramientas**: las que se aplican a la selección aparecen en una
  columna arriba a la izquierda del mapa. Al pasar el puntero por
  encima —ahí o en el menú radial— ves una vista previa del resultado
  sobre el mapa.
- **Paleta de comandos (`Ctrl+K` / `⌘K`)**: busca acciones, preajustes,
  lugares, coordenadas (`19.43, -99.13`), consultas de etiquetas
  (`highway=residential name~mayor`) e ID de objetos (`w123`, o una URL
  de openstreetmap.org; si el objeto aún no está cargado, abre
  **Descargar objetos** con ese ID listo). Empieza con `?` para escribir
  una consulta de etiquetas (`?-name`, `?maxspeed>100`): muestra cuántos
  objetos la cumplen y permite seleccionarlos, ocultarlos, atenuarlos o
  mostrar solo esos, o descargarlos con Overpass. **Edición > Buscar**
  (`Ctrl+F` / `⌘F`) la abre con el `?` ya escrito.

### Consultas de etiquetas

La misma sintaxis funciona en la paleta de comandos, en **Seleccionar
por etiquetas**, en los filtros del mapa, en tus propias reglas y en las
condiciones de un pack. Los términos separados por espacios deben
cumplirse todos; ` | ` u `OR` separan alternativas.

| Término | Qué encuentra |
| --- | --- |
| `building`, `-name` | tiene la clave / no la tiene |
| `highway=residential`, `highway=*` | ese valor / cualquier valor |
| `highway=footway\|path` | uno de esos valores |
| `name!=Main`, `name~main` | otro valor o ninguno / un valor que lo contiene (sin distinguir mayúsculas) |
| `surface!=asphalt\|concrete` | ninguno de esos valores, o sin valor |
| `name!~main`, `ref!~/^A/` | ningún valor que lo contenga / que coincida (o sin valor) |
| `ref~/^A-?\d+$/`, `ref~/^a/i` | un valor que cumple una expresión regular (`i`: sin distinguir mayúsculas) |
| `maxspeed>100`, `width<=1.2m`, `\|incline\|>8%` | comparaciones numéricas en la unidad escrita (sin espacio antes) |
| `name:*`, `*:lanes`, `*name`, `-name:*` | una clave que encaja con el patrón (`*`: cualquier texto) / ninguna |
| `name:*=Paris`, `*=FIXME` | una clave que encaja, con ese valor |
| `type:way`, `closed`, `untagged` | un tipo de objeto / una vía cerrada / sin ninguna etiqueta |
| `n123`, `w45`, `r6` | ese objeto, por su id (`n-1`: uno aún sin subir) |
| `only:type,name` | sin más claves que esas |
| `in:way`, `in:relation`, `in:type=route`, `-in:way` | un nodo de una vía / miembro de una relación (que cumpla eso) / lo contrario |
| `nodes:>500`, `ways:>2` | una vía con esa cantidad de nodos (una vía cerrada cuenta dos veces el primero) / un nodo en esa cantidad de vías |
| `modified`, `new` | editado en esta sesión / creado en esta sesión |
| `user:nombre`, `user:"Un Nombre"` | editado por última vez por ese usuario |
| `changeset:123` | editado por última vez en ese changeset |
| `version:1`, `version:>3` | esa versión / una comparación (`>`, `>=`, `<`, `<=`) |
| `timestamp:2020`, `timestamp:2020-05-17`, `timestamp:<2015` | editado por última vez ese año, mes o día (UTC) / antes o después |
| `-user:nombre`, `-version:1` | lo contrario, o no se sabe |

`user:`, `changeset:`, `version:` y `timestamp:` leen lo que los datos
dicen de la última edición de cada objeto. Los datos de la API de OSM o
de Overpass lo traen; algunos archivos no (extractos sin nombres de
usuario), y los objetos aún sin subir no lo tienen, así que solo las
formas con `-` los encuentran. Para qué sirven: `user:alguien` para
revisar las ediciones de alguien en lo que cargaste, `changeset:123` para
ver qué tocó un changeset, `version:1 timestamp:<2012` para importaciones
viejas que nadie ha vuelto a tocar. Descargar con una consulta se lo pide
todo a Overpass salvo `ways:`; los archivos de reglas MapCSS no pueden
expresarlos.

Los valores con espacios van entre comillas (`name="Main Street"`); un
valor entre comillas se interpreta de forma literal
(`turn:lanes="left|through"` es un solo valor). Las expresiones
regulares pueden incluir espacios (`name~/  /` busca espacios dobles):
terminan en una `/` seguida de un espacio o del final de la consulta.
Con un patrón de clave, `!=`, `!~` y `-` se cumplen cuando ninguna clave
que encaje lo cumple (`name:*!=Paris`: ningún `name:…` es Paris). En la
paleta de comandos, una palabra que termina en `:` (`name:`) ofrece sus
claves (`name:*`).

La misma tabla está en la app: **Ayuda > Referencia de consultas de
etiquetas**, la paleta de comandos o el botón de ayuda junto a cualquier
campo que acepte una consulta (filtros, Buscar y reemplazar, Descargar
con una consulta, Mis reglas, iconos de puntos). Sigue abierta mientras
escribes.

## Seleccionar y moverse por el mapa

| Gesto / Atajo | Qué hace |
| --- | --- |
| Clic / `Mayús` + clic | Seleccionar / añadir a la selección |
| Clic dentro de un área, lejos de su borde | Seleccionar el área más pequeña que hay ahí (arrastrar ahí sigue siendo como en una zona vacía) |
| Arrastrar un objeto | Moverlo (o mover toda la selección) |
| Arrastrar sobre una zona vacía | Seleccionar con un rectángulo, o mover el mapa (ver abajo) |
| `Mayús` + arrastrar / `Alt` + arrastrar (`⌥` en macOS) en vacío | Añadir a la selección con un rectángulo / seleccionar con un lazo |
| Arrastrar con botón derecho o central, `Espacio` + arrastrar, flechas | Desplazar el mapa |
| Rueda, desplazamiento con dos dedos, pellizco | Acercar o alejar donde está el cursor (con dos dedos también puedes mover el mapa; ver abajo) |
| `+` / `−` (también `=`) | Acercar o alejar un nivel en el centro del mapa |
| `F` / `Inicio` / `Z` | Encuadrar la selección / todos los datos / un rectángulo que dibujas |
| `Esc` | Cerrar primero lo que está encima (un menú o una lista abierta, luego la ventana de delante), después cancelar o quitar la selección |
| Clic derecho | Menú radial con las herramientas para lo que hay bajo el puntero (su nombre aparece a su lado; se cierra al hacer clic fuera, mover el mapa o pulsar `Esc`) |
| `Ctrl+Z` / `⌘Z` y `Ctrl+⇧+Z` / `⇧⌘Z` | Deshacer / Rehacer |
| `Ctrl+Alt+Z` / `⌥⌘Z` y `Ctrl+Alt+⇧+Z` / `⌥⇧⌘Z` | Selección anterior / siguiente |
| `⇧L` | Seleccionar tramos conectados |
| `Supr` / `Retroceso` | Eliminar la selección |

Mapache recuerda las selecciones recientes de cada capa, así que una
perdida por un clic de más o por `Esc` vuelve con **Edición → Selección
anterior**. Una selección que construyes clic a clic con `⇧` cuenta como
una sola. Cuando se sustituye o se quita una selección de varios
objetos, la barra de estado dice cómo recuperarla. El icono del puntero de abajo a
la izquierda las muestra todas: señala una para verla en el mapa, haz
clic para volver a seleccionarla o `⇧`+clic para añadirla a lo
seleccionado.

Una selección que vayas a querer otra vez (los tramos de un río, las
tiendas de una calle) se puede fijar: **Edición → Fijar selección**, o
la chincheta al final de su fila en esa lista, que pide un nombre. Las
selecciones fijadas siguen arriba en la lista hasta que dejas de
fijarlas, más allá de las veinte recientes, y se guardan con la sesión
(**Archivo → Guardar sesión…**).

Una calle o un río suelen estar dibujados como varias vías seguidas.
Con una de ellas seleccionada, **Edición → Seleccionar tramos
conectados** (`⇧L`, o el botón de arriba del panel, que los muestra en
el mapa al señalarlo) añade las vías que siguen desde sus extremos con
el mismo tipo y nombre, hasta donde la línea se bifurca. Añade a la
selección el tramo que quieras seguir y pulsa `⇧L` otra vez para
continuar tras la bifurcación.

En **Ajustes → Teclado y ratón → Ratón y panel táctil** eliges qué hace
arrastrar sobre una zona vacía: seleccionar con un rectángulo (por
defecto) o mover el mapa como en iD. Si eliges mover el mapa, arrastrar
también lo desplaza mientras dibujas una vía, y `Mayús` + arrastrar
sigue seleccionando. El gesto con dos dedos en el panel táctil también
puede mover el mapa en lugar de hacer zoom; en ese caso, haz zoom
pellizcando o con `Ctrl` / `⌘` + desplazamiento (la primera vez que
haces zoom con dos dedos, Mapache te lo ofrece abajo en el mapa). Cuando
no hay datos cargados o la capa está oculta, arrastrar siempre mueve el
mapa.

El desplazamiento mueve o acerca el mapa en el mismo sentido que el
sistema (en macOS, **Ajustes del Sistema → Trackpad → Desplazamiento
natural**). Activa **Invertir el sentido en el mapa** en esa misma
sección para invertirlo solo en el mapa (con dos dedos, rueda o
`Ctrl` / `⌘` + desplazamiento; pellizcar nunca se invierte).

¿Vienes de JOSM? En **Ajustes → Teclado y ratón → Atajos al estilo de
JOSM** puedes asignar las teclas de JOSM a los comandos que comparten
ambos editores. Consulta la referencia completa en
[Atajos de teclado](shortcuts.md).

## Dibujar

- **Colocar un punto suelto (PDI)**: haz **doble clic** en una zona
  vacía del mapa para crear un nodo y pulsa **Intro** o **Esc** al
  instante (o haz clic de nuevo en el nodo) para terminar sin dibujar
  una vía.
- **Dibujar o continuar una vía**: haz **doble clic** en una zona vacía
  para empezar una vía, o en el extremo de una vía existente para
  continuarla. Cada clic añade un nodo y se engancha a nodos y vías
  cercanos. Pulsa **Intro** o **Esc** (o haz clic en el último nodo)
  para terminar; haz clic en el primero para cerrarla como área.
- **Decir qué es**: al terminar un punto, una línea o un área nuevos, se
  abre la búsqueda de tipos en el panel derecho, lista para escribir.
  Escribe qué es (`cafe`, `bench`, `bus stop`) y pulsa **Intro**, o
  **Esc** para dejarlo sin etiquetas por ahora.
- **Restricciones al dibujar**: mantén **Mayús** para fijar ángulos en
  pasos de 15°, o **escribe un número** para situar el siguiente nodo a
  esa distancia exacta en metros. Si tus dos últimos nodos están sobre
  una vía existente, pulsa **F** para seguirla nodo a nodo (*Seguir la
  línea*).
- **Quitar un nodo mientras dibujas**: **Retroceso** o **Deshacer**
  (`Ctrl+Z` / `⌘Z`) quita el último nodo que pusiste, sin tocar tus
  ediciones anteriores.
- **Mover y conectar nodos**: **arrastra un nodo** sobre otro para
  fusionarlos, o sobre una vía para unirlo a ella. Mantén **Alt / ⌥**
  para moverlo libremente sin enganche, o **Mayús** para deslizarlo a lo
  largo de su vía. Arrastra el punto intermedio de un tramo en una vía
  seleccionada para insertar un nodo nuevo. Cerca de una esquina de una
  vía seleccionada aparece un punto sobre un pequeño arco: al arrastrarlo
  redondeas la esquina (**Redondear esquinas**). El arco sigue al puntero
  y muestra su radio, **Mayús** lo ajusta a medios metros y se detiene en
  el mayor radio que cabe.
- **Arrastres largos**: si un arrastre mueve lo que lleva más de 100 m,
  primero te pregunta (**Mover** o **Cancelar**), porque casi siempre es
  un nodo que tomaste sin querer cuando ibas a mover el mapa. En
  **Ajustes > Teclado y ratón > Ratón y panel táctil**, **Arrastres
  largos** cambia la distancia o quita la pregunta.
- **Mejorar la forma de una vía** (como *Improve Way Accuracy* de JOSM,
  sin perder la selección): con la vía seleccionada, **Alt / ⌥ + clic**
  en uno de sus nodos lo elimina y **Ctrl / ⌘ + clic** en uno de sus
  tramos añade un nodo ahí. Mientras mantienes la tecla, el mapa
  previsualiza qué hará el clic. Si otras vías comparten ese nodo, solo
  se desconecta de esta; si tiene etiquetas propias (`source` y `note`
  no cuentan) o pertenece a una relación, se conserva y el mapa explica
  por qué. Algunos escritorios de Linux reservan `Alt` + clic para mover
  ventanas; puedes cambiarlo en los ajustes de tu escritorio.
- **Edificios**: pulsa **B** y haz clic en una esquina, en la siguiente
  y finalmente en el fondo del edificio.

## Trabajar en una zona

- **Descargar área (`D`; en macOS `⇧⌘D` en el menú)**: arrastra un
  rectángulo y pulsa `Intro`. En la barra superior eliges el servidor
  (el de desarrollo por defecto, u OpenStreetMap) y **Relaciones
  completas**. Lo descargado se integra en la capa activa sin pisar tus
  ediciones, y las zonas sin descargar se ven rayadas. También puedes
  usar **Archivo → Descargar área visible (`Alt+D`)** para descargar lo
  que ves en pantalla directamente.
- **Descargar con una consulta** (menú **Archivo** o **Capas → Añadir**):
  descarga solo los objetos que cumplen una consulta de etiquetas (como
  `highway=bus_stop` o `building -addr:housenumber`) y los deja
  seleccionados. También acepta Overpass QL: `{{bbox}}` representa el
  área (y funcionan `{{center}}` y `{{geocodeArea:…}}` de
  overpass-turbo), terminando con `out meta;` para que los objetos sean
  editables. **Contar** indica cuántos elementos devolvería la consulta;
  **Recientes** y **Guardadas** almacenan tus consultas; **Actualizar
  datos** vuelve a ejecutar las consultas de la capa. Si Overpass va
  lento, elige otra instancia en **Ajustes → Servicios** (**Probar las
  instancias** muestra cuál responde más rápido). Si la instancia
  elegida está saturada o falla, Mapache recurre a otras instancias públicas
  salvo que desactives **Si está saturada, prueba otras instancias
  públicas**.
- **Descargar objetos** (menú **Archivo** o **Capas → Añadir**): pega ID
  de objetos (`n123, w45, r6`, `way/45`) o URL de openstreetmap.org,
  cada uno con su tipo. Si pegas ese texto en el mapa (`Ctrl+V` /
  `⌘V`), copiado de otro editor o de una página web, se abre esta
  ventana con él. Una URL descarga de su propio servidor: una de
  openstreetmap.org, de OpenStreetMap, aunque estés trabajando con el
  servidor de desarrollo. Los ID solos vienen del servidor de **Desde**:
  al principio el de la capa activa, y puedes elegir otro. Antes de
  descargar te muestra lo que ha interpretado y te permite incluir:
  - Los miembros de las relaciones, junto con **Subniveles de las
    relaciones miembro** (`∞` descarga todos los niveles de una relación
    de relaciones). Las rutas de una superruta o de una ruta maestra
    llegan completas aunque no elijas subniveles.
  - Las vías y relaciones padre que usan esos objetos.
  - Guardar el resultado en una capa nueva.

  La ventana permanece abierta con el progreso y un botón **Cancelar**.
  Si algún objeto no se puede descargar, indica si fue borrado en el
  servidor (con su última versión y un botón **Historial**) o si no
  existe ahí, mientras descarga y selecciona igualmente el resto. Puedes
  corregir la lista y volver a intentarlo, o cerrar la ventana.
- **Actualizar datos / Actualizar selección** (menú **Archivo**): trae
  versiones más recientes de los objetos que no has tocado. Usa
  **Descargar vías y relaciones que lo usan** antes de editar cerca del
  borde de la zona descargada.
- **Capas de referencia (`Ctrl+⇧+O` / `⇧⌘O`)**: abre archivos GeoJSON,
  KML, KMZ o Shapefile. Haz clic en un polígono para **Descargar datos
  de OSM dentro**, o en una línea para **Descargar a lo largo**.
- **Sesiones y capas**: **Archivo → Guardar sesión…** guarda todas las
  capas abiertas, ediciones, imágenes y la vista en un único archivo
  `.mapache`. Cada capa de datos solo puede subirse al servidor del que
  procede; haz clic derecho en una capa → **Fusionar con la capa
  activa** para combinar dos capas. Una capa de un archivo que no dice
  de qué servidor es (un extracto, un archivo de otro editor) muestra un
  signo de interrogación: haz clic derecho en ella → **Comprobarlo con**
  para ver si sus objetos son de ese servidor, aunque hayan cambiado allí
  después, y así poder subirla allí y que las descargas vayan a ella. Un
  archivo sin versiones (de Overpass sin metadatos) no se puede
  comprobar.

### Copiar, pegar y edición masiva de etiquetas

- **Copiar y pegar objetos**: `Ctrl+C` / `⌘C` copia los objetos
  seleccionados con sus etiquetas. `Ctrl+V` / `⌘V` los pega como objetos
  nuevos en la posición del puntero; `Ctrl+Alt+V` / `⌥⌘V` los pega en
  sus coordenadas originales (útil para pasar datos de una capa a otra).
- **Copiar y pegar etiquetas**: `Ctrl+⇧+C` / `⇧⌘C` copia solo las
  etiquetas que comparten los objetos seleccionados, y `Ctrl+⇧+V` /
  `⇧⌘V` las pega sobre la selección (la sección Etiquetas incluye un
  botón para cada acción). Las etiquetas copiadas como líneas
  `clave=valor` desde otro programa se pegan igual. Al pegar se añaden
  las etiquetas nuevas y se sustituyen los valores de las claves que ya
  existan, sin eliminar ninguna otra clave.
- **Buscar y reemplazar en etiquetas (`Ctrl+⇧+F` / `⇧⌘F`)**: busca y
  sustituye claves o valores en la selección o en toda la capa, con
  soporte para expresiones regulares (`$1` para grupos; si dejas el
  reemplazo vacío, elimina las coincidencias).

## Herramientas

- **Conectar**: Unir en los cruces (`⇧J`), Prolongar hasta la siguiente
  vía (`X`), Recortar sobrante (`⇧T`), Conectar extremos sueltos,
  Fusionar nodos (`M`), Desconectar (`G`).
- **Formas**: Ortogonalizar (`Q`), Redondear esquinas, Alinear en línea
  (`L`), Alinear en círculo (`O`), Vía paralela, Simplificar vía (`⇧Y`),
  Rotar, Escalar, Reflejar horizontal y verticalmente, Crear círculo,
  Extruir, Distribuir nodos, Hacer perpendicular, Duplicar (`⇧D`).
- **Ortogonalizar** pone en ángulo recto todas las esquinas de las vías
  seleccionadas. Si solo hay nodos seleccionados, endereza únicamente
  las esquinas que forman y no mueve ningún otro nodo: sirve para una
  parte de un edificio o de un contorno sin dividirlo. Los nodos tienen
  que ir seguidos en una vía, al menos 3 (forman una esquina); el orden
  en que los selecciones da igual, así que funciona con una selección
  por recuadro.
- **Redondear esquinas** (o el punto de una esquina en el mapa, ver
  arriba) convierte esquinas en arcos del radio que indiques en metros
  (bordillos en los cruces, aceras, canchas, usos de suelo): los nodos
  de esquina seleccionados, o todas las esquinas de las vías
  seleccionadas. El nodo de la esquina pasa al centro de su arco, así que
  conserva su historial. Las esquinas con etiquetas, en relaciones o
  compartidas con otra vía quedan como están. Una esquina demasiado
  cerrada para el radio recibe el mayor que cabe. Su ajuste **Nodos**
  indica cuántos nodos van entre los extremos de cada arco (un número
  impar, para que el nodo de la esquina quede en el centro); en
  **Auto**, el arco lleva los necesarios para no alejarse más de 10 cm
  del círculo real. Al arrastrar el punto de una esquina se usa el
  último ajuste. Con su panel abierto, las flechas **arriba** y
  **abajo** agregan o quitan nodos, y **izquierda** y **derecha**
  cambian el radio (mientras tanto el mapa no se desplaza con ellas);
  al arrastrar el punto de una esquina, **arriba** y **abajo** cambian
  los nodos.
- **Áreas**: Unir áreas, Dividir área, Crear multipolígono (`⇧M`),
  Actualizar multipolígono.
- **Vías y puntos**: Dividir vía (`P`), Combinar vías (`C`), Invertir
  vía (`R`; se intercambian izquierda y derecha, adelante y atrás, y
  `oneway=-1` pasa a `oneway=yes`, con el tráfico como estaba), Extraer
  punto (`E`), Purgar (quita objetos de la capa sin borrarlos de OSM).
- **Fusionar con…**: transfiere las etiquetas del objeto seleccionado y
  su pertenencia a relaciones a otro objeto sobre el que haces clic en
  el mapa (`Esc` cancela), eliminando el original —muy útil cuando
  sustituyes un punto (por ejemplo, un refugio) por su contorno
  dibujado. Si la fusión cambia valores existentes, modifica el tipo o
  provoca nuevos avisos de validación, Mapache te pide confirmación
  antes. Puedes fusionar un punto suelto o una vía (no un nodo de una
  vía ni una relación) con cualquier objeto de destino. Cuando un punto
  que ya existía en openstreetmap.org se fusiona con un contorno recién
  dibujado, no se elimina: pasa a ser la esquina más cercana del
  contorno sin sus etiquetas, conservando así su historial en OSM.

Todas están disponibles en la columna de herramientas, el menú radial,
el menú **Herramientas** y la paleta de comandos (`Ctrl+K` / `⌘K`). Las
que tienen opciones ajustables se aplican al instante con los últimos
valores usados; junto a la columna de herramientas aparece un panel con
el nombre de la herramienta para ajustar sus parámetros y ver el
resultado en vivo.

## Relaciones

Bajo cada capa de datos en **Capas**, **Relaciones** muestra un árbol de
relaciones: haz clic para seleccionar una, doble clic para encuadrarla o
pulsa el botón de enfoque para aislarla en el mapa. Cuando son muchas y
de más de un tipo (Ruta de bus, Biblioteca…), se agrupan por tipo:
despliega un tipo para ver todas sus relaciones, también las que están
dentro de otra (una ruta aparece además bajo su ruta maestra). Al
filtrar, las coincidencias aparecen bajo su tipo.

### Inspeccionar y ordenar miembros

Al seleccionar una relación, sus miembros aparecen en el panel derecho.
Los puntos y las relaciones muestran su número (`ref`) antes del nombre,
así se ve si los hitos están en orden o si falta alguno. Una ruta sin
nombre muestra de dónde a dónde va (`from` y `to`). Deja el puntero sobre
un nombre para ver su ID y sus etiquetas.

- **Navegar y revisar**: haz clic en un miembro para marcarlo en la
  lista, haz clic en su posición en la línea de continuidad de la
  izquierda para acercar el mapa a él o haz doble clic para
  seleccionarlo. Los huecos se marcan en rojo (en naranja si la ruta
  continúa por una vía sin dividir ahí, con un botón para dividirla). En
  una ruta, cada hueco tiene además su propia fila, con su longitud,
  entre los dos miembros que separa: al hacer clic en ella el mapa se
  acerca al hueco, y sus botones ofrecen el arreglo (traer aquí el
  miembro que sigue, rellenarlo por las calles). Al
  pasar el puntero por cualquier extremo de un hueco se dibuja una línea
  roja discontinua en el mapa; al hacer clic en un aviso sobre la lista
  saltas al siguiente problema. Al hacer clic en una marca se abre su
  menú, con **Ir aquí** primero: acerca el mapa a lo que señala la
  marca aunque ya esté a la vista, y la línea discontinua de un hueco se
  queda hasta que haces clic en el mapa. Donde una ruta se divide en vías con el
  rol `forward` o `backward`, de ida por unas y de vuelta por otras, la
  línea muestra dos carriles que se separan y vuelven a juntarse; una vía
  que la ruta recorre en contra de su rol lleva una flecha naranja y un
  botón para cambiar el rol. En una superruta, cada ruta descargada es
  una fila de la línea, unida a las de al lado por donde empieza y
  termina; si tiene cortes propios lleva un anillo naranja, y al hacer
  clic en él puedes abrir esa ruta.
  Los miembros con el rol `alternative`, `excursion`, `approach` o
  `connection` se dibujan a la derecha, aparte de la línea principal:
  pueden salir de la ruta en cualquier punto, así que solo muestran un
  hueco (medido hasta el punto más cercano de la ruta) cuando nada los
  une a ella. Una alternativa unida solo por un extremo lleva una nota,
  no un aviso. Con el puntero sobre uno de estos miembros, unos puntos
  blancos en el mapa muestran dónde se une al resto de la ruta.
  Los lugares junto a la ruta no tienen que unirse a nada, así que la
  línea no los tiene en cuenta: paradas y andenes, y los miembros con
  roles como `parking`, `station`, `guidepost`, `information` o
  `trailhead`. Tampoco los puntos.
  Las vías que, seguidas en la lista, cierran juntas un anillo quedan
  unidas por un lazo a la derecha de la barra (una vía cerrada sola
  lleva un círculo). Una vía o ruta que no se une a ninguna de las de al
  lado es una línea corta sin flecha, porque no se sabe en qué sentido va.
- **Ordenar e invertir**: el icono **Ordenar** de la cabecera de
  Miembros ordena toda la relación, o haz clic derecho en un miembro
  para **Ordenar desde aquí** (mantiene fijos los anteriores y ordena el
  resto, útil cuando una ruta se cruza consigo misma). En una superruta,
  sus rutas descargadas se ordenan igual, cada una después de aquella
  desde la que sale. Las alternativas, excursiones, accesos y conexiones
  van después de la línea principal, en el orden que tenían. También se
  ordenan los puntos de una ruta de senderismo, un circuito deportivo o
  similar: el `start` primero, el `stop`, `end` o `finish` al final y,
  entre ellos, los de cada rol por su número (`ref`) si todos lo tienen o,
  si no, por su distancia a lo largo de la ruta, en el sentido en que
  están listadas sus vías cuando ya van una tras otra (también en un
  circuito cerrado). Se quedan como están si
  la ruta tiene huecos o si los números que tienen algunos no la siguen
  en ningún sentido. Las paradas de transporte público conservan su orden. El icono
  **Invertir**, a su lado, da la vuelta al
  orden manteniendo las paradas delante, cada posición de parada con su
  andén en el orden que tenían, y conservando los roles. Si
  faltan miembros por descargar, un icono de descarga amarillo con su
  número los descarga; en una superruta o una ruta maestra (route
  master), sus rutas llegan completas, con sus vías.
- **Editar varios miembros**: selecciona varios en la lista con `Mayús`
  (rango) o `Ctrl` / `⌘` (añadir o quitar); se resaltan en ámbar sobre
  el mapa. La barra superior permite subirlos o bajarlos, llevarlos al
  principio o al final, invertir su orden, asignarles un rol, acercar el
  mapa, seleccionarlos o eliminarlos. Con la lista enfocada, las flechas
  navegan (`Mayús` amplía la selección), `Alt` / `⌥` + flechas mueven
  los miembros seleccionados, `Ctrl+Alt` / `⌥⌘` + flechas los llevan al
  principio o al final, `Supr` los quita, `Intro` edita el rol y `Esc`
  limpia la selección. Un rol escrito en el campo de rol de uno de los
  seleccionados se aplica a todos.
- **Copiar y pegar miembros**: `Ctrl+C` / `⌘C` en la lista (o Copiar
  en el menú del clic derecho de un miembro) copia los miembros
  seleccionados con sus roles, también los que no están descargados. En
  otra relación, `Ctrl+V` / `⌘V` en su lista los pega debajo de los
  miembros seleccionados o, si no hay, al final; el menú del clic
  derecho de un miembro los pega arriba o abajo de él, y el botón de
  pegar junto a Miembros sirve aunque la relación aún no tenga ninguno.
  Se deshace en un solo paso.
- **Sugerencias de rol**: al entrar al campo de rol de un miembro
  aparece una lista de roles que se va acotando mientras escribes:
  primero los de relaciones parecidas en los datos (mismo `type` y mismo
  valor de la clave que nombra, como `route=hiking`), luego los del
  preset y después los más usados en taginfo para ese `type`. Haz clic
  en uno o elígelo con las flechas e `Intro`.
- **Arrastrar para reordenar**: arrastra cualquier miembro (o un grupo
  seleccionado) a su nueva posición; la lista se desplaza sola cerca de
  los bordes y `Esc` cancela.

### Añadir y construir relaciones sobre el mapa

- **Miembro de / Añadir a relación**: con uno o varios objetos
  seleccionados, **Miembro de** muestra a qué relaciones pertenecen (y
  cuántos objetos hay en cada una), `✕` los saca y `+` añade los que
  faltan. Al hacer clic en una relación se selecciona, y su lista de
  miembros baja hasta los objetos que tenías seleccionados, que quedan
  seleccionados en la lista. **Añadir a relación** sugiere las relaciones cercanas incluso
  antes de escribir e inserta las vías de ruta donde conectan.
- **Construir sobre el mapa**: activa el botón del puntero en la
  cabecera de **Miembros** para añadir objetos haciendo clic directamente
  en el mapa (hacer clic en uno que ya es miembro lo quita). Cada nuevo
  miembro entra detrás del que esté marcado en la lista (avanzando la
  marca con cada clic); si no hay ninguno marcado, las vías de ruta se
  insertan donde conectan y el resto al final. `Retroceso` deshace el
  último clic y `Intro` o `Esc` terminan. Con el módulo de transporte
  público activado, las rutas cuentan con su propio flujo dedicado.

## Modo enfocado e historial

- **Modo enfocado**: la cabecera del panel derecho muestra el tipo de la
  selección (**Varios tipos** si difieren) con su icono y, debajo, el
  nombre del objeto; una línea con su id, versión, estado y quién lo
  editó por última vez; cuántos objetos hay seleccionados y sus medidas
  (longitud, área y perímetro, o la latitud y longitud de un punto:
  arrastra cualquiera de lado para mover el punto poco a poco, diez
  veces más rápido con `Mayús`, y `Esc` mientras arrastras lo
  deja donde estaba; o haz doble clic para escribir: el punto se mueve
  al pulsar `Intro` y `Esc` deshace lo escrito; o pega un par en
  cualquiera de los dos; los botones que les siguen las intercambian,
  si vienen al revés, y las copian juntas). Haz clic en el botón de
  enfoque junto al tipo —o usa
  **Vista → Enfocar la selección**— para dejar en el mapa solo la
  selección. Mientras está activo, la parte superior del panel derecho
  indica cuántos objetos están enfocados, con botones para **Seleccionar
  todo** y **Salir del enfoque**.
- **Historial de ediciones** (panel izquierdo, pestaña del reloj): lista
  cada edición de esta sesión; haz clic en cualquier paso para retroceder
  o avanzar directamente hasta ese punto.
- **Historial en OSM (`H`)**: muestra todas las versiones del objeto
  seleccionado en openstreetmap.org.

La validación y la subida de cambios se explican en
[Comprobar y subir](checking-and-uploading.md).
