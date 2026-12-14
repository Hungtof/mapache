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
whether a sidewalk exists (**Unknown** / **None** / **Sidewalk** /
**Drawn apart**) along with its surface, width, and smoothness. This writes
`sidewalk:both|left|right` and their `:surface`, `:width`, and
`:smoothness` tags.

When a side is mapped separately, the panel lists the sidewalk ways
running alongside it — click one to select it. Beneath each, you see
this module's validator findings and, with the
[Ontologies](ontologies.md) module enabled, any additional keys expected
by active packs (such as a missing `surface` or a crossing not joined to
the sidewalk).

**Create sidewalk way** draws a `footway=sidewalk` way along that side;
point at the button to preview it on the map. Open **Options** under it
to set its **Distance from street** and **Distance from buildings**, and
**With crossings over the streets** to also generate crossings where the
sidewalk meets cross streets (on by default), with their crossing type
left for you to review.

![A street selected: its sidewalks each side in the Sidewalks panel](../images/sidewalks.jpg)

## Crossings

Select a street junction (or an existing crossing) and **Crossings**
shows each intersecting road with its crossing. Pick a road and set its
crossing's **Traffic lights**, **Markings**, **Curbs**, and the tactile
paving at the curbs. A crossing away from any junction has the same
options, without the diagram.

**Draw crossing** adds one where there is none: a `footway=crossing` way
across the road with `barrier=kerb` nodes at both curbs, everything else
left as **Unknown** for you to fill in. **Remove crossing** takes it away.

Each option writes only its own tag, on the crossing's node and way
together: `crossing:signals` for the traffic lights and
`crossing:markings` for the markings (**Marked** is `yes`, for markings of
another or unknown kind). Curbs and tactile paving go on the curb nodes;
**Different** means the two curbs don't match. New crossings don't get
`crossing=*`, whose values for this are deprecated since December 2026. On
a crossing that already has it, the tag stays until it contradicts what
you choose. While the panel is open, **Fields** doesn't repeat the traffic
lights and markings.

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
