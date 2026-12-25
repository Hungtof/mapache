# Actions and MCP tools

English · [Español](es/actions-and-mcp.md)

Everything Mapache does is an action: menus, shortcuts, `Ctrl+K` / `⌘K`,
macros, `mapache-cli`, and AI agents all invoke the same set of actions.
This page lists the high-level MCP tools an AI agent sees, followed by
every action in the app. Run `mapache-cli describe <action>` for full
parameter details. See [AI agents (MCP)](ai-agents.md) for the
step-by-step setup guide across Linux, Windows, and macOS, and
[Automation](automation.md) for macros and scripting.

`Ctrl+K` / `⌘K` and keyboard shortcuts omit actions that only make sense
for scripts: queries that return data already shown elsewhere in the UI
(*Get objects*, *Data summary*, *Your changesets*…) and actions whose
parameters define what they configure (the 3D view camera, layers, and
options).

## MCP tools

| To | Tools |
| --- | --- |
| See and find | `get_view` (the view, the selection, the layers), `search` (objects, using the app's query syntax), `get_objects` (tags and geometry) |
| Places and the map | `find_place` (like `Ctrl+K` / `⌘K`), `download` (an area, or a named place — only what falls inside its boundary), `go_to`, `select`, `frame` (select and zoom to) |
| Edit | `find_preset`, `apply_preset`, `set_tags`, `add_node`, `add_way`, `run_tool` (geometry and editing tools: split, merge, orthogonalize…), `undo` (only its own edits) |
| Check | `validate`, `fix_issue`, `analyse` (the Analysis module), `changes` (what you will review before uploading) |
| Anything else | `list_actions`, `describe_action`, and `run_action`: access to every action below |

Agents can also read presets (`mapache://preset/{id}`), tag
documentation (`mapache://tag/{tag}`), validator checks, and ontology
packs. Each tool describes its own schema to the MCP client on connect.

## What an agent may run

With `run_action`, an agent can invoke any action below within these
guardrails:

- **No uploads**: any action that writes back to OSM (`upload` — which
  covers uploading edits, creating/editing OSM notes, and commenting on
  or closing changesets) is refused. Only you upload, from the app.
- **File and network access**: actions that read/write files or use the
  network require permission; Mapache prompts you when needed
  (**Settings → Automation**).
- **Scoped undo and session safety**: an agent can only undo and redo
  its own steps. It cannot jump through your edit history
  (`edit.history_go`), start a new session (`session.reset`), merge
  layers (`layer.merge`), or close a layer with unsaved edits.
- **Large edit confirmation**: any single step modifying more than 500
  objects is paused for your approval.
- **No UI dialogs**: app windows (**Settings**, **Review & Upload**…)
  are not actions, so an agent cannot open them.

## Actions

Optional parameters appear in `[brackets]`. An ellipsis (`…`) in the
**Params** column marks module actions with richer parameter schemas —
run `mapache-cli describe <action>` (or `describe_action` over MCP) to
see every parameter. **Reaches** shows what permissions an action needs
beyond the currently open data (`files`, `network`, or `upload`).
Entries under **Panels** are the specialized actions contributed by
enabled modules.

<!-- actions: written by a test from the actions themselves -->

### File

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Open file | `file.open` | `path` | files |
| New session | `session.reset` | [`force`] |  |
| New layer | `file.new` | [`name`] |  |
| Save | `file.save` | [`path`] | files |
| Download area from OSM | `osm.download` | `bbox` [`new_layer`] [`server`] [`whole_relations`] [`relations_via`] | network |
| Download with a query | `osm.download_query` | `query` `bbox` [`new_layer`] [`server`] | network |
| Download OSM data inside a polygon | `osm.download_polygon` | [`polygon`] [`new_layer`] [`name`] [`server`] | network |
| Download OSM data along a line | `osm.download_along` | [`line`] [`width`] [`new_layer`] [`server`] | network |
| Export changes (osmChange) | `file.export_changes` | `path` | files |
| Export as GeoJSON | `data.export_geojson` | `path` [`ids`] | files |
| Check an unsure upload | `osm.upload_check` | [`discard`] [`account`] | network, upload |
| Check which server a file's data is from | `osm.match_server` | [`server`] | network |
| Check upload conflicts | `osm.conflicts` |  | network |
| List upload conflicts | `conflict.list` |  |  |
| Choose a side in a conflict | `conflict.choose` | `index` `side` [`part`] |  |
| Apply conflict choices | `conflict.apply` |  |  |
| Upload changes | `osm.upload` | `comment` [`source`] [`review`] [`tags`] [`changeset`] [`keep_open`] [`account`] | network, upload |

### Layers

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Open reference layer | `reference.open` | `path` [`name`] [`task_url`] [`site`] | files |
| Close reference layer | `reference.close` | `index` |  |
| Select reference feature | `reference.select` | `layer` `feature` |  |
| Deselect reference feature | `reference.clear` |  |  |
| Activate layer | `layer.activate` | `index` |  |
| Merge layers | `layer.merge` | `from` [`into`] |  |
| Close layer | `layer.close` | [`index`] |  |
| Rename layer | `layer.rename` | [`index`] `name` |  |
| Show or hide layer | `layer.set_visible` | [`index`] [`visible`] |  |
| Rename reference layer | `reference.rename` | `index` `name` |  |
| Show or hide reference layer | `reference.set_visible` | `index` [`visible`] |  |
| Convert to data | `reference.to_data` | [`index`] [`feature`] [`tolerance`] |  |

### Edit

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Undo | `edit.undo` |  |  |
| Redo | `edit.redo` |  |  |
| Go to history step | `edit.history_go` | `done` |  |
| Run as one step | `edit.batch` | `calls` [`name`] [`mechanical`] |  |
| Find and replace in tags | `tag.replace` | `find` `replace` [`key`] [`keys`] [`query`] [`ids`] [`all`] |  |
| Preview a find and replace | `tag.replace_preview` | `find` `replace` |  |
| Change each one's tags | `edit.set_tags_each` | `changes` [`name`] |  |
| Rename a key | `edit.rename_key` | `from` `to` [`ids`] |  |
| Change tags | `edit.set_tags` | `tags` [`ids`] |  |
| Move nodes to coordinates | `edit.set_coords` | `coords` |  |
| Revert | `edit.revert` | [`ids`] |  |
| Connect node | `edit.connect_node` | `node` `to` [`between`] [`lat`] [`lon`] |  |
| Insert node into way | `edit.insert_node` | `way` `index` [`node`] [`lat`] [`lon`] |  |
| Remove node from way | `edit.remove_node` | `way` `node` |  |
| Extend way | `edit.extend_way` | `way` `nodes` [`at_start`] |  |
| Merge into | `edit.merge_into` | `target` [`ids`] [`force`] |  |
| Paste tags | `edit.paste_tags` | `text` [`ids`] |  |
| Copy | `data.copy` |  |  |
| Paste | `edit.paste` | [`at`] |  |
| Copy tags | `data.copy_tags` |  |  |
| Add to relation | `relation.add_member` | `relation` [`ids`] [`role`] [`roles`] [`index`] [`connect`] |  |
| Remove relation member | `relation.remove_member` | `relation` `index` |  |
| Set member role | `relation.set_role` | `relation` `index` `role` |  |
| Move relation member | `relation.move_member` | `relation` `from` `to` |  |
| Set members' role | `relation.set_roles` | `relation` `indices` `role` |  |
| Move relation members one place | `relation.shift_members` | `relation` `indices` `by` |  |
| Reverse relation members | `relation.reverse_members` | `relation` [`indices`] |  |
| Move relation members | `relation.move_members` | `relation` `indices` `to` |  |
| Add to or remove from relation | `relation.toggle_member` | `relation` `target` [`index`] |  |
| Remove relation members | `relation.remove_members` | `relation` `indices` |  |
| Delete | `tool.delete` |  |  |
| Purge | `tool.purge` |  |  |
| Merge into… | `tool.merge_into` |  |  |
| Duplicate | `tool.duplicate` | [`east`] [`north`] |  |
| Extract point | `tool.extract_point` |  |  |

### Draw

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Add point | `draw.node` | `lat` `lon` [`tags`] |  |
| Add rectangle | `draw.rectangle` | `a` `b` `c` [`a_node`] [`b_node`] [`a_on`] [`b_on`] [`extend`] [`tags`] |  |
| Add way | `draw.way` | `nodes` [`closed`] [`tags`] |  |

### Selection

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Select | `selection.set` | `ids` |  |
| Add to selection | `selection.add` | `ids` |  |
| Toggle selection | `selection.toggle` | `ids` |  |
| Deselect | `selection.clear` |  |  |
| Previous selection | `selection.back` |  |  |
| Next selection | `selection.forward` |  |  |
| Select connected pieces | `selection.connected` | [`ids`] |  |
| Recent selections | `selection.history` |  |  |
| Select a recent selection | `selection.restore` | `index` [`pinned`] [`add`] |  |
| Pin selection | `selection.pin` | [`ids`] [`recent`] [`name`] |  |
| Pinned selections | `selection.pins` |  |  |
| Rename pinned selection | `selection.rename_pin` | `index` `name` |  |
| Unpin selection | `selection.unpin` | `index` |  |
| Select inside a box | `selection.box` | `bbox` [`add`] |  |
| Select inside a shape | `selection.polygon` | `polygon` [`add`] |  |
| Select by tags | `selection.query` | `query` |  |

### View

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Find a place | `place.search` | `query` [`outline`] | network |
| Go to a place | `view.go_to` | [`bbox`] [`lat`] [`lon`] |  |
| Map style | `map.style` | `style` | files |
| Add view filter | `filter.add` | `query` [`mode`] [`invert`] |  |
| Change view filter | `filter.set` | `index` [`enabled`] [`mode`] [`invert`] |  |
| Remove view filter | `filter.remove` | `index` |  |
| Remove all view filters | `filter.clear` |  |  |
| View filters: on/off | `filter.toggle` | [`on`] |  |
| Show only some objects | `filter.only` | [`ids`] [`id`] |  |
| List view filters | `filter.list` |  |  |
| Hide levels | `filter.levels` | [`hidden`] |  |

### Data

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Find by tags | `data.query` | `query` [`limit`] |  |
| Get objects | `data.get` | [`ids`] |  |
| Pending changes | `data.changes` |  |  |
| Download missing members | `relation.download_members` | [`ids`] | network |
| Download objects by id | `osm.download_object` | `ids` [`new_layer`] [`members`] [`levels`] [`referrers`] | network |
| Your GPS traces | `gpx.mine` | [`account`] | network |
| Open one of your GPS traces | `gpx.open` | `id` [`name`] [`account`] | network |
| GPS traces in an area | `gpx.area` | `bbox` [`pages`] [`name`] | network |
| Your changesets | `changeset.list` | [`limit`] [`oldest`] [`account`] | network |
| A changeset and its discussion | `changeset.get` | `id` | network |
| Close a changeset | `changeset.close` | `id` [`account`] | network, upload |
| Notes in an area | `note.list` | `bbox` | network |
| Open a note | `note.create` | `lat` `lon` `text` [`account`] | network, upload |
| Comment on a note | `note.comment` | `id` `text` [`account`] | network, upload |
| Close a note | `note.close` | `id` [`text`] [`account`] | network, upload |
| Reopen a note | `note.reopen` | `id` [`text`] [`account`] | network, upload |
| Comment on a changeset | `changeset.comment` | `id` `text` [`account`] | network, upload |
| Update selection | `osm.update` | [`ids`] | network |
| Update data | `osm.update_areas` |  | network |
| Download parent ways and relations | `osm.download_referrers` | [`ids`] | network |
| Ignore an issue | `issue.ignore` | `index` [`all`] |  |
| Show ignored issues again | `issue.unignore` | [`key`] |  |
| Validator checks and rules | `validator.catalog` | [`pack`] |  |
| Turn a check or rule on or off | `validator.set_enabled` | [`id`] [`pack`] [`rule`] `enabled` | files |
| Set a check's or rule's severity | `validator.set_severity` | [`id`] [`pack`] [`rule`] `severity` | files |
| Discard my changes to a pack | `validator.discard_changes` | `pack` | files |
| Try a rule on the data | `validator.test_rule` | [`rule`] [`mapcss`] |  |
| My rules | `validator.my_rules` |  |  |
| Set my rules | `validator.set_my_rules` | `rules` | files |
| My MapCSS | `validator.my_mapcss` |  |  |
| Set my MapCSS | `validator.set_my_mapcss` | `mapcss` | files |
| Get JOSM's validator rules | `validator.get_josm_rules` |  | network, files |
| Object history | `osm.history` | `id` [`server`] | network |
| Inspect the selection | `data.inspect` |  |  |
| Copy a property from reference points to ways | `reference.transfer_tag` | `property` [`key`] [`layer`] [`match`] [`meters`] [`overwrite`] |  |
| Tag documentation (offline) | `tag.wiki_card` | `key` [`value`] [`lang`] |  |
| Download the OSM wiki for offline use | `tag.wiki_offline` | [`remove`] | network, files |
| Look a tag up in the OSM wiki | `tag.wiki` | `key` [`value`] [`lang`] | network |
| Review changes | `data.review` |  |  |
| Validate | `data.validate` | [`scope`] |  |
| Fix issue | `issue.fix` | `index` |  |
| Data summary | `data.info` |  |  |

### Presets

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Preset packs | `preset.packs` |  |  |
| Find presets | `preset.search` | `query` [`geometry`] [`limit`] |  |
| Preset | `preset.get` | `id` |  |
| Apply preset | `preset.apply` | `preset` [`ids`] |  |

### Packs

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Packs | `pack.list` |  |  |
| Pack | `pack.get` | `id` [`merged`] |  |
| Pack catalog | `pack.catalog` | [`refresh`] | network |
| Install a pack | `pack.install` | [`id`] [`url`] [`path`] [`format`] [`mapping`] [`accept_licence`] [`enable`] | files, network |
| Remove a pack | `pack.remove` | `id` [`force`] | files |
| Restore a pack | `pack.restore` | `id` | files, network |
| Duplicate a pack | `pack.duplicate` | `id` [`new_id`] [`name`] | files |
| Extend a pack | `pack.extend` | `id` [`new_id`] [`name`] | files |
| Turn a pack on or off | `pack.enable` | `id` `on` | files |

### App

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| List modules | `module.list` |  |  |
| Turn a module on or off | `module.set` | `id` `enabled` |  |
| List actions | `app.actions` |  |  |

### 3D view

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Open the 3D view | `view3d.open` | [`at`] |  |
| Move the 3D view's camera | `view3d.camera` | [`yaw`] [`pitch`] [`dist`] [`target`] |  |
| Show or hide 3D layers | `view3d.layers` | [`barriers`] [`buildings`] [`ground`] [`places`] [`railways`] [`roads`] [`trees`] [`water`] |  |
| Export the 3D view | `view3d.export` | `path` [`format`] [`at`] [`reach`] [`layers`] [`below`] [`terrain`] | files, network (with `terrain`) |
| Set how the 3D view draws | `view3d.mode` | `mode` |  |
| Set the 3D view's options | `view3d.options` | [`below`] [`follow`] [`guessed`] [`walk`] [`reach`] [`imagery`] [`terrain`] [`terrain_source`] [`select`] [`maximized`] |  |

### Shapes

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Edit precisely | `shapes.edit` | [`ids`] [`at`] [`rotation`] |  |
| Precision shapes | `shapes.editor` | [`design`] |  |

### Analysis

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Analyze the data | `analysis.summary` | [`area`] [`issues`] [`compare`] | files (with `compare`) |
| Analysis grid | `analysis.grid` | `measure` [`zoom`] [`pack`] [`class`] [`profile`] [`area`] |  |
| Export the analysis | `analysis.export` | `path` [`format`] [`measure`] [`zoom`] [`pack`] [`class`] [`profile`] [`area`] | files |
| Coverage gaps | `analysis.coverage` | `heuristic` [`within`] [`layer`] [`query`] [`area`] |  |
| Objects missing keys | `analysis.missing` | `pack` `class` [`key`] [`area`] |  |

### Ontologies

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Export a pack as OWL | `ontology.export` | `id` [`path`] [`merged`] | files |
| Make a pack of classes | `ontology.generate` | `source` | files |
| Classify with packs | `ontology.classify` | [`ids`] [`pack`] |  |
| Check against packs | `ontology.check` | [`scope`] [`ids`] [`packs`] [`limit`] |  |

### Panels

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Remove deleted objects | `tool.drop_deleted` | `…` |  |
| Point it at | `tool.aim_direction` | `…` |  |
| Set a brand's tags | `tool.brand_set` | `…` |  |
| Set building height and roof | `tool.building_set` | `…` |  |
| Split into houses | `tool.building_split_row` | [`parts`] `…` |  |
| Square to the street | `tool.building_align_street` | `…` |  |
| Make a part of its outline | `tool.building_make_part` | `…` |  |
| Split into parts | `tool.building_split_parts` | `…` |  |
| Add a round part | `tool.building_round_part` | [`radius`] [`sides`] `…` |  |
| Height from its parts | `tool.building_height_from_parts` | `…` |  |
| Same 3D tags as the first | `tool.building_copy_3d` | `…` |  |
| Group in a building relation | `tool.building_relation` | `…` |  |
| Make parts of what is left | `tool.building_fill_parts` | `…` |  |
| Paste 3D tags | `tool.building_paste_3d` | `…` |  |
| Set a road's lanes | `tool.lanes_set` | `…` |  |
| Change lanes from here | `tool.lanes_split` | `…` |  |
| Snap curbs to the road's edges | `tool.lanes_snap_kerbs` | `…` |  |
| Connect lanes | `tool.lanes_connect` | `…` |  |
| Split the roads here | `tool.lanes_split_junction` | `…` |  |
| Set opening hours | `tool.hours_set` | `…` |  |
| Place a precise shape | `tool.shape_place` | `…` |  |
| Put precise shapes back | `tool.shape_apply` | `…` |  |
| Set a street's sidewalk | `tool.sidewalk_set` | `…` |  |
| Set a crossing | `tool.crossing_set` | `…` |  |
| Draw a street's sidewalk apart | `tool.sidewalk_draw` | `…` |  |
| Generate sidewalks | `tool.sidewalks_generate` | `…` |  |
| Move a sidewalk sideways | `tool.sidewalk_shift` | `…` |  |
| Make a sidewalk parallel to its street | `tool.sidewalk_parallel` | `…` |  |
| Set a turn | `tool.turn_set` | `…` |  |

### Transform

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Move | `tool.move` | [`east`] [`north`] |  |
| Rotate | `tool.rotate` | [`angle`] |  |
| Scale | `tool.scale` | [`percent`] |  |
| Mirror horizontally | `tool.mirror` | [`north_south`] |  |
| Mirror vertically | `tool.mirror_vertical` |  |  |

### Geometry

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Align in line | `tool.align_line` |  |  |
| Distribute nodes | `tool.distribute` |  |  |
| Align in circle | `tool.align_circle` |  |  |
| Create circle | `tool.create_circle` | [`nodes`] |  |
| Orthogonalize | `tool.orthogonalize` |  |  |
| Round corners | `tool.round_corners` | [`radius`] [`nodes`] |  |
| Make perpendicular | `tool.perpendicular` |  |  |
| Simplify way | `tool.simplify_way` | [`tolerance`] |  |
| Reverse way | `tool.reverse_way` |  |  |
| Parallel way | `tool.parallel` | [`distance`] |  |
| Extrude | `tool.extrude` | [`distance`] |  |
| Merge parts | `tool.building_merge_parts` |  |  |
| Split into parts along a line | `tool.building_split_line` |  |  |
| Split a sidewalk by facades | `tool.sidewalk_split_facades` | [`reach`] [`min_length`] |  |

### Topology

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Split way | `tool.split_way` |  |  |
| Combine ways | `tool.combine_ways` |  |  |
| Merge nodes | `tool.merge_nodes` |  |  |
| Disconnect | `tool.unglue` |  |  |
| Join areas | `tool.join_areas` |  |  |
| Split area | `tool.split_area` |  |  |
| Join at crossings | `tool.join_crossings` |  |  |
| Extend to next way | `tool.extend_way` | [`max`] |  |
| Trim overshoot | `tool.trim_way` | [`max`] |  |
| Connect loose ends | `tool.connect_ends` | [`max`] |  |

### Relations

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| Create relation | `tool.create_relation` |  |  |
| Create multipolygon | `tool.create_multipolygon` |  |  |
| Update multipolygon | `tool.update_multipolygon` |  |  |
| Sort members | `tool.sort_members` |  |  |

### Public transport

| Action | id | Params | Reaches |
| --- | --- | --- | --- |
| New route | `tool.pt_new_route` | [`vehicle`] [`ref`] [`network`] [`operator`] [`colour`] |  |
| Sort route members | `tool.pt_sort_route` |  |  |
| Fix route roles | `tool.pt_fix_roles` |  |  |
| Fill route gaps | `tool.pt_fill_gaps` |  |  |
| Extend route | `tool.pt_extend_route` |  |  |
| Reverse route | `tool.pt_reverse_route` |  |  |
| Create line | `tool.pt_create_master` |  |  |
| Create return route | `tool.pt_create_return` |  |  |

<!-- actions end -->
