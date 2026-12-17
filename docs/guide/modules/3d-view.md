# 3D view (module)

English · [Español](../es/modules/3d-view.md)

Explore the OSM data around you in 3D to check building heights, roof
shapes, road widths, and bridges at a glance. Enable the module in
**Settings → Modules → 3D view**, then click the cube icon in the top
bar (or run `Ctrl+K` / `⌘K` → **3D view**). This is the same 3D window
opened by the [Buildings](buildings.md) module.

![The 3D view in Color mode: the Basílica del Pilar in Zaragoza with its towers and domes, the streets around and the Ebro](../images/3d-view.jpg)

## What it shows

The 3D view renders the active layer around its center — 1 km across by
default (adjustable from 500 m to 3 km in the distance menu beside
**Layers**; larger distances need a faster GPU). The **Layers** menu
toggles Ground, Water, Roads, Railways, Barriers, Buildings (with roofs
and parts when the Buildings module is enabled), Trees, and Places.

- **Imagery on the ground**: drapes your active map imagery onto the
  ground plane.
- **Terrain** (off by default because it downloads elevation tiles):
  places everything on real-world terrain; in Spain, **Spain: IGN MDT**
  uses the IGN's higher-resolution bare-earth model.
- **Below ground**: reveals tunnels and underground building levels.
- **Show untagged**: tints features drawn with estimated defaults in
  orange (missing building or tree heights, road widths, or bridge
  layers) so you can spot what still needs mapping.

The 3D view is read-only — estimated defaults are never written back to
your data.

## Moving around

Drag to orbit the scene, right-drag (or `⇧` + drag) to pan, scroll to
zoom, and press `F` to frame the selection.

- **Select** (on by default): hover over an object to see its name, or
  click to select it.
- **Follow the map**: synchronizes the 3D view with the 2D map — panning
  the 2D map moves the 3D center, and moving or walking in 3D pans the
  2D map.
- **Walk**: drops the camera to eye level (1.7 m); drag to look around
  and use `W A S D` to walk (`⇧` moves faster).

Render modes: **Shaded** (neutral lit solids), **Color** (with wall,
roof, and feature colors), and **Wireframe** (geometry edges only).

## Window and export

Click the maximize button in the 3D title bar to fill Mapache's main
window. **Own window** detaches the 3D view into a separate window (for
a second monitor), with **Full screen** and **Into the main window**
controls.

**Export…** writes the current 3D scene to `.glb` (glTF) or `.obj` for
use in external 3D software.
