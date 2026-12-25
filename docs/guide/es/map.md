# El mapa: imágenes, estilos y ajustes

[English](../map.md) · Español

El mapa muestra tus datos de OSM sobre imágenes de fondo, con el estilo
que elijas y con filtros para ocultar lo que no necesitas mientras
editas.

## Imágenes de fondo

En **Capas → Añadir** tienes OpenStreetMap Carto, Esri World Imagery e
**Imágenes para esta zona…** (las fotos aéreas y mapas que cubren el
centro del mapa, ordenados de mayor a menor calidad). Puedes apilar
varias capas de imágenes, cada una con su propia opacidad.

- **Orden**: pasa el puntero sobre una capa de imágenes y usa sus
  flechas para subirla o bajarla. Para alternar entre dos capas (por
  ejemplo, una ortofoto antigua y una reciente), ejecuta **Rotar las
  capas de imágenes** desde la paleta de comandos para pasar la superior
  debajo de las demás.
- **Atenuar mapas basados en OSM**: los mapas dibujados a partir de OSM
  (como OpenStreetMap Carto) se atenúan automáticamente sobre las zonas
  descargadas para que tus datos destaquen con claridad (en un archivo
  sin zonas descargadas, sobre el recuadro que abarcan sus datos); las
  fotos aéreas no se modifican. Desactívalo en **Vista → Atenuar los mapas de
  OSM bajo los datos** (o en la pestaña **Vista**), y ajusta
  **Intensidad** en la pestaña **Vista** (del 10 al 90 %, por defecto
  60 %).
- **Desfase**: si una imagen no coincide con las trazas GPS o con los
  datos existentes, haz clic en su capa para ver su desfase, de hasta
  100 km en cada sentido. Los metros son los del terreno donde se puso
  el desfase, y la imagen sigue igual de desplazada vayas donde vayas
  en el mapa. Pulsa el botón de mover y arrastra la imagen
  en el mapa (tus datos no se mueven, y el botón derecho sigue moviendo
  el mapa): `Intro` la deja ahí y `Esc` la devuelve a su sitio. También
  puedes escribir los metros. El botón del marcador guarda el desfase
  con un nombre y muestra los que has guardado para esas imágenes, el
  más cercano primero: un desfase solo vale alrededor del lugar donde se
  midió, así que ninguno se aplica solo. El botón de las personas
  consulta la base de datos de desfases (*Imagery Offset Database*) con
  ajustes medidos cerca por otros mapeadores.
- **Claves de API**: Mapbox Satellite, Thunderforest, Bing Maps Aerial y
  Azure Maps requieren tu propia clave, que se configura en **Ajustes →
  Servicios → Claves de imágenes**.
- **Desde una URL…**: añade imágenes propias (el vuelo de un dron o una
  ortofoto municipal) a partir de una URL de teselas o WMS.
- **Sobrezoom**: si te acercas más allá del último nivel de zoom de una
  capa, Mapache amplía el nivel de zoom más cercano disponible.

Usa únicamente imágenes cuya licencia permita calcar datos para
OpenStreetMap.

## Vista y filtros

En la pestaña **Vista** (el icono del ojo en el panel izquierdo)
controlas qué se muestra en el mapa:

- **Filtros por consulta**: ocultan o atenúan los objetos que coinciden
  con una consulta de etiquetas (`building`, `-name`, `modified`).
  Mientras haya algún filtro activo, un icono de filtro en la esquina
  superior derecha del mapa muestra cuántos objetos deja fuera; al pasar el puntero ves qué
  filtros son, y al hacer clic se abre **Vista**.
  Shift+F desactiva todos los filtros y muestra todo, sin perderlos;
  vuelve a pulsarlo para activarlos de nuevo (o usa **Activos** junto a
  **Filtros**). Mientras están desactivados, el icono se ve gris y
  tachado.
- **Filtros rápidos**: aíslan categorías habituales como edificios,
  calles, **Solo cambios** o **Solo fixme**.
- **Niveles**: permiten ocultar plantas o niveles subterráneos (como una
  red de metro).
- **Superposiciones**: activan o desactivan **Iconos en los puntos**
  (visibles desde el zoom 17), las flechas de sentido único y el
  sombreado de las zonas sin descargar.
- **Sentido de las vías**: una vía seleccionada muestra flechas en el
  sentido en que está dibujada (al que se refieren `forward` y
  `backward`), incluso en calles de doble sentido. Las flechas de
  sentido único indican el sentido del tráfico.
- **Marcas de ángulo recto**: una vía cerrada seleccionada (un edificio
  o un área) marca con un cuadradito cada esquina de exactamente 90°,
  como las deja **Ortogonalizar** (dentro de la precisión centimétrica
  de las coordenadas de OSM). Se desactiva en **Vista** con **Mostrar
  los ángulos rectos de la vía seleccionada**.
- **Puntos con dirección**: un punto con dirección (`direction`,
  `camera:direction`, `light:direction`…) muestra un cono bajo su icono
  (o un abanico en rangos como `0-90`). En una señal de stop etiquetada
  con `direction=forward` sobre una calle, la señal afecta al tráfico
  que circula en el sentido en que está dibujada la vía, así que su cono
  apunta hacia ese tráfico que se aproxima (en sentido contrario a la
  vía; `backward` apunta al lado opuesto). Para definirla, usa la
  brújula del panel derecho (haz clic o arrastra; mantén `Mayús` para
  saltos de 45°) o pulsa el botón de mira y haz clic en el mapa hacia
  donde mira el punto.

**Vista → Wireframe** alterna entre la vista solo de geometría y el
estilo normal. Al alejar el mapa sobre muchos datos, los elementos
pequeños dejan de dibujarse para mantener la claridad, y un aviso abajo
a la izquierda indica qué se ha ocultado: en una ciudad grande, primero
los edificios, luego los caminos peatonales y después las calles
menores. Un pueblo, una ruta larga o unos pocos objetos en
[modo enfocado](editing.md#modo-enfocado-e-historial) se dibujan
completos a cualquier zoom. Los puntos siguen visibles en zonas poco
densas para que no parezcan vacías.

![La pestaña Vista: qué se muestra en el mapa, iconos por tipo, niveles y filtros rápidos](images/map-view-tab.jpg)

## Estilos y ajustes

Abre **Ajustes** con `Ctrl+,` / `⌘,`. La caja sobre sus secciones busca
un ajuste por su nombre y abre su página:

- **General** (**Ajustes → General**): elige entre tema oscuro o claro,
  cambia el idioma de la interfaz (**Ayúdanos a traducir Mapache**, bajo
  la lista de idiomas, explica cómo colaborar) y activa o desactiva el
  aviso azul en la parte superior del mapa que indica qué hace cada clic
  al dibujar, en el modo edificios o al usar herramientas de un módulo.
- **Teclado y ratón** (**Ajustes → Teclado y ratón**): configura qué
  hace arrastrar en vacío o el gesto con dos dedos, personaliza
  cualquier atajo (haz clic en él y pulsa las teclas nuevas) o cambia
  **Atajos al estilo de** entre Mapache y JOSM.
- **Servicios** (**Ajustes → Servicios**): gestiona tus cuentas de OSM,
  la instancia de Overpass y tus claves de imágenes.
- **Estilo del mapa e iconos de puntos** (**Ajustes → Mapa**): elige el
  estilo base (Oscuro, Claro, Wireframe o un archivo MapCSS propio), el
  fondo inicial y configura **Iconos de puntos** para cambiar u ocultar
  el icono de determinados puntos.
- **Estilos de pintura de JOSM** (**Ajustes → Mapa → Obtener estilos de
  JOSM…**): instala estilos de JOSM sobre el estilo principal; actívalos
  y ordénalos en **Capas de estilo**.
