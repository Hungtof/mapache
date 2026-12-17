# Transporte público (módulo)

[English](../../modules/public-transport.md) · Español

> [!NOTE]
> **En fase inicial.** Este módulo ya funciona, pero sigue evolucionando
> y puede cambiar. Revisa siempre sus ediciones antes de subir los
> cambios.

Crea, inspecciona y valida rutas de transporte público según el esquema
PTv2 (`public_transport:version=2`) para autobús, trolebús, minibús,
taxi compartido, tranvía, tren, metro, tren ligero, monorraíl y ferri.
Activa el módulo en **Ajustes → Módulos**; sus herramientas están en
**Herramientas → Transporte público**, y sus paneles aparecen al
seleccionar una ruta, una línea (`route_master`) o un área de parada.

En PTv2, cada sentido o variante es una relación `type=route` con sus
paradas (`stop` sobre la calzada o vía férrea y `platform` donde esperan
los pasajeros) seguidas de las vías ordenadas, y una relación
`type=route_master` agrupa todos los sentidos y variantes de una misma
línea. Descarga antes todos los miembros de la ruta (con **Descargar
objetos** o **Descargar vías y relaciones que lo usan**) para que el
trazado y la validación vean la línea completa.

## Crear y editar rutas

- **Nueva ruta** (también en el menú radial de una parada): crea una
  ruta PTv2 mediante un breve formulario de vehículo, número (`ref`),
  red, operador y color, y abre **Editar en el mapa**.
- **Editar en el mapa**: haz clic en las paradas o andenes en orden de
  recorrido y Mapache traza la ruta por las calles o vías aptas para ese
  vehículo; haz clic en una calle junto a la ruta para desviarla por
  ahí. `Retroceso` deshace el último clic, y `Intro` o `Esc` terminan.
- **Nombres**: la primera y la última parada rellenan `from` y `to`.
  Mapache no escribe `name`: es para las rutas que de verdad tienen
  nombre, no para `Bus 7: Uno → Dos`, que ya lo dicen `ref`, `from` y
  `to`. Si la ruta ya tiene un nombre de ese tipo, se conserva y cambia
  con las paradas de los extremos y con **Invertir**, para que no quede
  mal. Las rutas sin nombre se muestran con su número y su recorrido
  (`7 · Uno → Dos`).
- **Panel de ruta**: resume la continuidad (vías conectadas, paradas en
  orden, roles válidos y respeto de sentidos únicos), lista **Paradas**
  y **Vías**, y muestra en el mapa flechas de sentido, paradas numeradas
  y huecos en rojo.
- **Herramientas de ruta**: **Rellenar huecos** cierra cortes por el
  camino más corto permitido para el vehículo; **Invertir** da la vuelta
  a la ruta; **Ordenar miembros** y **Corregir roles de la ruta**
  ordenan y limpian los miembros.
- **Líneas (`type=route_master`)**: muestra las rutas que agrupa y si
  sus datos coinciden. **Crear línea** crea una `route_master` a partir
  de las rutas seleccionadas; **Crear ruta de vuelta** duplica una ruta
  en sentido contrario y la añade a la línea.
- **Áreas de parada (`public_transport=stop_area`)**: muestra sus
  paradas, andenes y todas las rutas que paran ahí. Un miembro que
  aparece dos veces, aquí o en un grupo de áreas de parada, se marca
  como error: **Quitar las copias sobrantes** deja una, la que tiene rol
  antes que la que no lo tiene. Si las copias tienen roles distintos,
  quita tú la incorrecta.

![Una ruta de autobús seleccionada: sus paradas numeradas en el mapa, y sus comprobaciones y paradas en el panel](../images/public-transport.jpg)

## Comprobaciones del validador

El validador revisa relaciones PTv2 en busca de huecos, infracciones de
sentido único, vías por las que no puede circular ese vehículo, paradas
en orden incorrecto o fuera de la ruta, roles de miembro no válidos,
etiquetas obligatorias o `public_transport:version` ausentes, rutas sin
`route_master`, discrepancias en una `route_master`, relaciones
`stop_area` incompletas y áreas de parada o grupos con un miembro
repetido. Las rutas PTv1 anteriores no se tocan.
