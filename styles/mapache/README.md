# Mapache style

A dark MapCSS style for editing, written for Mapache (it uses MapCSS that
Mapache draws: symbol shapes, side casings, `repeat-image`, `fill-extent`,
style options). It is not built into the app.

**Use it:** Settings → Map → *MapCSS file…* → `styles/mapache/mapache.mapcss`.
Its options (Settings → Map → *mapache: options*):

- Map: arrows on one-way roads, partial fills on large areas, house numbers,
  sidewalks tagged on streets as lines along their sides, faded lifecycle
  objects (`disused:*`, `abandoned:*`, `proposed:*`…).
- Checks: `fixme`, untagged ways and lone untagged points, buildings
  crossing buildings, roads crossing buildings, streets without a name,
  house numbers without a street.

The images in `images/` are drawn for this style.

Draw layers follow Mapache's own styles (z-index 0 land … 9.5 crossings, 10
on top), so far-out zooms hide the same things.
