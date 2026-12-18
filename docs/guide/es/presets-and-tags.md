# Preajustes y etiquetas

[English](../presets-and-tags.md) · Español

Los preajustes dan a cada tipo de elemento un nombre comprensible y un
formulario estructurado, para que puedas etiquetar una cafetería o una
parada de autobús sin memorizar sus claves. Todos los preajustes y
campos de iD vienen integrados en Mapache como un pack por defecto
(**Preajustes de iD**, en **Ajustes → Packs**).

## Preajustes

Haz clic en el nombre del tipo arriba del panel derecho (**Restaurante ▾**,
por ejemplo) para ver tus preajustes favoritos (marcados con estrella) y
los usados recientemente;
al escribir se filtran mostrando primero los favoritos. La estrella
junto a cualquier preajuste lo añade o lo quita de favoritos. Los
preajustes que solo aplican a otra geometría aparecen en gris para que
sepas por qué no puedes elegirlos (por ejemplo, *Edificación* solo sirve
para áreas, no para puntos).

Al seleccionar un nodo que forma parte de una línea o un área, Mapache
también sugiere elementos habituales en ese lugar (según los preajustes
de iD): torres y postes en una línea eléctrica, o una entrada en el muro
de una casa. Al escribir aparecen primero, así que escribir `t` en una
línea eléctrica coloca la torre arriba del todo. Si el nodo conecta
varias vías, salen antes los elementos sugeridos por más de ellas.

Algunos preajustes y campos solo corresponden a ciertos países (como una
*Blue Plaque* en Reino Unido e Irlanda, la escala de senderismo CAI en
Italia o las marcas de pasos peatonales en Alemania). Mapache los filtra
automáticamente según las fronteras de países que incluye. En un mapa de
otro mundo (OpenGeofiction) no hay países reales, así que siguen
disponibles todos los preajustes y se usan las variantes globales de
cada campo. Los campos también se adaptan a la geometría: la elevación
aparece en una cima, no en una ruta de senderismo.

![Búsqueda con Ctrl+K / ⌘K: el preajuste de panadería entre los resultados y, a la derecha, los campos de la tienda seleccionada](images/presets-search.jpg)

Los preajustes **Cruce peatonal marcado**, **Cruce peatonal sin marcar**
y **Cruce con semáforos** escriben `crossing:markings` y
`crossing:signals`. Los valores de `crossing=*` para esto están obsoletos
desde diciembre de 2026: los cruces que los tienen se siguen
reconociendo, y al elegir un tipo se sustituyen.

Los campos del formulario agilizan los casos de etiquetado más comunes:

- **Listas** (cocinas, formas de pago, combustibles…) que se añaden como
  fichas con **+ Añadir**, con las opciones en orden alfabético. Escribe
  para acotarlas y pulsa Intro para añadir la primera. Las listas de
  claves con un prefijo, como **Tipos de moneda** (`currency:EUR=yes`),
  ofrecen las que se usan en tus datos y en OpenStreetMap.
- **Nombres en varios idiomas** con el botón de **+** e idiomas a la derecha del nombre.
- **Campos de Wikidata** que buscan en vivo y muestran cada elemento por
  su nombre legible.
- **Campos de fecha** con un botón **Hoy**.
- **Direcciones** con las partes y el orden que se usan en el país del
  objeto: prefectura, distrito urbano y manzana en Japón; calle, número y
  unidad en España; los dos números de la casa en Chequia y Eslovaquia.
  Las partes que el objeto ya tiene (como `addr:suburb` en Berlín) siempre
  tienen su casilla. Al pasar el puntero por una casilla se ven su nombre
  y su clave. Si la dirección puede ir por la calle o por un lugar sin
  nombres de calle, la flecha junto a la casilla elige cuál se escribe
  (`addr:street` o `addr:place`). Esas casillas muestran los nombres que
  hay alrededor, del más cercano al más lejano: calles y plazas a menos de
  200 m, lugares (caseríos, barrios, islas) a menos de 1 km y los que usan
  las direcciones cercanas. Si eliges un lugar de la lista, se escribe en
  `addr:place`. **Ciudad** y **Código postal** muestran los de las
  direcciones a menos de 1 km y los de la zona donde está el objeto.
  Primero van los de la misma calle (**Misma calle**); aun así, comprueba
  el código postal, porque puede cambiar a lo largo de una calle. Solo se
  busca en los datos descargados.
- **ID de servicios externos** (una foto de Panoramax, una cuenta de
  Instagram) tienen un icono de enlace al final de su campo, y se avisa
  si el valor no parece válido. Las claves con varios valores
  (`panoramax=a;b`) muestran bajo el campo una pastilla por valor, que
  abre el suyo; las claves numeradas (`panoramax:1`, `panoramax:2`…)
  aparecen debajo con sus propios enlaces. Las claves sin campo propio
  muestran sus enlaces (**Abrir**) bajo su fila en la tabla de
  etiquetas.
- **Webs, correos y teléfonos** se abren desde el icono de enlace al
  final de su campo: la web en el navegador (`example.com` se abre como
  `https://example.com`), el correo en tu aplicación de correo y el
  teléfono en la aplicación de llamadas del sistema. Varios valores
  separados por `;` (`phone=+34 600 000 000;+34 911 000 000`) tienen
  cada uno su pastilla bajo el campo.
  Muchas otras claves muestran un enlace bajo su fila en la tabla de
  etiquetas (`wikipedia` a su artículo, `mapillary` a su imagen), igual
  que en osm.org y JOSM: proceden del pack por defecto **Enlaces de
  etiquetas (tag2link)** en **Ajustes → Packs**, que puedes desactivar
  cuando quieras. Solo se abren URL web, correos y teléfonos.

Haz clic en el título de cualquier sección del panel derecho (**Campos**,
**Etiquetas**, **Miembro de**, **Miembros** y los paneles de los
módulos) para plegarla o desplegarla. Arrastra el asa a la derecha del
título para reordenarlas; tu disposición se guarda automáticamente.

**Preajustes de JOSM**: los preajustes activos proceden de los packs
activados en **Ajustes → Packs** (los de iD por defecto) y se listan en
**Ajustes → Etiquetado → Preajustes**. Para cargar un archivo de
preajustes de JOSM (`.xml`, como los de su wiki), usa **Añadir un
archivo…** o el campo de URL en **Otros packs** dentro de **Ajustes →
Packs**. Mapache lo convierte y activa como un pack, conservando todos
los idiomas del archivo; ahí puedes desactivarlo o eliminarlo como
cualquier otro pack.

## Etiquetas y la wiki de etiquetas

![La ficha de la wiki de highway=residential: su estado, dónde se usa, cuánto se usa y con qué suele ir](images/tag-wiki.jpg)

- **Autocompletado y copiar/pegar**: las claves y valores se sugieren al
  escribir a partir de los datos cargados, taginfo (con recuentos de
  uso) y los preajustes activos. Usa `Ctrl+⇧+C` / `⇧⌘C` y
  `Ctrl+⇧+V` / `⇧⌘V` (o los botones en la cabecera de Etiquetas) para
  copiar y pegar etiquetas como líneas `clave=valor`. También puedes
  activar **Editar como texto** para editar líneas `clave=valor`
  directamente.
- **Colores de cambios de la sesión**: las etiquetas añadidas en esta
  sesión aparecen en verde y los valores modificados en naranja; pasa el
  puntero sobre una fila modificada para ver su valor anterior.
- **Etiquetas obsoletas**: se destacan sobre la tabla con un botón
  **Actualizar etiquetas** de un solo clic.
- **Wiki de etiquetas de OSM**: haz clic en el icono del libro en
  cualquier fila de etiqueta (o junto al nombre de un campo) para abrir
  su ficha de la wiki de OSM —descripción, estado, uso, geometrías
  válidas, etiquetas implícitas, etiquetas habituales y **Abrir en la
  wiki**—. Pulsar `Ctrl+K` / `⌘K` y escribir `highway=residential` abre
  la misma ficha.
- **Wiki sin conexión y privacidad**: en **Ajustes → Etiquetado → Ayuda
  al etiquetar** puedes desactivar las consultas en línea (el texto
  libre, como nombres o direcciones, nunca se envía) o pulsar
  **Descargar la wiki para usarla sin conexión**. Con la wiki local, la
  tabla también señala etiquetas implícitas y ofrece sugerencias en
  **Suele ir con** para añadirlas con un clic.
