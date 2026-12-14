# Aceras (módulo)

[English](../../modules/sidewalks.md) · Español

Mapea aceras, pasos peatonales y bordillos, ya sea como etiquetas en la
calle o trazados como vías peatonales independientes. Activa el módulo
en **Ajustes → Módulos** (en **Ajustes → Módulos → Aceras** puedes
ajustar las anchuras por defecto usadas en calles sin etiquetas `width`
ni `lanes`).

## Las aceras de una calle

Selecciona una calle para abrir el panel **Aceras** con la sección
transversal mirando en el sentido de la vía (según sus flechas en el
mapa). Haz clic en el lado izquierdo, el derecho o la calzada (para
ambos) e indica si tiene acera (**Acera** / **Ninguna** / **Dibujada
aparte** / **Desconocido**), así como su superficie, anchura y estado.
Esto escribe `sidewalk:both|left|right` junto con `:surface`, `:width` y
`:smoothness`.

Cuando un lado tiene la acera trazada por separado, el panel lista las
vías de acera que discurren junto a ese lado; haz clic en cualquiera
para seleccionarla. Debajo de cada una verás los avisos de este módulo
y, con el módulo [Ontologías](ontologies.md) activado, las claves
adicionales que esperan los packs activos (como la falta de `surface` o
un paso peatonal sin unir).

**Crear vía de acera** dibuja una vía `footway=sidewalk` a la
**Distancia a la calle** y **Distancia a los edificios** que elijas
(pasar el puntero sobre los controles o el botón previsualiza el trazado
en el mapa). Marca **Con pasos peatonales sobre las calles** para crear
también pasos peatonales en los cruces, dejando su tipo pendiente para
que lo revises.

![Una calle seleccionada: el panel Aceras con la acera de cada lado y el diagrama de los pasos peatonales](../images/sidewalks.jpg)

## Pasos peatonales

Selecciona una intersección de calles (o un paso peatonal existente) y
**Pasos peatonales** mostrará cada calle con su paso. Elige uno e indica
su tipo (**Ninguno** / **Sin marcar** / **Marcado** / **Semáforo**), sus
marcas, sus bordillos y si tiene pavimento táctil. Un paso nuevo se
dibuja como una vía `footway=crossing` atravesando la calzada, con nodos
`barrier=kerb` en ambos bordillos.

El tipo se etiqueta con `crossing:markings` y `crossing:signals`: **Sin
marcar** es `no` en las dos, **Marcado** lleva marcas y no semáforo, y
**Semáforo** es `crossing:signals=yes`, con las marcas indicadas aparte.
Los pasos nuevos no llevan `crossing=*`, cuyos valores para esto están
obsoletos desde diciembre de 2026. Si un paso ya la tiene, se conserva y
solo cambia cuando contradice el tipo que elijas.

## Editar una acera trazada por separado

Selecciona una acera trazada por separado para abrir el panel **Acera**,
que muestra su distancia respecto a la calle y ofrece tres herramientas
geométricas que conservan las conexiones con pasos peatonales y
senderos:

- **Mover libremente**: haz clic en el mapa para desplazar lateralmente
  toda la acera hasta pasar por ese punto, deslizando con ella los pasos
  peatonales y senderos conectados.
- **Paralela a la calle**: iguala la separación de toda la acera con la
  calle usando la distancia de su punto más cercano.
- **Dividir por fachadas**: divide la acera en un tramo por cada fachada
  contigua (útil cuando la superficie o la anchura cambian a lo largo de
  la manzana).

## Muchas calles a la vez

Selecciona varias calles (`Mayús` + arrastrar un recuadro) y pulsa
**Crear vías de acera** para generar aceras en cada lado no etiquetado
con `no`, pasos peatonales en las intersecciones y esquinas conectadas:
una red peatonal completa en un solo paso deshacible. Los pasos
generados empiezan sin tipo definido para que revises cada uno.

Generar las aceras de muchas calles cuenta como edición automatizada si
no compruebas cada una, así que el panel y **Revisar y subir** te lo
recuerdan ([Comprobar y subir](../checking-and-uploading.md)).

## Consejos

- **Vista → Colorear aceras por superficie** pinta las aceras y pasos
  peatonales según su valor de `surface` (en magenta destacan las vías
  que aún no tienen superficie mapeada). Las nuevas conservan el resaltado
  de **Resaltar objetos nuevos**, con el color de su superficie alrededor.
- Con una capa de fotos a pie de calle activa, el panel de la calle
  lista las fotos de Mapillary y Panoramax a menos de 20 m para
  comprobar superficies y bordillos sobre el terreno.
- Las comprobaciones avisan de pasos peatonales de tipo desconocido o
  sin nodos de bordillo, `kerb=*` etiquetado en vías en lugar de nodos,
  extremos desconectados y aceras o pasos sin `surface`.
- Puedes cargar predicciones externas de superficie (como puntos
  GeoJSON con una propiedad `surface` generados por un clasificador de
  IA como Deep Pavements) como capa de referencia: haz clic en su fila
  en **Capas** para copiar `surface` a las aceras cercanas sin
  superficie.
