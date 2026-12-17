# Precision shapes (module)

English · [Español](../es/modules/precision-shapes.md)

Design areas on a meter grid — exact edge lengths, aligned vertices,
symmetry, and holes — and then place them onto the map. Enable the
module in **Settings → Modules**, then click the compass icon in the top
bar (or run `Ctrl+K` / `⌘K` → **Precision shapes**). Each time it
opens, it starts afresh with the selected areas or an empty design
(closing it drops the design it had).

![The Precision shapes window with a building opened from the map: its sides and angles measured, its size and turn as numbers](../images/precision-shapes.jpg)

## Drawing

- **Start a shape**: insert a rectangle (`A × B`), a regular polygon of
  `N` sides, or draw a shape vertex by vertex, adding inner holes where
  needed (such as courtyards); `Esc` finishes the drawing (it doesn't
  close this window). Multiple shapes can share one design.
- **Shapes**: the design's shapes are listed like layers. Click one to
  pick it, the eye hides it in the window while you work on the others
  (it is still placed), and × removes it.
- **Exact vertices**: click any vertex to type its coordinates, the
  length of the following edge, and its interior angle (`⇧`+click
  adds to the selection); double-click an edge to insert a new vertex.
  Drag with the right button to move the plane.
- **Align and transform**: select multiple vertices and use the tools in
  the column at the drawing's top left: **Level** (align horizontally),
  **Plumb** (align vertically), or **Spread** (space evenly); **Mirror**
  flips the active shape. With the pointer on a tool, the drawing shows
  dashed what it would do. You can also adjust a whole shape's position,
  size, rotation, and slant numerically, measured from its anchor: the
  point picked in the small box beside X and Y, marked on the shape
  while the pointer is on the box.
- **Guides and axes**: the bar above the drawing turns on **Snap**
  (magnet: vertices go to the grid, its step under **Grid and
  symmetry**; zoomed out, the grid drawn and snapping are five or more
  times coarser, as noted at the drawing's bottom left) and **Dimensions** (ruler: the shape picked's side lengths,
  angles, and overall measurements); **Symmetry** moves paired vertices in sync;
  **Axes** rotates the working grid axes (when opening an existing
  building from the map, the axes align automatically with its longest
  edge).

The column at the right is made of panels. The (i) after a panel's
title says what it does, and the grip at its right drags the panel up
or down to put it elsewhere; the order is kept.

The window keeps its own undo stack (`Ctrl+Z` / `⌘Z` and `Ctrl+⇧+Z` /
`⇧⌘Z` while the pointer is inside it).

## Tracing

**Background image** displays the map's current imagery beneath the drawing
plane, and **Photo…** loads a floor plan or site sketch of your own. Use
**Calibrate** to scale the photo from two points separated by a known
distance.

## Placing and editing areas on the map

**Place with a click on the map** or **Place in the middle of the map**
inserts each shape as an untagged closed way (or a multipolygon if it
has holes); assign a preset and tags afterward. With the pointer on a
Place button, the map shows dashed where the design would go; placing
with a click, the outline follows the pointer until you click.

You can also refine areas already on the map: select closed ways or
multipolygons and click the compass icon to open them in Precision
shapes. **Put back on the map** applies your edits back onto those exact
objects in a single undoable step while preserving all tags. **Make it a
new design** detaches the drawing from the original objects so you can
place it as a fresh shape instead.

> [!TIP]
> You cannot add a hole directly to an area mapped as a single closed
> way; convert it to a multipolygon first (or detach it as a new design
> so Mapache creates a multipolygon on placement).
