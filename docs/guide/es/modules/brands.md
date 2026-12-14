# Marcas (módulo)

[English](../../modules/brands.md) · Español

Etiqueta marcas, operadores, redes de transporte y banderas de forma
coherente con el [Name Suggestion Index](https://nsi.guide) (NSI).
Activa el módulo en **Ajustes → Módulos** (**Ajustes → Módulos →
Marcas** muestra el estado de la caché y permite actualizar el índice).
La primera vez, Mapache descarga el índice y lo guarda localmente para
usarlo sin conexión, manteniéndolo al día automáticamente.

## Usar el panel Marca

Cuando seleccionas un único objeto de un tipo compatible (un banco, un
supermercado, una cafetería, una gasolinera o una parada de autobús), el
panel **Marca** aparece en la barra lateral derecha:

- **Marca reconocida**: si `name`, `brand`, `operator` o `network`
  coincide con una entrada del NSI para ese tipo de lugar y esa zona, el
  panel muestra la entrada, su elemento de Wikidata y las etiquetas
  exactas que añadiría (`+`) o cambiaría (`~`). Haz clic en **Aplicar
  estas etiquetas** para aplicarlas todas de una vez.
- **No es esta marca**: para un lugar que solo comparte el nombre (un
  *Burger King* independiente). Escribe el elemento de Wikidata de la
  marca en `not:brand:wikidata` (y lo quita de `brand:wikidata` si
  estaba ahí), para que ni el panel ni el validador vuelvan a sugerirla,
  en Mapache o en otros editores. Los operadores, las redes y las
  banderas tienen la suya (`not:operator:wikidata`…). La entrada sigue
  en el buscador: si la eliges, se quita de la etiqueta `not:`.
- **Buscar marcas locales**: incluso en un objeto sin nombre (o si
  quieres cambiar de marca), puedes usar el buscador inferior para
  explorar y elegir entre las entradas del NSI correspondientes a ese
  tipo de lugar en tu zona. No se escribe nada hasta que haces clic.
  Elegir otra marca reemplaza la que tenía el objeto: se quitan las
  etiquetas de la marca anterior que la nueva no pone (también sus
  `brand:*`, aunque la marca anterior no esté en el NSI), así que nunca
  queda con etiquetas de dos marcas. Sus demás etiquetas (dirección,
  horario…) se mantienen.

Un lugar puede tener una entrada de cada tipo: una **marca** (lo que
dice el letrero), un **operador** (quien lo gestiona), una **red** (el
sistema de transporte al que pertenece una parada) y una **bandera** (en
un asta). Cuando su tipo de lugar tiene entradas de más de un tipo (una
clínica tiene marcas y operadores), el panel muestra un bloque para
cada uno, con su nombre como título, y elegir una entrada reemplaza solo
la de ese tipo. Haz clic en `X` junto a la reconocida para quitarla: se
van sus propias etiquetas (`brand` y `brand:*`, u `operator` y
`operator:*`…) y el nombre y todo lo demás se quedan.

El panel **Marca** permanece oculto cuando tienes varios objetos
seleccionados o cuando editas un mapa ficticio como OpenGeofiction
(donde las marcas del mundo real no aplican).

![Un banco seleccionado: el panel Marca reconoce su marca, con su elemento de Wikidata y otras marcas para elegir](../images/brands.jpg)

## Comprobación del validador

> [!TIP]
> La comprobación **Faltan las etiquetas de la marca** del validador
> detecta lugares cuyo nombre coincide con una entrada del NSI para esa
> zona y tipo, pero a los que les faltan etiquetas clave (como
> `brand:wikidata`). A diferencia de **Aplicar estas etiquetas** (que
> también actualiza valores distintos), la corrección rápida del
> validador solo añade las etiquetas que faltan y deja intactas las
> existentes.
