# Dibujo de precisión (módulo)

[English](../../modules/precision-shapes.md) · Español

Diseña áreas sobre una cuadrícula en metros —lados exactos, vértices
alineados, simetría y huecos— y colócalas después en el mapa. Activa el
módulo en **Ajustes → Módulos** y pulsa el icono de la brújula en la
barra superior (o ejecuta `Ctrl+K` / `⌘K` → **Dibujo de precisión**).
Cada vez que se abre empieza de cero, con las áreas seleccionadas o con
un diseño vacío (al cerrarla se descarta el diseño que tenía).

![La ventana Dibujo de precisión con un edificio abierto desde el mapa: sus lados y ángulos medidos, y su tamaño y giro en números](../images/precision-shapes.jpg)

## Dibujar

- **Crear formas**: añade un rectángulo de `A × B`, un polígono regular
  de `N` lados o dibuja una forma vértice a vértice, con huecos
  interiores si hace falta (como un patio); `Esc` termina el dibujo (no
  cierra esta ventana). Un mismo diseño puede combinar varias formas.
- **Formas**: las formas del diseño aparecen en una lista, como capas.
  Haz clic en una para elegirla; el ojo la oculta en la ventana mientras
  trabajas con las demás (se coloca igual) y × la quita.
- **Vértices exactos**: haz clic en cualquier vértice para introducir
  sus coordenadas, la longitud del lado siguiente y su ángulo interior
  (`⇧`+clic lo añade a la selección); haz doble clic sobre un lado
  para insertar un vértice nuevo. Arrastra con el botón derecho para
  mover el plano.
- **Alinear y transformar**: selecciona varios vértices y usa las
  herramientas de la columna en la esquina superior izquierda del dibujo:
  **Nivelar** (alinear en horizontal), **Aplomar** (alinear en vertical)
  o **Repartir** (espaciar por igual); **Reflejar** voltea la forma
  activa. Al pasar el puntero sobre una herramienta, el dibujo muestra
  con línea discontinua lo que haría. También puedes ajustar
  numéricamente la posición, tamaño, giro e inclinación de toda la
  forma, medidos desde su ancla: el punto elegido en el cuadrito junto
  a X e Y, que se marca en la forma mientras el puntero está sobre él.
- **Guías y ejes**: la barra sobre el dibujo activa **Ajustar** (imán:
  los vértices se ajustan a la cuadrícula, con el paso que elijas en
  **Cuadrícula y simetría**; al alejar la vista, la cuadrícula dibujada
  y el ajuste son cinco o más veces más gruesos, como indica la esquina
  inferior izquierda del dibujo) y **Cotas** (regla: longitudes, ángulos y
  dimensiones generales de la forma elegida); **Simetría** mueve vértices simétricos a la
  vez; **Ejes**
  gira los ejes de trabajo (al abrir un edificio existente desde el
  mapa, los ejes se alinean automáticamente con su lado mayor).

La columna de la derecha está hecha de paneles. La (i) junto al título
de cada panel explica para qué sirve, y el asa de su derecha permite
arrastrarlo hacia arriba o hacia abajo para cambiarlo de lugar; el
orden se conserva.

La ventana tiene su propio historial de deshacer (`Ctrl+Z` / `⌘Z` y
`Ctrl+⇧+Z` / `⇧⌘Z` mientras el puntero esté sobre ella).

## Calcar

**Imagen de fondo** muestra las imágenes actuales del mapa bajo el plano de
trabajo, y **Foto…** carga un plano o croquis propio. Usa **Calibrar**
para escalar la foto a partir de dos puntos cuya distancia real
conoces.

## Colocar y editar áreas en el mapa

**Colocar con un clic en el mapa** o **Colocar en el centro del mapa**
insertan cada forma como una vía cerrada sin etiquetas (o como un
multipolígono si tiene huecos); después elige su preajuste y etiquetas.
Con el puntero sobre un botón de Colocar, el mapa muestra con línea
discontinua dónde quedaría el diseño; al colocar con un clic, el
contorno sigue al puntero hasta que haces clic.

También puedes perfeccionar áreas que ya están en el mapa: selecciona
vías cerradas o multipolígonos y pulsa el icono de la brújula para
abrirlos aquí. **Aplicar de nuevo al mapa** vuelca tus cambios sobre
esos mismos objetos en un solo paso deshacible conservando todas sus
etiquetas. **Convertir en diseño nuevo** lo desvincula de los objetos
originales para poder colocarlo como una forma nueva.

> [!TIP]
> No se puede añadir un hueco directamente a un área mapeada como una
> sola vía cerrada; conviértela primero en multipolígono (o desvincúlala
> como diseño nuevo para que Mapache cree un multipolígono al
> colocarla).
