# Comprobar y subir

[English](../checking-and-uploading.md) · Español

Mapache valida tus ediciones mientras trabajas y te muestra cada cambio
antes de subirlo. Por defecto, las subidas van al *servidor de
desarrollo* de OSM (un entorno de pruebas con pocos datos de ejemplo)
hasta que seleccionas openstreetmap.org en **Ajustes → Servicios**.
Cambia primero a openstreetmap.org cuando quieras editar datos reales de
tu zona.

## Problemas

La pestaña **Problemas** (`⚠` en el panel izquierdo) muestra los
problemas detectados en los objetos que has creado o modificado: vías
que se cruzan sin compartir nodo, etiquetas obsoletas, posibles erratas,
nodos duplicados, áreas sin cerrar, objetos sin etiquetas o valores que
no encajan con su campo (como un ID de foto de Panoramax no válido).

Las rutas que tocas (de senderismo, bici, autobús…) se comparan con
cómo estaban antes de tus ediciones. Si al mover, acortar o dividir una
vía, o al quitar o mover un miembro, dos de sus vías quedan separadas
donde antes se unían, la pestaña avisa con *Ruta cortada por tus
ediciones* e indica dónde: los metros de hueco entre las dos vías, una
vía que ahora empieza o termina a mitad de otra, o vías que ya no llevan
a ninguna parte. No se avisa de los huecos que la ruta ya tenía ni de
los miembros que no están descargados, porque es habitual que las rutas
estén mapeadas o descargadas a medias. Al deshacer la edición, el aviso
desaparece. La lista de miembros de la relación muestra todos los
cortes, viejos y nuevos, en su columna de continuidad. Una superruta
(una ruta larga hecha de rutas) se revisa igual, entre sus rutas: si una
ya no empieza donde termina la anterior, es un hueco. Una ruta con
`roundtrip=yes` cuyo regreso no llega al punto de partida recibe el
aviso *Ruta circular que no se cierra*, con la distancia entre sus dos
extremos; solo si la ruta está toda descargada y no tiene huecos, porque
un hueco ya lo explica. Si una ruta pasa por una vía cerrada para ella,
recibe el aviso *Ruta por una vía cerrada para ella*: una ruta ciclista
por una vía con `bicycle=no`, o con `access=no` y nada más concreto para
bicis; lo mismo para rutas a pie, a caballo o de autobús. Solo cuenta
`no` (`bicycle=dismount` o `private` no), y no donde el acceso cambia
según la hora o la época (`:conditional`).

También se revisan las restricciones de giro que tocas, o cuyas calles
tocas: que tengan `from`, `via` y `to`, y que las dos calles terminen en
el `via`, sea un cruce o una calle. Si borras una de sus calles, la
separas del cruce o haces que lo atraviese, la pestaña avisa con
*Restricción de giro rota por tus ediciones* y dice qué falla. Corrígela,
o bórrala si el giro ya no existe (las incompletas tienen un botón
**Eliminar**). Las que ya estaban mal reciben *Restricción de giro no
válida* o *Restricción de giro incompleta*. Son avisos; solo es un error
una restricción mal hecha que hayas creado tú. No se revisan las que
tienen miembros sin descargar.

Una ruta de una red de nodos (`network:type=node_network`: cruces
numerados, con una ruta de cada uno al siguiente) recibe el aviso *Ruta
de red de nodos que no termina en un nodo* cuando uno de sus extremos no
es un nodo de una red de su tipo: con `rwn_ref` o `rwn_name` si la ruta
es a pie (`network=rwn`), con `rcn_ref` o `rcn_name` si es ciclista,
etc. (también vale el de una red local, `lwn_ref`). Un cruce puede estar
dividido en varios nodos con el mismo número. Si la ruta pasa por más de
dos números distintos, el aviso es *Ruta de red de nodos que pasa por
más de dos nodos*. Ambos solo salen si la ruta está toda descargada y no
tiene huecos, y no en las rutas con `state=connection` o
`state=proposed`.

Haz clic en un problema para encuadrarlo en el mapa. **Corregir** lo
repara mediante una edición que puedes deshacer. El icono del ojo ignora
un aviso (con clic derecho puedes ignorar todos los de ese tipo o
desactivar su comprobación o la regla del pack de forma permanente); los
errores no se pueden ignorar. En **Ajustes → Validación** puedes ver lo
que has ignorado y volver a mostrar cada aviso. Cuando un mismo problema
se repite varias veces, se agrupa con su recuento y el módulo o pack de
origen, junto con un botón para seleccionarlos todos.

Un problema que afecta a una sola clave también aparece bajo su campo y
su etiqueta en el panel de propiedades al seleccionar el objeto, con su
corrección como botón: un valor que no encaja con su campo (una web o un
correo que no son una dirección), un teléfono o un horario no válidos,
la comprobación de un módulo sobre una etiqueta o la regla de un pack.
La clave sale de la propia regla: la que cambia su corrección, la que
dice que falta o la que revisa. El campo se resalta con el color del problema: amarillo si es un aviso,
rojo si es un error y gris si es una nota. Con un aviso o un error
también deja de mostrar su enlace **Abrir**. Ahí se muestra en
cualquier objeto que selecciones, lo hayas editado o no.

![La pestaña Problemas con una etiqueta obsoleta y, a su lado, el botón Corregir](images/issues.jpg)

## Revisar y subir

**Revisar y subir** (el botón de la nube, `Ctrl+⇧+U` / `⇧⌘U`) lista los
objetos creados, modificados y borrados, los resalta en el mapa, muestra
el resultado del validador (los errores impiden subir) y propone un
comentario para el conjunto de cambios. Bajo **Fuente**, sugiere las
imágenes de fondo que tuviste visibles mientras editabas (sin incluir
mapas dibujados a partir de OSM): haz clic en una para añadirla.
**Recientes**, bajo el comentario, la fuente y las etiquetas, ofrece los
últimos diez que usaste al subir a ese servidor; no se rellena nada
hasta que eliges uno.

- **Inspeccionar cambios**: pasa el puntero sobre un objeto modificado
  en **Revisar y subir** o en la pestaña **Cambios por subir** para ver
  en el mapa la diferencia exacta: su geometría anterior (en línea
  discontinua), los vértices añadidos (en verde), los eliminados (con
  una `✕` roja) y los desplazados (en naranja, con una línea desde su
  posición anterior).
- **Revertir un objeto**: la flecha a la derecha de su fila (aparece al
  pasar el puntero) lo deja como estaba al cargarlo, sin nada suyo por
  subir y sin deshacer lo que hiciste después. Aparece cuando solo
  cambiaron sus etiquetas o su posición (en una vía, sus etiquetas y los
  vértices sin etiquetas que se movieron) durante esta sesión: no en una
  vía a la que se le añadieron o quitaron vértices, una relación cuyos
  miembros cambiaron, objetos nuevos o borrados, ni en los cambios de
  una sesión recuperada. **Deshacer** devuelve el cambio.
- **Todos los cambios van juntos**: una subida envía todos los cambios
  pendientes de la capa, así una edición que tocó varios objetos (una
  división, una unión) nunca llega al mapa a medias. Para separar
  trabajos distintos en conjuntos de cambios distintos, sube al terminar
  cada uno.
- **Exportación `.osc`**: **Exportar .osc…** guarda los cambios en un archivo en
  lugar de subirlos. El archivo
  indica a qué servidor pertenecen sus objetos, así que al reabrirlo está
  listo para subirse allí. Un archivo de otro editor (o exportado por un
  Mapache anterior) no lo indica: usa **Comprobarlo con** (aquí, o en el
  menú de la capa en Capas) para verificar sus objetos y versiones en el
  servidor destino antes de subir.
  Hasta entonces, las descargas van a una capa nueva en lugar de a esa.
- **Ediciones automatizadas**: si 10 objetos o más se cambiaron de forma
  automática (con **Buscar y reemplazar en etiquetas**, una macro, las
  aceras generadas para muchas calles o un agente de IA), la ventana de
  revisión te lo indica y dice qué los cambió. Un edificio o una calle
  cuentan como un solo objeto, tengan los vértices que tengan. Si no
  comprobaste cada objeto, sigue el
  [código de conducta de ediciones automatizadas](https://wiki.openstreetmap.org/wiki/ES:Automated_Edits_code_of_conduct)
  de OSM. **Marcar como mecánico** añade `mechanical=yes` y una etiqueta
  `description` para enlazar la página de la wiki que la documenta. No
  se añade nada si no haces clic. Las sesiones recuperadas y las
  guardadas (`.mapache`) recuerdan qué cambios fueron automáticos; los
  archivos `.osm`, no. Consulta también
  [Automatización](automation.md).
- **Subidas interrumpidas**: si se corta la conexión y Mapache no puede
  confirmar si la subida llegó al servidor, bloquea nuevas subidas hasta
  que pulses **Volver a comprobar el conjunto de cambios**, evitando así
  duplicar objetos.
- **Límite de cambios por hora**: openstreetmap.org acepta un número
  limitado de cambios por hora de cada cuenta: 1000 si es nueva, y va
  subiendo hasta 100 000 durante la semana siguiente a la primera
  subida. La ventana de revisión te avisa si tus cambios no caben en lo
  que queda de esta hora y te dice cuándo cabrán. La cifra es
  aproximada: una cuenta bloqueada o denunciada alguna vez tiene menos.
  Si una subida llega al límite, se detiene y lo que no se subió queda pendiente. Deja la
  capa abierta y vuelve a subir al cabo de una hora. Las subidas de más
  de 1000 cambios van por partes, así que una parte puede estar ya en el
  mapa: con una cuenta nueva, sube a menudo y pocos cambios cada vez.
- **Área de un conjunto de cambios**: openstreetmap.org también limita
  el área que puede cubrir un conjunto de cambios. En una cuenta nueva,
  su ancho y su alto pueden sumar hasta 3 grados (unos 300 km), y el
  límite sube durante el primer mes. Sube las ediciones de un lugar
  antes de pasar a otro. Si se rechaza una subida por esto al añadir a
  un conjunto de cambios abierto, sube a uno nuevo. Si no, revierte las
  ediciones de uno de los lugares, o conserva la capa y súbela dentro de
  unos días.

### Conflictos al subir

Si otra persona modificó un objeto en el servidor después de que tú lo
descargaras, la subida se detiene y se abre el gestor de **Conflictos**.
Para cada objeto en conflicto, Mapache compara tu versión con la última
versión del servidor —etiquetas, geometría y miembros de relación— para
que elijas conservar tu versión, quedarte con la del servidor o combinar
cambios concretos antes de reintentar la subida.

![Revisar cambios: tres objetos nuevos, ningún problema detectado y el comentario propuesto para el conjunto de cambios](images/review.jpg)

## Cuentas y conjuntos de cambios

En **Ajustes → Servicios** aparecen todas tus cuentas en cualquier
servidor (por ejemplo, una cuenta personal y otra dedicada a
importaciones). Cada fila indica su servidor (el de desarrollo lleva la
etiqueta **Pruebas**) y si tiene la sesión iniciada. Para añadir una,
elige el servidor, escribe tu nombre de usuario y pulsa **Añadir
cuenta**; después haz clic en **Iniciar sesión…** para autorizarla en tu
navegador sin que tu contraseña pase por Mapache. **Cerrar sesión**
mantiene la cuenta en la lista; `✕` la elimina.

La cuenta seleccionada determina desde qué servidor se descarga y a cuál
se sube, y cambiar a openstreetmap.org pide confirmación. Si tienes más
de una cuenta activa en el mismo servidor, **Subir como** en **Revisar
y subir** elige con cuál enviar el conjunto de cambios.

Como el inicio de sesión usa la sesión abierta en tu navegador, si en
ese sitio tienes iniciada otra cuenta distinta, Mapache no la guarda y
muestra un enlace para cerrar sesión en la web y volver a intentarlo.

**Archivo → Tus conjuntos de cambios** muestra tus conjuntos de cambios
recientes para leer sus comentarios, responder, subir más cambios a uno
que siga abierto o cerrarlo.

## Packs

Los preajustes, enlaces de etiquetas, reglas de validación y perfiles de
ontología se distribuyen en **packs**, que gestionas en **Ajustes →
Packs** activando o desactivando cada uno:

- **Packs por defecto**: Mapache instala y mantiene actualizados cuatro
  packs automáticamente:
  - **Mapache**: comprobaciones propias de etiquetas (valores de color;
    teléfonos no separados por `;`, o un correo o una web en una clave
    de teléfono; etiquetas de carriles que la wiki de OSM considera
    errores, como `lanes=0`) y enlaces para `url` y `contact:email`.
  - **Preajustes de iD**: tipos de objeto, formularios y etiquetas
    obsoletas.
  - **Mapache para los preajustes de iD**: ampliaciones sobre los
    preajustes de iD, para claves múltiples y numeradas y para etiquetar
    los cruces con `crossing:markings` y `crossing:signals` (ejecuta
    dentro los de iD; si desactivas ambos, solo aparecerán los preajustes de otros
    packs).
  - **Enlaces de etiquetas (`tag2link`)**: enlaces clicables bajo los
    valores de etiqueta en la tabla de etiquetas.

  Mientras no se descargan, funcionan las copias integradas en Mapache.
  Puedes desactivarlos, pero no eliminarlos.
- **Instalar más packs**: añade packs desde el catálogo, desde una URL o
  desde un archivo local (**Añadir un archivo…**). Los packs instalados
  desde el catálogo empiezan desactivados para que puedas revisarlos;
  los archivos de reglas y de preajustes de JOSM se convierten y activan
  de inmediato. Si la licencia de un pack no es abierta, Mapache te
  pide confirmación antes de instalarlo. Un pack añadido desde un
  archivo local se reinstala automáticamente cada vez que guardas ese
  archivo. Las ontologías en OWL + SHACL o JSON Schema necesitan el
  módulo [Ontologías](modules/ontologies.md) para convertirse.
- **Personalizar un pack**: cada pack es una carpeta `packs/<id>/`
  dentro de la carpeta de ajustes de Mapache. Si editas sus archivos a
  mano, aparecerá marcado como **Editado** y el botón **Restaurar** lo
  devolverá a su estado original. Junto a cada pack, el botón de icono
  **Duplicar** crea una copia independiente a la que no afectan las
  actualizaciones (sustituyendo al original), mientras que el botón de
  icono **Extender** crea un pequeño pack encima para tus ajustes sin
  perder las actualizaciones del pack base.

Para crear tu propio pack, consulta
[`packs/README.md` (en inglés)](../../../packs/README.md).

## Tus propias reglas de validación

En **Ajustes → Validación** puedes activar o desactivar comprobaciones
integradas y cambiar su gravedad (**Error**, **Aviso**, **Información**
o **Por defecto**). Las comprobaciones de integridad estructural (vías
con menos de dos nodos, referencias a objetos borrados, multipolígonos
rotos o relaciones vacías) siempre permanecen activas. En **Reglas de
los packs** puedes desactivar o cambiar la gravedad de reglas de
cualquier pack activo; tus ajustes se guardan aparte para conservarlos
al actualizar el pack (**Ajustes → Packs** los cuenta bajo cada pack,
con **Descartar** para restablecerlos).

- **Reglas del validador de JOSM**: en **Otros packs** dentro de
  **Ajustes → Packs**, pulsa **Obtener las reglas de JOSM** para
  descargar sus comprobaciones de etiquetas como un pack local (**Reglas
  de JOSM**). **Añadir un archivo…** y el campo de URL hacen lo mismo
  con cualquier archivo MapCSS de JOSM (`.mapcss`). La mayoría se
  compilan como reglas sencillas; las que inspeccionan otros objetos o
  expresiones se ejecutan tal como las escribió JOSM y figuran en las
  notas del pack.
- **Mis reglas (sin escribir MapCSS)**: crea reglas en **Ajustes →
  Validación** indicando una consulta de etiquetas (como
  `highway -surface`), el mensaje a mostrar, su gravedad y, si quieres,
  una corrección (`surface=asphalt -surface:note`). **Probar con los
  datos** muestra al instante qué marcaría.
- **Mi MapCSS**: escribe directamente tus propias reglas en MapCSS.
  Todas tus reglas propias se guardan en un pack local llamado **Mis
  reglas**, que puedes activar o desactivar en bloque desde **Ajustes →
  Packs**.
