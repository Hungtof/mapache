# Sidewalks (module)

English · [Español](../es/modules/sidewalks.md)

Map sidewalks, pedestrian crossings, and curbs — either as tags on the
street or as separate pedestrian ways. Enable the module in **Settings →
Modules** (default street widths used when a street has no `width` or
`lanes` tags can be customized in **Settings → Modules → Sidewalks**).

## A street's sidewalks

Select a street to open the **Sidewalks** cross-section panel, shown
looking along the way's drawn direction (matching its arrows on the
map). Click the left side, the right side, or the road (for both) to set
whether a sidewalk exists (**Sidewalk** / **None** / **Drawn apart** /
**Unknown**) along with its surface, width, and smoothness. This writes
`sidewalk:both|left|right` and their `:surface`, `:width`, and
`:smoothness` tags.

When a side is mapped separately, the panel lists the sidewalk ways
running alongside it — click one to select it. Beneath each, you see
this module's validator findings and, with the
[Ontologies](ontologies.md) module enabled, any additional keys expected
by active packs (such as a missing `surface` or a crossing not joined to
the sidewalk).

**Create sidewalk way** draws a `footway=sidewalk` way at your chosen
**Distance from street** and **Distance from buildings** (hovering over
the controls or button previews the geometry on the map). Enable **With
crossings over the streets** to also generate crossings where the
sidewalk meets cross streets, with their crossing type left for you to
review.

![A street selected: its sidewalks each side in the Sidewalks panel, and the crossings diagram](../images/sidewalks.jpg)

## Crossings

Select a street junction (or an existing crossing) and **Crossings**
shows each intersecting road with its crossing. Pick an arm and set its
type (**None** / **Unmarked** / **Marked** / **Traffic lights**),
markings, curbs, and tactile paving. A new crossing is drawn as a
`footway=crossing` way across the road with `barrier=kerb` nodes at both
curbs.

The type is tagged with `crossing:markings` and `crossing:signals`:
**Unmarked** is `no` for both, **Marked** has markings and no signals,
and **Traffic lights** is `crossing:signals=yes`, with the markings set
separately. New crossings don't get `crossing=*`, whose values for this
are deprecated since December 2026. On a crossing that already has it,
the tag stays, and changes only if it contradicts the type you choose.

## Editing a separate sidewalk

Select a separately drawn sidewalk to open the **Sidewalk** panel, which
reports its distance from the street and provides three geometry tools
that preserve connections to crossings and footways:

- **Free move**: click on the map to shift the entire sidewalk sideways
  to pass through that point, sliding connected crossings and footways
  along with it.
- **Parallel to the street**: evens out the sidewalk's offset along its
  whole length to match its nearest point to the street.
- **Split by facades**: splits the sidewalk into one segment per
  adjacent building facade (handy when surface or width varies along a
  block).

## Many streets at once

Select multiple streets (`⇧` + drag a box) and click **Create sidewalk
ways** to generate sidewalks on every side not tagged `no`, crossings at
junctions, and connected corners — a full pedestrian network in a single
undoable step. Generated crossings start with no type set so you can
review each one.

Generating sidewalks for many streets counts as an automated edit unless
you check each one, so the panel and **Review & Upload** remind you of it
([Checking and uploading](../checking-and-uploading.md)).

## Tips

- **View → Color sidewalks by surface** tints sidewalks and crossings by
  their `surface` value (magenta highlights ways with no surface mapped
  yet). New ones keep the highlight of **Highlight new objects**, with
  their surface color around it.
- With a street-photo layer enabled, the street panel lists Mapillary
  and Panoramax photos within 20 m so you can verify surfaces and curbs
  at street level.
- Validator checks flag crossings of unknown kind or missing curb nodes,
  `kerb=*` tagged on ways instead of nodes, disconnected crossing ends,
  and sidewalks or crossings without `surface`.
- External surface predictions (such as GeoJSON points with a `surface`
  property from an AI classifier like Deep Pavements) can be loaded as a
  reference layer: click its row in **Layers** to copy `surface` onto
  nearby untagged sidewalks.
