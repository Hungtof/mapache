# Acciones y herramientas MCP

[English](../actions-and-mcp.md) · Español

Todo lo que hace Mapache es una acción: los menús, los atajos,
`Ctrl+K` / `⌘K`, las macros, `mapache-cli` y los agentes de IA ejecutan
exactamente las mismas acciones. Esta página reúne las herramientas MCP
que ve un agente de IA y todas las acciones de la aplicación. Ejecuta
`mapache-cli describe <acción>` para ver sus parámetros al detalle. En
[Agentes de IA (MCP)](ai-agents.md) encontrarás el tutorial paso a paso
para Linux, Windows y macOS, y en [Automatización](automation.md) cómo
usar macros y scripts.

`Ctrl+K` / `⌘K` y los atajos de teclado omiten las acciones pensadas
solo para scripts: consultas que devuelven datos ya visibles en la
interfaz (*Obtener objetos*, *Resumen de los datos*, *Tus conjuntos de
cambios*…) y acciones cuyos parámetros definen directamente lo que
configuran (la cámara, las capas y las opciones de la vista 3D).

## Herramientas MCP

| Para | Herramientas |
| --- | --- |
| Ver y buscar | `get_view` (la vista, la selección, las capas), `search` (objetos, con la misma sintaxis que la app), `get_objects` (etiquetas y geometría) |
| Lugares y mapa | `find_place` (como `Ctrl+K` / `⌘K`), `download` (un área o un lugar: solo lo que queda dentro de su límite), `go_to`, `select`, `frame` (seleccionar y encuadrar) |
| Editar | `find_preset`, `apply_preset`, `set_tags`, `add_node`, `add_way`, `run_tool` (herramientas de edición: dividir, fusionar, ortogonalizar…), `undo` (solo sus propias ediciones) |
| Revisar | `validate`, `fix_issue`, `analyse` (el módulo de análisis), `changes` (lo que revisarás antes de subir) |
| Todo lo demás | `list_actions`, `describe_action` y `run_action`: acceso a cualquier acción de las de abajo |

Los agentes también pueden leer los preajustes (`mapache://preset/{id}`),
la documentación de etiquetas (`mapache://tag/{tag}`), las
comprobaciones del validador y los packs de ontología. Cada herramienta
describe su propio esquema al cliente MCP al conectarse.

## Qué puede ejecutar un agente

Con `run_action`, un agente puede ejecutar cualquier acción de esta
página dentro de estos límites:

- **Nunca sube cambios**: cualquier acción que escriba en OSM (`subida`,
  que abarca subir ediciones, crear o editar notas de OSM y comentar o
  cerrar conjuntos de cambios) se rechaza. Solo tú subes cambios, desde
  la aplicación.
- **Acceso a archivos y red**: las acciones que abren o guardan archivos
  o usan la red requieren permiso; Mapache te lo pregunta cuando hace
  falta (**Ajustes → Automatización**).
- **Deshacer limitado y seguridad de sesión**: un agente solo deshace y
  rehace sus propios pasos. No puede moverse por tu historial
  (`edit.history_go`), iniciar una sesión nueva (`session.reset`),
  fusionar capas (`layer.merge`) ni cerrar una capa con cambios sin
  guardar.
- **Confirmación en cambios masivos**: cualquier paso que modifique más
  de 500 objetos queda en espera hasta que lo apruebes.
- **Sin ventanas de la interfaz**: las ventanas de la app (**Ajustes**,
  **Revisar y subir**…) no son acciones, así que un agente no puede
  abrirlas.

## Acciones

Los parámetros opcionales aparecen entre `[corchetes]`. Los puntos
suspensivos (`…`) en **Parámetros** indican acciones de módulos con
esquemas más detallados: ejecuta `mapache-cli describe <acción>` (o
`describe_action` por MCP) para ver cada parámetro. **Accede a** indica
qué permisos necesita una acción además de los datos cargados
(`archivos`, `red` o `subida`). Las entradas de **Paneles** son las
acciones especializadas que aportan los módulos activados.

<!-- actions: written by a test from the actions themselves -->

### Archivo

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Abrir archivo | `file.open` | `path` | archivos |
| Sesión nueva | `session.reset` | [`force`] |  |
| Capa nueva | `file.new` | [`name`] |  |
| Guardar | `file.save` | [`path`] | archivos |
| Descargar área de OSM | `osm.download` | `bbox` [`new_layer`] [`server`] [`whole_relations`] [`relations_via`] | red |
| Descargar con una consulta | `osm.download_query` | `query` `bbox` [`new_layer`] [`server`] | red |
| Descargar datos de OSM dentro de un polígono | `osm.download_polygon` | [`polygon`] [`new_layer`] [`name`] [`server`] | red |
| Descargar datos de OSM a lo largo de una línea | `osm.download_along` | [`line`] [`width`] [`new_layer`] [`server`] | red |
| Exportar cambios (osmChange) | `file.export_changes` | `path` | archivos |
| Exportar como GeoJSON | `data.export_geojson` | `path` [`ids`] | archivos |
| Comprobar una subida dudosa | `osm.upload_check` | [`discard`] [`account`] | red, subida |
| Comprobar de qué servidor son los datos de un archivo | `osm.match_server` | [`server`] | red |
| Comprobar conflictos de subida | `osm.conflicts` |  | red |
| Listar conflictos de subida | `conflict.list` |  |  |
| Elegir una versión en un conflicto | `conflict.choose` | `index` `side` [`part`] |  |
| Aplicar las decisiones de conflictos | `conflict.apply` |  |  |
| Subir cambios | `osm.upload` | `comment` [`source`] [`review`] [`tags`] [`changeset`] [`keep_open`] [`account`] | red, subida |

### Capas

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Abrir capa de referencia | `reference.open` | `path` [`name`] [`task_url`] [`site`] | archivos |
| Cerrar capa de referencia | `reference.close` | `index` |  |
| Seleccionar elemento de referencia | `reference.select` | `layer` `feature` |  |
| Deseleccionar elemento de referencia | `reference.clear` |  |  |
| Activar capa | `layer.activate` | `index` |  |
| Fusionar capas | `layer.merge` | `from` [`into`] |  |
| Cerrar capa | `layer.close` | [`index`] |  |
| Renombrar capa | `layer.rename` | [`index`] `name` |  |
| Mostrar u ocultar capa | `layer.set_visible` | [`index`] [`visible`] |  |
| Renombrar capa de referencia | `reference.rename` | `index` `name` |  |
| Mostrar u ocultar capa de referencia | `reference.set_visible` | `index` [`visible`] |  |
| Convertir en datos | `reference.to_data` | [`index`] [`feature`] [`tolerance`] |  |

### Edición

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Deshacer | `edit.undo` |  |  |
| Rehacer | `edit.redo` |  |  |
| Ir a un paso del historial | `edit.history_go` | `done` |  |
| Ejecutar como un solo paso | `edit.batch` | `calls` [`name`] [`mechanical`] |  |
| Buscar y reemplazar en etiquetas | `tag.replace` | `find` `replace` [`key`] [`keys`] [`query`] [`ids`] [`all`] |  |
| Vista previa de buscar y reemplazar | `tag.replace_preview` | `find` `replace` |  |
| Cambiar las etiquetas de cada uno | `edit.set_tags_each` | `changes` [`name`] |  |
| Renombrar una clave | `edit.rename_key` | `from` `to` [`ids`] |  |
| Cambiar etiquetas | `edit.set_tags` | `tags` [`ids`] |  |
| Mover nodos a coordenadas | `edit.set_coords` | `coords` |  |
| Revertir | `edit.revert` | [`ids`] |  |
| Conectar nodo | `edit.connect_node` | `node` `to` [`between`] [`lat`] [`lon`] |  |
| Insertar nodo en vía | `edit.insert_node` | `way` `index` [`node`] [`lat`] [`lon`] |  |
| Quitar nodo de la vía | `edit.remove_node` | `way` `node` |  |
| Prolongar vía | `edit.extend_way` | `way` `nodes` [`at_start`] |  |
| Fusionar con | `edit.merge_into` | `target` [`ids`] [`force`] |  |
| Pegar etiquetas | `edit.paste_tags` | `text` [`ids`] |  |
| Copiar | `data.copy` |  |  |
| Pegar | `edit.paste` | [`at`] |  |
| Copiar etiquetas | `data.copy_tags` |  |  |
| Añadir a relación | `relation.add_member` | `relation` [`ids`] [`role`] [`roles`] [`index`] [`connect`] |  |
| Quitar miembro de relación | `relation.remove_member` | `relation` `index` |  |
| Cambiar rol de miembro | `relation.set_role` | `relation` `index` `role` |  |
| Mover miembro de relación | `relation.move_member` | `relation` `from` `to` |  |
| Poner rol a los miembros | `relation.set_roles` | `relation` `indices` `role` |  |
| Mover miembros de la relación un puesto | `relation.shift_members` | `relation` `indices` `by` |  |
| Invertir miembros de la relación | `relation.reverse_members` | `relation` [`indices`] |  |
| Mover miembros de la relación | `relation.move_members` | `relation` `indices` `to` |  |
| Añadir a la relación o quitar de ella | `relation.toggle_member` | `relation` `target` [`index`] |  |
| Quitar miembros de la relación | `relation.remove_members` | `relation` `indices` |  |
| Eliminar | `tool.delete` |  |  |
| Purgar | `tool.purge` |  |  |
| Fusionar con… | `tool.merge_into` |  |  |
| Duplicar | `tool.duplicate` | [`east`] [`north`] |  |
| Extraer punto | `tool.extract_point` |  |  |

### Dibujar

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Añadir punto | `draw.node` | `lat` `lon` [`tags`] |  |
| Añadir rectángulo | `draw.rectangle` | `a` `b` `c` [`a_node`] [`b_node`] [`a_on`] [`b_on`] [`extend`] [`tags`] |  |
| Añadir vía | `draw.way` | `nodes` [`closed`] [`tags`] |  |

### Selección

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Seleccionar | `selection.set` | `ids` |  |
| Añadir a la selección | `selection.add` | `ids` |  |
| Alternar selección | `selection.toggle` | `ids` |  |
| Deseleccionar | `selection.clear` |  |  |
| Selección anterior | `selection.back` |  |  |
| Selección siguiente | `selection.forward` |  |  |
| Seleccionar tramos conectados | `selection.connected` | [`ids`] |  |
| Selecciones recientes | `selection.history` |  |  |
| Volver a una selección reciente | `selection.restore` | `index` [`pinned`] [`add`] |  |
| Fijar selección | `selection.pin` | [`ids`] [`recent`] [`name`] |  |
| Selecciones fijadas | `selection.pins` |  |  |
| Renombrar selección fijada | `selection.rename_pin` | `index` `name` |  |
| Dejar de fijar selección | `selection.unpin` | `index` |  |
| Seleccionar dentro de un recuadro | `selection.box` | `bbox` [`add`] |  |
| Seleccionar dentro de una forma | `selection.polygon` | `polygon` [`add`] |  |
| Seleccionar por etiquetas | `selection.query` | `query` |  |

### Vista

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Buscar un lugar | `place.search` | `query` [`outline`] | red |
| Ir a un lugar | `view.go_to` | [`bbox`] [`lat`] [`lon`] |  |
| Estilo del mapa | `map.style` | `style` | archivos |
| Añadir filtro de vista | `filter.add` | `query` [`mode`] [`invert`] |  |
| Cambiar filtro de vista | `filter.set` | `index` [`enabled`] [`mode`] [`invert`] |  |
| Quitar filtro de vista | `filter.remove` | `index` |  |
| Quitar todos los filtros de vista | `filter.clear` |  |  |
| Filtros de vista: activar/desactivar | `filter.toggle` | [`on`] |  |
| Mostrar solo algunos objetos | `filter.only` | [`ids`] [`id`] |  |
| Listar filtros de vista | `filter.list` |  |  |
| Ocultar niveles | `filter.levels` | [`hidden`] |  |

### Datos

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Buscar por etiquetas | `data.query` | `query` [`limit`] |  |
| Obtener objetos | `data.get` | [`ids`] |  |
| Cambios pendientes | `data.changes` |  |  |
| Descargar miembros que faltan | `relation.download_members` | [`ids`] | red |
| Descargar objetos por id | `osm.download_object` | `ids` [`new_layer`] [`members`] [`levels`] [`referrers`] | red |
| Tus trazas GPS | `gpx.mine` | [`account`] | red |
| Abrir una de tus trazas GPS | `gpx.open` | `id` [`name`] [`account`] | red |
| Trazas GPS de una zona | `gpx.area` | `bbox` [`pages`] [`name`] | red |
| Tus conjuntos de cambios | `changeset.list` | [`limit`] [`oldest`] [`account`] | red |
| Un conjunto de cambios y su discusión | `changeset.get` | `id` | red |
| Cerrar un conjunto de cambios | `changeset.close` | `id` [`account`] | red, subida |
| Notas de una zona | `note.list` | `bbox` | red |
| Abrir una nota | `note.create` | `lat` `lon` `text` [`account`] | red, subida |
| Comentar una nota | `note.comment` | `id` `text` [`account`] | red, subida |
| Cerrar una nota | `note.close` | `id` [`text`] [`account`] | red, subida |
| Reabrir una nota | `note.reopen` | `id` [`text`] [`account`] | red, subida |
| Comentar un conjunto de cambios | `changeset.comment` | `id` `text` [`account`] | red, subida |
| Actualizar selección | `osm.update` | [`ids`] | red |
| Actualizar datos | `osm.update_areas` |  | red |
| Descargar vías y relaciones que lo usan | `osm.download_referrers` | [`ids`] | red |
| Ignorar un problema | `issue.ignore` | `index` [`all`] |  |
| Volver a mostrar los problemas ignorados | `issue.unignore` | [`key`] |  |
| Comprobaciones y reglas del validador | `validator.catalog` | [`pack`] |  |
| Activar o desactivar una comprobación o regla | `validator.set_enabled` | [`id`] [`pack`] [`rule`] `enabled` | archivos |
| Cambiar la gravedad de una comprobación o regla | `validator.set_severity` | [`id`] [`pack`] [`rule`] `severity` | archivos |
| Descartar mis cambios a un pack | `validator.discard_changes` | `pack` | archivos |
| Probar una regla con los datos | `validator.test_rule` | [`rule`] [`mapcss`] |  |
| Mis reglas | `validator.my_rules` |  |  |
| Guardar mis reglas | `validator.set_my_rules` | `rules` | archivos |
| Mi MapCSS | `validator.my_mapcss` |  |  |
| Guardar mi MapCSS | `validator.set_my_mapcss` | `mapcss` | archivos |
| Obtener las reglas del validador de JOSM | `validator.get_josm_rules` |  | red, archivos |
| Historial del objeto | `osm.history` | `id` [`server`] | red |
| Inspeccionar la selección | `data.inspect` |  |  |
| Copiar una propiedad de puntos de referencia a vías | `reference.transfer_tag` | `property` [`key`] [`layer`] [`match`] [`meters`] [`overwrite`] |  |
| Documentación de la etiqueta (sin conexión) | `tag.wiki_card` | `key` [`value`] [`lang`] |  |
| Descargar la wiki de OSM para usarla sin conexión | `tag.wiki_offline` | [`remove`] | red, archivos |
| Consultar una etiqueta en la wiki de OSM | `tag.wiki` | `key` [`value`] [`lang`] | red |
| Revisar cambios | `data.review` |  |  |
| Validar | `data.validate` | [`scope`] |  |
| Corregir problema | `issue.fix` | `index` |  |
| Resumen de los datos | `data.info` |  |  |

### Preajustes

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Packs de preajustes | `preset.packs` |  |  |
| Buscar preajustes | `preset.search` | `query` [`geometry`] [`limit`] |  |
| Preajuste | `preset.get` | `id` |  |
| Aplicar preajuste | `preset.apply` | `preset` [`ids`] |  |

### Packs

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Packs | `pack.list` |  |  |
| Pack | `pack.get` | `id` [`merged`] |  |
| Catálogo de packs | `pack.catalog` | [`refresh`] | red |
| Instalar un pack | `pack.install` | [`id`] [`url`] [`path`] [`format`] [`mapping`] [`accept_licence`] [`enable`] | archivos, red |
| Quitar un pack | `pack.remove` | `id` [`force`] | archivos |
| Restaurar un pack | `pack.restore` | `id` | archivos, red |
| Duplicar un pack | `pack.duplicate` | `id` [`new_id`] [`name`] | archivos |
| Extender un pack | `pack.extend` | `id` [`new_id`] [`name`] | archivos |
| Activar o desactivar un pack | `pack.enable` | `id` `on` | archivos |

### App

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Listar módulos | `module.list` |  |  |
| Activar o desactivar un módulo | `module.set` | `id` `enabled` |  |
| Listar acciones | `app.actions` |  |  |

### Vista 3D

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Abrir la vista 3D | `view3d.open` | [`at`] |  |
| Mover la cámara de la vista 3D | `view3d.camera` | [`yaw`] [`pitch`] [`dist`] [`target`] |  |
| Mostrar u ocultar capas 3D | `view3d.layers` | [`barriers`] [`buildings`] [`ground`] [`places`] [`railways`] [`roads`] [`trees`] [`water`] |  |
| Exportar la vista 3D | `view3d.export` | `path` [`format`] [`at`] [`reach`] [`layers`] [`below`] [`terrain`] | archivos, red (con `terrain`) |
| Elegir cómo dibuja la vista 3D | `view3d.mode` | `mode` |  |
| Opciones de la vista 3D | `view3d.options` | [`below`] [`follow`] [`guessed`] [`walk`] [`reach`] [`imagery`] [`terrain`] [`terrain_source`] [`select`] [`maximized`] |  |

### Formas

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Editar con precisión | `shapes.edit` | [`ids`] [`at`] [`rotation`] |  |
| Dibujo de precisión | `shapes.editor` | [`design`] |  |

### Análisis

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Analizar los datos | `analysis.summary` | [`area`] [`issues`] [`compare`] | archivos (con `compare`) |
| Cuadrícula de análisis | `analysis.grid` | `measure` [`zoom`] [`pack`] [`class`] [`profile`] [`area`] |  |
| Exportar el análisis | `analysis.export` | `path` [`format`] [`measure`] [`zoom`] [`pack`] [`class`] [`profile`] [`area`] | archivos |
| Huecos de cobertura | `analysis.coverage` | `heuristic` [`within`] [`layer`] [`query`] [`area`] |  |
| Objetos a los que les faltan claves | `analysis.missing` | `pack` `class` [`key`] [`area`] |  |

### Ontologías

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Exportar un pack como OWL | `ontology.export` | `id` [`path`] [`merged`] | archivos |
| Crear un pack de clases | `ontology.generate` | `source` | archivos |
| Clasificar con packs | `ontology.classify` | [`ids`] [`pack`] |  |
| Comprobar con packs | `ontology.check` | [`scope`] [`ids`] [`packs`] [`limit`] |  |

### Paneles

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Quitar objetos eliminados | `tool.drop_deleted` | `…` |  |
| Apuntar hacia | `tool.aim_direction` | `…` |  |
| Poner las etiquetas de una marca | `tool.brand_set` | `…` |  |
| Poner altura y tejado del edificio | `tool.building_set` | `…` |  |
| Dividir en casas | `tool.building_split_row` | [`parts`] `…` |  |
| A escuadra con la calle | `tool.building_align_street` | `…` |  |
| Crear una parte con su contorno | `tool.building_make_part` | `…` |  |
| Dividir en partes | `tool.building_split_parts` | `…` |  |
| Añadir una parte redonda | `tool.building_round_part` | [`radius`] [`sides`] `…` |  |
| Altura según sus partes | `tool.building_height_from_parts` | `…` |  |
| Mismas etiquetas 3D que el primero | `tool.building_copy_3d` | `…` |  |
| Agrupar en una relación de edificio | `tool.building_relation` | `…` |  |
| Crear partes con lo que queda | `tool.building_fill_parts` | `…` |  |
| Pegar etiquetas 3D | `tool.building_paste_3d` | `…` |  |
| Poner los carriles de una calle | `tool.lanes_set` | `…` |  |
| Cambiar carriles desde aquí | `tool.lanes_split` | `…` |  |
| Ajustar bordillos a los bordes de la calle | `tool.lanes_snap_kerbs` | `…` |  |
| Conectar carriles | `tool.lanes_connect` | `…` |  |
| Dividir las calles aquí | `tool.lanes_split_junction` | `…` |  |
| Cambiar el horario de apertura | `tool.hours_set` | `…` |  |
| Colocar una forma precisa | `tool.shape_place` | `…` |  |
| Aplicar formas precisas al mapa | `tool.shape_apply` | `…` |  |
| Cambiar la acera de una calle | `tool.sidewalk_set` | `…` |  |
| Modificar un paso peatonal | `tool.crossing_set` | `…` |  |
| Dibujar aparte la acera de una calle | `tool.sidewalk_draw` | `…` |  |
| Generar aceras | `tool.sidewalks_generate` | `…` |  |
| Desplazar una acera en paralelo | `tool.sidewalk_shift` | `…` |  |
| Poner una acera paralela a su calle | `tool.sidewalk_parallel` | `…` |  |
| Cambiar un giro | `tool.turn_set` | `…` |  |

### Transformación

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Mover | `tool.move` | [`east`] [`north`] |  |
| Rotar | `tool.rotate` | [`angle`] |  |
| Escalar | `tool.scale` | [`percent`] |  |
| Reflejar horizontalmente | `tool.mirror` | [`north_south`] |  |
| Reflejar verticalmente | `tool.mirror_vertical` |  |  |

### Geometría

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Alinear en línea | `tool.align_line` |  |  |
| Distribuir nodos | `tool.distribute` |  |  |
| Alinear en círculo | `tool.align_circle` |  |  |
| Crear círculo | `tool.create_circle` | [`nodes`] |  |
| Ortogonalizar | `tool.orthogonalize` |  |  |
| Redondear esquinas | `tool.round_corners` | [`radius`] [`nodes`] |  |
| Hacer perpendicular | `tool.perpendicular` |  |  |
| Simplificar vía | `tool.simplify_way` | [`tolerance`] |  |
| Invertir vía | `tool.reverse_way` |  |  |
| Vía paralela | `tool.parallel` | [`distance`] |  |
| Extruir | `tool.extrude` | [`distance`] |  |
| Unir partes | `tool.building_merge_parts` |  |  |
| Dividir en partes por una línea | `tool.building_split_line` |  |  |
| Dividir una acera por fachadas | `tool.sidewalk_split_facades` | [`reach`] [`min_length`] |  |

### Topología

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Dividir vía | `tool.split_way` |  |  |
| Combinar vías | `tool.combine_ways` |  |  |
| Fusionar nodos | `tool.merge_nodes` |  |  |
| Desconectar | `tool.unglue` |  |  |
| Unir áreas | `tool.join_areas` |  |  |
| Dividir área | `tool.split_area` |  |  |
| Unir en los cruces | `tool.join_crossings` |  |  |
| Prolongar hasta la siguiente vía | `tool.extend_way` | [`max`] |  |
| Recortar sobrante | `tool.trim_way` | [`max`] |  |
| Conectar extremos sueltos | `tool.connect_ends` | [`max`] |  |

### Relaciones

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Crear relación | `tool.create_relation` |  |  |
| Crear multipolígono | `tool.create_multipolygon` |  |  |
| Actualizar multipolígono | `tool.update_multipolygon` |  |  |
| Ordenar miembros | `tool.sort_members` |  |  |

### Transporte público

| Acción | id | Parámetros | Accede a |
| --- | --- | --- | --- |
| Nueva ruta | `tool.pt_new_route` | [`vehicle`] [`ref`] [`network`] [`operator`] [`colour`] |  |
| Ordenar miembros de la ruta | `tool.pt_sort_route` |  |  |
| Corregir roles de la ruta | `tool.pt_fix_roles` |  |  |
| Rellenar huecos de la ruta | `tool.pt_fill_gaps` |  |  |
| Extender ruta | `tool.pt_extend_route` |  |  |
| Invertir ruta | `tool.pt_reverse_route` |  |  |
| Crear línea | `tool.pt_create_master` |  |  |
| Crear ruta de vuelta | `tool.pt_create_return` |  |  |

<!-- actions end -->
