# Vista 3D (módulo)

[English](../../modules/3d-view.md) · Español

Recorre en 3D los datos de OSM a tu alrededor para revisar de un vistazo
alturas, tejados, anchuras y puentes. Actívala en **Ajustes → Módulos →
Vista 3D** y haz clic en el icono del cubo en la barra superior (o
ejecuta `Ctrl+K` / `⌘K` → **Vista 3D**). Es la misma ventana que abre el
módulo [Edificios](buildings.md).

![La vista 3D en modo Color: la Basílica del Pilar de Zaragoza con sus torres y cúpulas, las calles de alrededor y el Ebro](../images/3d-view.jpg)

## Qué muestra

La vista 3D dibuja la capa activa alrededor de su centro —1 km por
defecto (ajustable de 500 m a 3 km en el menú de distancia junto a
**Capas**; distancias mayores requieren una GPU más potente)—. El menú
**Capas** activa o desactiva Suelo, Agua, Calles, Vías de tren,
Barreras, Edificios (con tejados y partes si el módulo Edificios está
activado), Árboles y Lugares.

- **Imagen en el suelo**: proyecta las imágenes de fondo activas sobre
  el terreno.
- **Relieve** (desactivado por defecto porque descarga datos de
  elevación): sitúa todo sobre la elevación real; en España, **España:
  MDT del IGN** usa el modelo de terreno desnudo de mayor precisión del
  IGN.
- **Bajo tierra**: muestra túneles y plantas subterráneas.
- **Mostrar sin etiquetar**: tiñe de naranja los elementos dibujados con
  valores estimados por defecto (alturas de edificios o árboles,
  anchuras de calles o capas de puentes sin etiquetar) para detectar qué
  falta por mapear.

La vista es de solo lectura: los valores estimados nunca se escriben en
tus datos.

## Moverte por la escena

Arrastra para orbitar la escena, arrastra con el botón derecho (o con
`Mayús`) para desplazarte, usa la rueda para acercar o alejar y pulsa
`F` para encuadrar la selección.

- **Seleccionar** (activado por defecto): pasa el puntero por cualquier
  elemento para ver su nombre o haz clic para seleccionarlo.
- **Seguir al mapa**: sincroniza la vista 3D con el mapa 2D —mover el
  mapa 2D desplaza la vista 3D, y desplazarte o caminar en 3D mueve el
  mapa 2D.
- **Pasear**: coloca la cámara a la altura de los ojos (1,7 m); arrastra
  para mirar alrededor y usa `W A S D` para caminar (`Mayús` para ir más
  rápido).

Modos de visualización: **Sombreado** (volúmenes iluminados neutros),
**Color** (con los colores de fachadas, tejados y elementos) y
**Wireframe** (solo aristas de geometría).

## La ventana y la exportación

El botón de maximizar en su barra de título hace que ocupe toda la
ventana de Mapache. **Ventana propia** la separa en una ventana
independiente (útil en una segunda pantalla), donde también tienes
**Pantalla completa** y **A la ventana principal**.

**Exportar…** guarda la escena actual en un archivo `.glb` (glTF) u
`.obj` para abrirlo en programas 3D.
