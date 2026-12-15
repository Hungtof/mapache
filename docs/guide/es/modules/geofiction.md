# OpenGeofiction (módulo)

[English](../../modules/geofiction.md) · Español

> [!NOTE]
> **En fase inicial.** Este módulo ya funciona, pero sigue evolucionando
> y puede cambiar. Revisa sus ediciones con cuidado antes de subir.

[OpenGeofiction](https://opengeofiction.net) es un mundo ficticio
compartido que se mapea con las mismas herramientas que OpenStreetMap.
Este módulo permite editarlo desde Mapache manteniendo sus datos
estrictamente aislados de los de OpenStreetMap. Actívalo en **Ajustes →
Módulos → OpenGeofiction** (mientras está desactivado no aparece nada de
él).

## Activar el modo OpenGeofiction

Activar el módulo solo deja disponible OpenGeofiction. Para entrar en el
**modo OpenGeofiction**, abre **Ajustes → Servicios**, inicia sesión en
el apartado **OpenGeofiction** y elígelo como servidor en uso. Mapache
te pedirá confirmación y te indicará qué cambia:

- **Sesión nueva**: se cierran todas las capas abiertas y se vacían el
  portapapeles y el historial (si tienes cambios sin guardar, Mapache te
  pregunta qué hacer antes, igual que al salir). Cualquier autoguardado
  del otro modo se conserva para recuperarlo al volver.
- **Servidores propios**: descargas, subidas, notas, búsqueda de lugares
  y consultas Overpass se dirigen exclusivamente a OpenGeofiction.
- **Datos aislados**: no se abren archivos ni sesiones guardados desde
  OpenStreetMap, y se bloquean los enlaces de edición de otros sitios.
- **Funciones del mundo real desactivadas**: todo lo pensado para la
  Tierra se desactiva automáticamente (consulta
  [Conviene saber](#conviene-saber)).

Cada servidor conserva sus propios archivos recientes, descargas
recientes y opción «Seguir donde lo dejaste» en la ventana de inicio.
Mientras esté activo, verás el aviso **Modo OpenGeofiction** en la parte
superior de la ventana y la ventana de inicio confirmará adónde van las
subidas. Elige de nuevo el servidor de desarrollo u openstreetmap.org en
**Ajustes → Servicios** (o desactiva el módulo) para volver al modo
normal con una sesión nueva.

![Modo OpenGeofiction activo: insignia en la barra superior, imágenes de OpenGeofiction Carto y aviso en la ventana de inicio](../images/geofiction.jpg)

## Imágenes y enlaces de control remoto

- **Mapas de fondo**: OpenGeofiction Carto (por defecto) y
  OpenGeofiction Topo solo aparecen en la lista de imágenes en modo
  OpenGeofiction. Al cambiar de modo se cierran las imágenes de lugares
  reales y dejan de ofrecerse en los menús, el navegador de imágenes y
  los enlaces remotos; solo permanecen disponibles los mapas de
  OpenGeofiction y las URL personalizadas que añadas.
- **Descargar área**: solo ofrece OpenGeofiction mientras estás en su
  modo, y solo servidores de OpenStreetMap en modo normal.
- **Enlaces de edición**: los enlaces «Edit with Remote Control» de
  opengeofiction.net, su wiki y su overpass turbo cargan datos de
  OpenGeofiction. Al abrir uno en modo normal, Mapache pregunta antes si
  deseas pasar al modo OpenGeofiction; a la inversa, un enlace de OSM en
  modo OpenGeofiction pregunta si quieres volver al modo normal
  (manteniendo tu servidor de OSM configurado y cargando el enlace en su
  propia capa). Si el navegador no indica el sitio de origen, el enlace
  se asume de OpenGeofiction en modo OpenGeofiction, o Mapache te
  pregunta en modo normal. Con el módulo desactivado, los enlaces de
  OpenGeofiction solo indican que debes activarlo.

## Separación entre OpenGeofiction y OpenStreetMap

> [!IMPORTANT]
> Las normas de OpenGeofiction prohíben copiar datos de OpenStreetMap,
> geografía real o empresas y marcas reales en OpenGeofiction, y hacerlo
> puede conllevar el bloqueo de tu cuenta. Consulta sus
> [normas del sitio](https://wiki.opengeofiction.net/index.php/OpenGeofiction:Site_policies).

Mapache aplica una separación estricta entre ambos mundos:

- Cada capa recuerda su servidor de origen y nunca puede subirse al otro
  mundo, ni siquiera los objetos dibujados desde cero en ella.
- Los objetos copiados de un mundo no pueden pegarse en una capa del
  otro; pegarlos en una capa nueva vincula esa capa a su mapa de origen.
- Un servidor Overpass saturado nunca desvía la consulta al Overpass del
  otro mundo.

Lo que Mapache no puede inspeccionar queda bajo tu responsabilidad:
texto pegado desde otros programas, archivos sin metadatos de servidor e
importaciones externas. Ten en cuenta que un archivo `.osm` guardado
desde OpenGeofiction solo conserva su servidor para Mapache; otro editor
como JOSM podría ofrecer subirlo al servidor que tenga configurado.

## Conviene saber

- **Funciones del mundo real desactivadas**: en modo OpenGeofiction,
  Ajustes oculta las opciones de la Tierra (instancias de Overpass de
  OSM, claves de imágenes y fotos a pie de calle) y se desactivan el
  módulo de Marcas y sus comprobaciones, las consultas y comprobaciones
  de Wikidata (su campo actúa como texto simple), las fotos a pie de
  calle, el relieve de la vista 3D (el terreno se dibuja plano) y las
  imágenes terrestres. Se circula por la derecha salvo que una vía
  indique `driving_side` o lo fijes en **Ajustes → Módulos → Carriles**,
  y las líneas centrales son blancas salvo que ahí elijas amarillas.
- **Registro OAuth**: iniciar sesión requiere que la compilación incluya
  un ID de cliente OAuth para OpenGeofiction (las versiones oficiales lo
  incluyen; las compilaciones propias avisan si falta).
- **Trazas GPS**: el inicio de sesión de OpenGeofiction no permite a las
  aplicaciones leer tus trazas privadas, así que **Tus trazas GPS…** no
  está disponible allí.
- **Actualización de búsquedas**: el índice de búsqueda de lugares de
  OpenGeofiction se actualiza semanalmente, por lo que los nombres
  nuevos pueden tardar unos días en aparecer.
