# Trazas GPS, fotos y notas

[English](../traces-photos-notes.md) · Español

Incorpora las trazas y fotos que tomaste sobre el terreno junto con las
notas que dejaron otros mapeadores, y guarda todo tu trabajo en un
archivo de sesión. Las fotos y las notas se añaden como capas desde
**Capas → Fotos y notas → +**.

## Trazas y fotos

- **Archivos GPX**: abre un archivo `.gpx` local con **Archivo → Abrir**
  (`Ctrl+O` / `⌘O`) o **Capas → Referencia → +** para cargarlo como capa
  de referencia. Usa **Convertir en datos** (clic derecho en la capa o
  desde la barra de una línea seleccionada) para copiar sus trazas y
  puntos a la capa de datos activa como vías y nodos simplificados,
  listos para etiquetar. Hazlo solo con fuentes cuya licencia permita
  incluirlas en OSM.
- **Tus trazas GPS en OpenStreetMap**: **Capas → Referencia → + → Tus
  trazas GPS…** lista las trazas que has subido a OSM (también las
  privadas); haz clic en **Abrir** para añadir una como capa de
  referencia. La primera vez, Mapache te pedirá volver a iniciar sesión
  para autorizar la lectura de tus trazas.
- **Trazas GPS en la vista**: en el mismo menú, carga todas las trazas
  públicas de OSM visibles en pantalla en una única capa de referencia.
  Las trazas identificables se dibujan como líneas; el resto aparece
  como puntos sueltos (OSM desordena sus puntos para proteger la
  privacidad), pero aun así muestran por dónde circula la gente.
  OpenStreetMap pronto las dará solo a quien haya iniciado sesión: si
  las rechaza, inicia sesión en **Ajustes > Servicios**.
- **Fotos de Panoramax** y **Fotos de Mapillary** (Mapillary funciona
  con el token propio de Mapache; si pones uno tuyo en **Ajustes >
  Servicios**, se usa ese): haz clic en cualquier punto para ver la
  foto. Si una fuente no carga, el motivo aparece bajo
  su capa hasta que se resuelva (abre la
  [ventana del registro](getting-started.md#cuando-algo-falla) desde el
  icono inferior izquierdo para ver la URL exacta y el error de red).
  Panoramax usa `api.panoramax.xyz` (el catálogo de todos los servidores
  Panoramax) por defecto; si tu red lo bloquea o prefieres otra
  instancia, indica otro servidor (como `explore.panoramax.fr`; puedes
  pegar directamente una URL del navegador) en **Ajustes → Servicios →
  Fotos a pie de calle**. También puedes dar la dirección completa de
  una API STAC, como `panoramax.ign.fr/api` o la `…/stac` de otro
  servidor: las fotos se buscan en esa dirección más `/search` (un
  servidor que no es Panoramax no tiene visor, así que sus fotos no
  tienen el enlace **Abrir en**). Si el servidor pide un token, ponlo
  en **Token de Panoramax**. Se envía como `Authorization: Bearer` solo
  a ese servidor, nunca a otros donde puedan guardarse sus imágenes.
- **Tus fotos…**: carga los archivos JPEG de una carpeta local,
  colocados en su posición GPS y orientados según su dirección.

![Fotos a pie de calle de Panoramax y notas de OSM como capas sobre los datos, dentro del grupo Fotos y notas](images/photos-notes.jpg)

## Notas OSM

La capa **Notas OSM** muestra las notas de la zona agrupadas en **Mis
notas**, **Abiertas** y **Resueltas**. Si has iniciado sesión con
permiso de notas, puedes comentarlas, resolverlas, reabrirlas y crear
notas nuevas (pulsa **N** o usa el botón de nota de la barra superior
mientras la capa esté visible).

Si no puedes resolver una nota, pulsa **Ocultar** en su ventana para
quitarla de en medio. Desaparece del mapa y pasa al grupo **Ocultas**,
solo para ti y también la próxima vez que abras Mapache. Para recuperarla,
pulsa **Volver a mostrar** (el ojo de su fila o el botón de su ventana).

## Sesiones

**Archivo → Guardar sesión…** y **Abrir sesión…** (o `Ctrl+O` / `⌘O`)
guardan todo tu espacio de trabajo en un solo archivo `.mapache`, como
el `.joz` de JOSM: todas las capas con sus ediciones pendientes, las
imágenes de fondo, la vista del mapa y los paneles abiertos (el
historial de deshacer no se guarda). **Archivo → Sesión nueva** empieza
desde cero.

El **autoguardado** copia cada minuto las ediciones sin guardar y te
permite recuperarlas si Mapache se cierra de forma inesperada. Los
archivos `.osc` se abren como ediciones pendientes listas para revisar y
subir.

Si sales de Mapache (`Ctrl+Q` / `⌘Q`, cerrando la ventana, desde el Dock
o al cerrar sesión) o inicias una sesión nueva con cambios sin guardar
ni subir, Mapache te pregunta cómo proceder: **Guardar** cada capa en su
archivo, **Guardar sesión…**, **Revisar y subir cambios…** o descartar
los cambios. Lo que guardaste en la sesión cuenta como guardado: no te
pregunta por eso hasta que vuelvas a editar. Si el sistema cierra Mapache de todos modos, las ediciones
se autoguardan una última vez y se ofrecen al volver a abrirlo.
