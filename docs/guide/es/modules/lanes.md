# Carriles (módulo)

[English](../../modules/lanes.md) · Español

Dibuja y etiqueta los carriles de una calle desde un esquema cenital:
número de carriles por sentido, flechas de giro, carriles bus y bici, y
estacionamiento. Actívalo en **Ajustes → Módulos**; al seleccionar una
calle o una vía ciclista aparecerá el panel **Carriles** en la barra lateral derecha.

![Una calle seleccionada: el panel Carriles con sus carriles por sentido y el mapa dibujándolos uno a uno, con carriles bus y flechas de giro](../images/lanes.jpg)

## En el panel Carriles

El esquema muestra la calle mirando en el sentido en que está dibujada
(el que indican sus flechas en el mapa):

- **Sentido único**: **Sí** o **No** (`oneway=yes`, `oneway=no`),
  sin cambiar el número de carriles. Al volverla de sentido único, los
  carriles que iban en contra y el carril central pasan a ir en su
  sentido, sin marcas propias (las suyas eran para el otro sentido), y
  se quita la línea central. Al volverla de doble sentido, cada carril
  conserva su sentido y sus marcas; los del otro sentido se agregan con
  su número. Una calle dibujada en contra de su tráfico (`oneway=-1`)
  aparece como **Sí**: Invertir vía la deja en `oneway=yes`, con el
  tráfico como estaba.
- **Número de carriles**: haz clic en las flechas laterales, arrastra el
  número horizontalmente o haz doble clic para escribirlo. En una calle
  de doble sentido los dos números van a los lados del panel, en el orden
  del diagrama: la flecha hacia arriba es a favor de la vía y la flecha hacia
  abajo en contra (a la izquierda donde se circula por la derecha). Una
  calle de doble sentido con un solo carril (`lanes=1`) lo comparte
  entre los dos sentidos, como lo entiende la wiki de OSM (una calle
  estrecha donde los conductores se cruzan): el esquema muestra un
  carril con flechas en ambos sentidos, y un carril más en cualquier
  sentido deja uno por sentido. Al bajar a un solo carril, el que queda
  también es compartido. Marca
  **Carril central de giro** para añadir un carril central compartido
  (`lanes:both_ways=1` con `turn:lanes:both_ways=left`, o `right` donde
  se circula por la izquierda). Las calles sin etiquetas de carriles
  tienen el diagrama rayado con **Agregar carriles** encima, que asigna
  lo habitual (dos en una calle de doble sentido, uno por sentido; uno
  en una de sentido único), y sus números muestran **sin indicar** hasta
  que asignas uno; al bajar a `0`,
  el número se quita de nuevo (Mapache nunca escribe `lanes=0`: una
  calle sin marcas se indica con **Marcas de carril**).
- **Atributos por carril**: **haz clic en un carril** para editar sus
  flechas de giro, marcarlo como carril bus, indicar qué otros vehículos
  pueden usarlo, fijar su anchura o permitir cambios de carril **A la
  izquierda** o **A la derecha**. Haz clic en **Toda la vía** (o de
  nuevo en el carril) para volver a los campos de la calle completa.
- **Carriles bici entre los demás**: `lanes` no cuenta los carriles
  bici, pero las etiquetas que van carril por carril sí (`lanes=3` con
  `turn:lanes=left|through|through|right` y
  `bicycle:lanes=no|no|designated|no`). El esquema y el mapa los
  muestran todos, el carril bici en verde y en su lugar, y el número
  sigue siendo 3. Si hay más carriles etiquetados uno por uno de los que
  dice `lanes` y nada lo explica, un aviso ofrece el otro número;
  mientras no elijas, editar un carril deja los dos como estaban.
- **Otras etiquetas por carril** (`destination:lanes`, `maxspeed:lanes`,
  `vehicle:lanes`…): siguen al número de carriles. Un carril nuevo queda
  sin valor en ellas y uno que quitas se lleva el suyo.
- **Marcas de carril**: si los carriles están pintados, **Sí** o **No**
  (No escribe `lane_markings=no`; Sí lo quita, porque lo habitual es que
  estén pintados, así que una calle que no dice `lane_markings=no`
  muestra Sí). Sin marcas, el número de carriles se mantiene, como
  cuántos vehículos caben lado a lado, y ni el esquema ni el mapa
  dibujan líneas entre carriles.
- **Línea central**: la línea entre los dos sentidos (`divider`):
  **Ninguna**, **Discontinua**, **Continua** o **Doble continua**. Solo
  en calles de doble sentido con más de un carril: una de sentido único,
  o un solo carril que comparten ambos sentidos, no tiene nada que
  separar.
- **Etiquetado incorrecto**: se muestra un aviso con sus correcciones,
  para que elijas: una línea central pintada con `lane_markings=no`
  (**Quitar la línea central** o **Los carriles están marcados**), un
  `divider` en una calle de sentido único o de un solo carril
  (**Quitar divider**) y `lanes=0` (la forma antigua de decir que no hay
  marcas, que la wiki considera un error: **Usar lane_markings=no**).
- **Ubicación**: **La vía va por** (`placement`), encima del esquema,
  alinea la línea central con los tramos contiguos. Unos triángulos
  sobre el esquema marcan los lugares por donde puede ir la vía (el
  centro de la calle y los bordes y el centro de cada carril); el
  relleno es por donde va, y al hacer clic en otro la vía pasa ahí.
- **Carriles bici y estacionamiento**: una lista para cada lado,
  izquierda y derecha a los lados del panel con el nombre en medio. El
  carril bici puede ser ninguno, pintado o segregado, con el sentido en
  que se circula debajo. El estacionamiento
  puede ser ninguno, en carril, en apartadero, a medias en el bordillo o
  sobre el bordillo, con debajo cómo se estacionan los coches, la
  restricción, la tarifa, el tiempo máximo y quién puede estacionar.
- **Cambiar carriles desde aquí**: divide la calle donde haces clic para
  que el tramo siguiente tenga sus propios carriles.
- **Vías ciclistas** independientes (`highway=cycleway`): también tienen
  el panel, con sus carriles en verde: sentido único o no, el número de
  carriles, las flechas, la anchura y los cambios de carril de cada uno,
  las marcas, la línea central y **Cambiar carriles desde aquí**. No
  aparece lo que solo tienen las calles (carriles bus, acceso de
  vehículos, carril central de giro, ubicación, carriles bici laterales
  y estacionamiento).
- **Ajustar bordillos a los bordes de la calle**: alinea los nodos
  `barrier=kerb` de los pasos peatonales de la calle con los bordes
  exteriores de los carriles dibujados.

El panel escribe las etiquetas estándar de OSM (`lanes`,
`lanes:forward|backward`, `turn:lanes`, `bus:lanes`,
`cycleway:left|right` y `parking:*`) y lee todas las variantes
habituales.

## Conexiones de carriles

Selecciona el nodo de una intersección donde confluyen calles con
carriles para abrir **Conexiones de carriles**, un diagrama con los
carriles numerados de cada acceso. Haz clic en la calle de entrada,
elige uno de sus carriles y después haz clic en los carriles de salida a
los que conecta; cada clic adicional alterna entre conectado, conectado
con cambio de carril y sin conexión. Esto escribe una relación
`type=connectivity`. Las calles deben terminar en la intersección: pulsa
**Dividir las calles aquí** para dividir cualquier vía que la atraviese.

## En el mapa

- **Dibujo de carriles (`V`)**: **Vista → Calles con sus carriles**
  (activado por defecto) dibuja las calles etiquetadas con su anchura
  real al acercarte, con marcas viales, flechas de giro, carriles bus en
  rojo, carriles bici en verde y geometría de intersecciones. También
  las vías ciclistas independientes (`highway=cycleway`) con los
  carriles etiquetados, como carriles bici que se reparten su `width`. Los
  carriles rectos muestran su flecha antes del final; los de giro la
  repiten aproximadamente cada 50 m (configurable) para ver dónde
  empieza el carril de giro. **Vista → Pasos de cebra** pinta encima los
  pasos peatonales marcados.
- **Calles que se ensanchan o se estrechan**: `width:start` y `width:end`
  dan la anchura de la calle en su primer y su último nodo (en el sentido
  de la vía), en lugar de `width` (y `width:carriageway`) en ese extremo.
  Entre ambos, la calle y cada carril se ensanchan o se estrechan
  poco a poco, y una intersección en cada extremo toma la anchura de ese
  extremo. Un extremo sin la suya mantiene `width`; `width:effective`, si
  está, vale para toda la vía.
- **Líneas de detención**: se dibujan donde los carriles entran en una
  intersección, y en semáforos, señales de stop o ceda el paso mapeados
  antes de ella (discontinua para ceda el paso). Mapache deduce a qué
  sentido de tráfico aplica la señal a partir de `direction` o
  `traffic_signals:direction`; si no existen, usa el sentido único de la
  vía o el sentido hacia una única intersección cercana. Si el sentido
  es ambiguo, no dibuja la línea.
- **Opacidad y atajo rápido**: ajusta **Opacidad** (del 20 al 100 %)
  para ver debajo las marcas de la ortofoto o seleccionar elementos bajo
  los carriles. Pulsa `V` (o ejecuta **Calles con sus carriles:
  mostrar/ocultar** en `Ctrl+K` / `⌘K`; personalizable en **Ajustes →
  Teclado y ratón**) para alternar la capa.

## Comprobaciones del validador

El módulo de carriles comprueba:

- Etiquetas por carril (`turn:lanes`, `bus:lanes`, `change:lanes`,
  `destination:lanes`, `maxspeed:lanes`, `vehicle:lanes`…) con otro
  número de carriles que el indicado, o que no coinciden entre sí. Puede
  haber más que en `lanes` si los que sobran son carriles que no usan
  los coches (carriles bici o de motos).
- Sumas de carriles por sentido que no coinciden con `lanes`.
- Valores desconocidos en flechas de giro.
- Claves direccionales usadas en vías de sentido único, o `turn:lanes`
  sin dirección en vías de doble sentido.
- Nodos de bordillo desalineados en pasos peatonales (con corrección de
  un clic para ajustarlos a los bordes de la calle).
- Etiquetas antiguas `parking:lane` (con migración de un clic a
  `parking:*`) y orientación de estacionamiento sin estacionamiento.

El pack Mapache (un pack por defecto, en **Ajustes > Packs**) revisa las
etiquetas de carriles según la wiki de OSM, con o sin el módulo:

- `lanes=0`, con corrección a `lane_markings=no`.
- Un número de carriles que no es entero (`lanes=1.5`, `lanes=none`).
- Una línea central pintada (`divider=dashed_line`, `solid_line`,
  `double_solid_line`) junto con `lane_markings=no`.
- `divider` en una calle de sentido único (glorietas y autopistas
  incluidas) o de un solo carril, con corrección para quitarlo.
- `oneway=-1`, como información: la wiki recomienda invertir la vía y
  etiquetar `oneway=yes`, que es lo que hace su corrección (Invertir vía).

## Ajustes

> [!TIP]
> La circulación por la derecha o por la izquierda se detecta
> automáticamente según el país, con prioridad para la etiqueta
> `driving_side` de cada calle. Puedes fijar un lado de circulación
> global en **Ajustes → Módulos → Carriles**.

En **Ajustes → Módulos → Carriles** también puedes configurar:

- **Distancia de detalle** (**Más cerca**, **Normal** o **Más lejos**;
  más lejos muestra más calles con carriles al alejar el mapa, a cambio
  de mayor trabajo de dibujo).
- **Repetición de flechas de giro** (activar/desactivar y distancia, de
  20 a 200 m).
- **Líneas de detención en tramo** junto a semáforos, stop y ceda el
  paso (las líneas de entrada a intersecciones siempre se dibujan).
- **Colores de carriles bus y bici**, para adaptarlos a la señalización
  local.
- **Líneas centrales**: **Según el lugar** (amarillas en casi toda
  América, Noruega y parte de Asia; blancas en el resto; donde el
  amarillo indica que no se puede rebasar, como en Japón, Australia o
  Argentina, amarillas en las vías con `overtaking=no`), o **Blanca** o
  **Amarilla** en todas partes.
