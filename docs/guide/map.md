# The map: imagery, styles and settings

English · [Español](es/map.md)

The map displays your OSM data over background imagery using a map style
of your choice, with filters to hide clutter while you work.

## Background imagery

**Layers → Add** offers OpenStreetMap Carto, Esri World Imagery, and
**Imagery for this area…** (aerial photos and maps covering the map
center, ranked best first). You can stack multiple imagery layers, each
with its own opacity.

- **Order**: hover over an imagery layer and use its up and down arrows
  to reorder it. To flip between two layers (such as older and newer
  aerial photos), run **Cycle imagery layers** from the command bar to
  move the top layer beneath the others.
- **Dimming OSM-based maps**: maps rendered from OSM (such as
  OpenStreetMap Carto) are automatically dimmed over areas where you
  have data downloaded so your edits stand out clearly (for a file
  without download areas, over the box its data spans); aerial photos
  are unaffected. Toggle this in **View → Dim OSM Maps Under the Data**
  (or the **View** tab), and adjust **Strength** in the **View** tab
  (10 to 90%, default 60%).
- **Offset**: when an imagery layer doesn't line up with GPS traces or
  existing data, click it to open its offset, up to 100 km each way.
  The meters are those on the ground where the offset was set, and the
  imagery stays shifted as much wherever you go on the map.
  Click the move button and drag the imagery on the map (your data stays
  put, and the right button still moves the map): `Enter` keeps it
  there, `Esc` puts it back. Or type the meters. The bookmark button
  saves the offset under a name, and lists the ones you saved for that
  imagery, the nearest first: an offset is only right around the place
  where it was measured, so none is applied by itself. The people button
  queries the Imagery Offset Database for offsets measured nearby by
  other mappers.
- **API keys**: Mapbox Satellite, Thunderforest, Bing Maps Aerial, and
  Azure Maps require your own key, configured in **Settings → Services →
  Imagery keys**.
- **From an address…**: add custom imagery (such as a drone orthophoto
  or municipal map) from a tile or WMS URL.
- **Overzoom**: when you zoom in closer than an imagery layer provides
  tiles for, Mapache enlarges the closest available zoom level.

Only use imagery whose license allows tracing for OpenStreetMap.

## View and filters

The **View** tab (eye icon in the left panel) controls what appears on
the map:

- **Query filters**: hide or dim objects matching a tag query
  (`building`, `-name`, `modified`). While any filter is on, a filter
  icon in the top right corner of the map shows how many objects it
  leaves out;
  point at it to see which filters, click it to open **View**.
  Shift+F turns all filters off and shows everything, each kept as it
  is; press it again to turn them back on (or use **On** by
  **Filters**). While they are off, the icon is grey and crossed out.
- **Quick filters**: isolate common categories such as buildings, roads,
  **Only changes**, or **Only fixme**.
- **Levels**: hide specific building or underground levels (such as a
  subway network).
- **Map overlays**: toggle **Icons on points** (shown from zoom 17),
  one-way arrows, and the shading of undownloaded areas.
- **Way direction arrows**: a selected way displays arrows showing its
  drawn direction (the direction `forward` and `backward` refer to),
  even on two-way streets. One-way arrows indicate traffic direction.
- **Right-angle markers**: a selected closed way (such as a building or
  area) marks every exact 90° corner with a small square — as left by
  **Orthogonalize**, within the centimeter precision of OSM coordinates.
  Turn this off in **View** with **Show right angles of the selected
  way**.
- **Directional points**: a point with a direction tag (`direction`,
  `camera:direction`, `light:direction`…) shows a cone under its icon
  (or a fan for ranges such as `0-90`). For a stop sign tagged
  `direction=forward` on a road, the sign applies to traffic traveling
  in the way's drawn direction, so its cone faces oncoming traffic (back
  along the way; `backward` faces the opposite direction). To set a
  direction, use the compass in the right panel (click or drag; hold
  `⇧` for 45° steps) or click the crosshair button and then click on the
  map where the point faces.

**View → Wireframe** toggles bare geometry view on and off. When zoomed
out over a lot of data, small features are hidden for clarity, with a
note at the bottom left listing what is omitted: in a big city,
buildings first, then footpaths, then minor streets. A town, a long
route or a few objects in
[focus mode](editing.md#focus-mode-and-history) are drawn whole at every
zoom level. Points remain visible in sparse areas so quiet neighborhoods
don't look empty.

![The View tab: what the map shows, icons by kind, levels and quick filters](images/map-view-tab.jpg)

## Styles and settings

Open **Settings** with `Ctrl+,` / `⌘,`. The box over its sections finds a
setting by name and opens its page:

- **General** (**Settings → General**): switch between dark and light
  themes, change the interface language (**Help us translate Mapache**
  under the language list explains how to contribute), and toggle the
  blue hint banner at the top of the map that explains what each click
  does during drawing, building mode, or module tools.
- **Keyboard and mouse** (**Settings → Keyboard and mouse**): configure
  empty-map drag and two-finger trackpad gestures, customize any
  shortcut (click a binding and press the new key), or switch **Shortcuts
  like** between Mapache and JOSM.
- **Services** (**Settings → Services**): manage your OSM accounts,
  Overpass instance, and imagery API keys.
- **Map style and point icons** (**Settings → Map**): pick the base map
  style (Dark, Light, Wireframe, or a custom MapCSS file), choose the
  default startup imagery, and configure **Point icons** to override or
  hide icons for specific point queries.
- **JOSM map paint styles** (**Settings → Map → Get JOSM styles…**):
  install JOSM map paint styles on top of the active style; toggle and
  reorder them under **Style layers**.
