# Editing

English · [Español](es/editing.md)

Mapache is modeless: what you do with the mouse decides whether you
select, move, draw, or pan. Edits keep ways genuinely connected through
shared nodes, rather than merely touching.

![The main window: a road selected, the tools beside the map, its fields and tags on the right, the layers on the left](images/editing.jpg)

## The window

- **Left panel (`Ctrl+B` / `⌘B`)**: tabs for **Layers**, **View**,
  **Issues**, **Changes to upload**, **History**, and **Analysis** (when
  the Analysis module is enabled). The tabs stay when the panel is
  hidden: click one to open the panel there, or click the open tab to
  hide the panel. In **Layers**, data, reference, and
  imagery layers share a single list: click the eye icon to show or hide
  a layer, double-click to rename it, click `X` to close it (the file on
  disk is untouched), or right-click for more actions.
- **Right panel (`Ctrl+Alt+B` / `⌥⌘B`)**: shows the properties, preset
  fields, and tags of the current selection. With nothing selected it
  shows shortcut tips; **Help > Shortcut Tips** hides or shows them.
  Press `Ctrl+\` / `⌘\` to toggle both side panels at once.
- **Tools**: tools that apply to the current selection appear in a
  column at the top left of the map. Hovering over a tool — there or in
  the radial menu — previews its result directly on the map.
- **Command bar (`Ctrl+K` / `⌘K`)**: searches actions, presets, places,
  coordinates (`19.43, -99.13`), tag queries (`highway=residential
  name~mayor`), and object IDs (`w123`, or an openstreetmap.org URL; if
  the object isn't loaded yet, it opens **Download Objects** prefilled
  with it). Start with `?` to write a tag query (`?-name`,
  `?maxspeed>100`): it shows how many objects match, and selects them,
  hides, dims or shows only them, or downloads them with Overpass.
  **Edit > Find** (`Ctrl+F` / `⌘F`) opens it with the `?` typed.

### Tag queries

The same query syntax works in the command bar, **Select by tags**, map
filters, your own validation rules, and pack conditions. Space-separated
terms must all match; ` | ` or `OR` separates alternatives.

| Term | Matches |
| --- | --- |
| `building`, `-name` | has the key / lacks it |
| `highway=residential`, `highway=*` | that value / any value |
| `highway=footway\|path` | one of these values |
| `name!=Main`, `name~main` | another value or none / a value containing it (case-insensitive) |
| `surface!=asphalt\|concrete` | none of these values, or no value |
| `name!~main`, `ref!~/^A/` | no value containing it / matching it (or no value) |
| `ref~/^A-?\d+$/`, `ref~/^a/i` | a value matching a regular expression (`i`: case-insensitive) |
| `maxspeed>100`, `width<=1.2m`, `\|incline\|>8%` | numeric comparisons in the written unit (no space before the unit) |
| `name:*`, `*:lanes`, `*name`, `-name:*` | a key that fits the pattern (`*`: any text) / no such key |
| `name:*=Paris`, `*=FIXME` | a key that fits, with that value |
| `type:way`, `closed`, `untagged` | object type / closed way / no tags at all |
| `n123`, `w45`, `r6` | that object, by its id (`n-1`: one not uploaded yet) |
| `only:type,name` | no keys other than these |
| `in:way`, `in:relation`, `in:type=route`, `-in:way` | a node of a way / a member of a relation (optionally matching a query) / the opposite |
| `nodes:>500`, `ways:>2` | a way with that many nodes (a closed way counts its first twice) / a node in that many ways |
| `modified`, `new` | edited in this session / created in this session |
| `user:name`, `user:"Some Name"` | last edited by that user |
| `changeset:123` | last edited in that changeset |
| `version:1`, `version:>3` | that version / a comparison (`>`, `>=`, `<`, `<=`) |
| `timestamp:2020`, `timestamp:2020-05-17`, `timestamp:<2015` | last edited that year, month or day (UTC) / before or after it |
| `-user:name`, `-version:1` | the opposite, or not known |

`user:`, `changeset:`, `version:` and `timestamp:` read what the data
says about each object's last edit. Data from the OSM API or Overpass has
it; some files don't (extracts without user names), and objects not
uploaded yet have none, so only the `-` forms match them. Uses:
`user:someone` to review a mapper's edits in what you loaded,
`changeset:123` for what a changeset touched, `version:1 timestamp:<2012`
for old imports nobody has touched since. Download with a query asks
Overpass for all of them except `ways:`; MapCSS rule files can't say
them.

Put values containing spaces in quotes (`name="Main Street"`); a quoted
value is matched literally (`turn:lanes="left|through"` is one value).
Regular expressions can contain spaces (`name~/  /` finds double spaces):
they end at a `/` followed by a space or the end of the query.
With a key pattern, `!=`, `!~` and `-` match when no fitting key does
(`name:*!=Paris`: no `name:…` is Paris). In the command bar, a word
ending in `:` (`name:`) offers its keys (`name:*`).

The same table is in the app: **Help > Tag Query Reference**, the
command bar, or the help button beside any field that takes a query
(filters, Find and replace, Download with a query, My rules, point
icons). It stays open while you type.

## Selecting and moving around

| Gesture / Shortcut | Effect |
| --- | --- |
| Click / `⇧` + click | Select / add to the selection |
| Click inside an area, away from its outline | Select the smallest area there (dragging there still acts as on empty map) |
| Drag on an object | Move it (or the entire selection) |
| Drag on empty map | Box select, or pan (see below) |
| `⇧` + drag / `Alt` + drag (`⌥` on macOS) on empty map | Box select adding to selection / lasso select |
| Right or middle drag, `Space` + drag, arrow keys | Pan the map |
| Mouse wheel, two-finger scroll, pinch | Zoom at the pointer (two fingers can pan instead; see below) |
| `+` / `−` (`=` also works) | Zoom in / out one level at the map center |
| `F` / `Home` / `Z` | Frame selection / all data / a rectangle you drag |
| `Esc` | Close what's on top first (an open menu or list, then the window in front), then cancel or clear the selection |
| Right-click | Radial menu with tools for what is under the pointer (a tool's name appears beside it; click elsewhere, pan, or press `Esc` to close) |
| `Ctrl+Z` / `⌘Z` and `Ctrl+⇧+Z` / `⇧⌘Z` | Undo / Redo |
| `Ctrl+Alt+Z` / `⌥⌘Z` and `Ctrl+Alt+⇧+Z` / `⌥⇧⌘Z` | Previous / next selection |
| `⇧L` | Select connected pieces |
| `Delete` / `Backspace` | Delete the selection |

Mapache remembers each layer's recent selections, so one lost to a
stray click or `Esc` comes back with **Edit → Previous Selection**. A
selection you build click by click with `⇧` counts as one. When a
selection of several objects is replaced or cleared, the status bar says
how to get it back. The pointer icon at the bottom left lists them: point at one
to see it on the map, click it to select it again, or `⇧`+click to add it
to what is selected.

A selection you will want again (the pieces of a river, the shops of a
street) can be pinned: **Edit → Pin Selection**, or the pin at the end
of its row in that list, which asks for a name. Pinned selections stay
at the top of the list until you unpin them, past the twenty recent
ones, and are saved with the session (**File → Save Session…**).

A street or a river is often drawn as several ways one after another.
With one of them selected, **Edit → Select Connected Pieces** (`⇧L`, or
the button at the top of the panel, which shows them on the map when you
point at it) adds the ways that go on from its ends with the same type
and name, up to where the line forks. Add the piece you want to follow
to the selection and press `⇧L` again to go on past the fork.

In **Settings → Keyboard and mouse → Mouse and trackpad**, you can
choose what dragging on empty map does: draw a selection box (default)
or pan the map like iD. When set to pan, dragging also pans while you
draw a way, and `⇧` + drag still box-selects. Two-finger scrolling on a
trackpad can pan instead of zooming; in that mode, pinch or use
`Ctrl` / `⌘` + scroll to zoom (Mapache offers this shortcut at the
bottom of the map the first time you zoom with two fingers). When no
data is loaded or the data layer is hidden, dragging always pans.

Scrolling follows your system's scroll direction (on macOS, **System
Settings → Trackpad → Natural scrolling**). Enable **Reverse the
direction on the map** in the same Settings page to invert scrolling on
the map alone (for two fingers, mouse wheel, or `Ctrl` / `⌘` + scroll;
pinching is never inverted).

Coming from JOSM? Open **Settings → Keyboard and mouse → Shortcuts like
JOSM** to apply JOSM's key bindings to commands shared by both editors.
See [Keyboard shortcuts](shortcuts.md) for the complete reference.

## Drawing

- **Place a standalone point (POI)**: **double-click** on empty map to
  drop a node, then press **Enter** or **Esc** immediately (or click the
  node again) to finish without drawing a way.
- **Draw or continue a way**: **double-click** on empty map to start a
  way, or double-click a way's endpoint to continue it. Each click adds
  a node and snaps to nearby nodes and ways. Press **Enter** or **Esc**
  (or click the last node) to finish; click the first node to close it
  into an area.
- **Say what it is**: once a new point, line or area is drawn, the type
  search opens in the right panel with the keyboard in it. Type what it
  is (`cafe`, `bench`, `bus stop`) and press **Enter**, or **Esc** to
  leave it untagged for now.
- **Constraints while drawing**: hold **⇧** to snap angles to 15° steps,
  or **type a number** to place the next node at that exact distance in
  meters. When your last two nodes lie on an existing way, press **F**
  to follow it one node at a time (*Follow line*).
- **Take back a node while drawing**: **Backspace** or **Undo**
  (`Ctrl+Z` / `⌘Z`) removes the last node placed, without touching
  your earlier edits.
- **Move and connect nodes**: **drag a node** onto another to merge
  them, or onto a way to create a junction. Hold **Alt / ⌥** to move
  freely without snapping, or **⇧** to slide the node along its way.
  Drag the midpoint dot of a selected way's segment to insert a new
  node. Near a corner of a selected way, a dot on a small arc inside it
  rounds the corner when dragged (**Round corners**): the arc follows
  the pointer and shows its radius, **⇧** keeps it to half meters, and it
  stops at the largest radius that fits.
- **Drags that go far**: a drag that moves what it holds more than
  100 m asks first (**Move** or **Cancel**), since that is usually a
  node grabbed when you meant to move the map. **Long drags** in
  **Settings > Keyboard and mouse > Mouse and trackpad** changes the
  distance or turns the question off.
- **Improve a way's shape** (like JOSM's Improve Way Accuracy, without
  leaving your selection): with a way selected, **Alt / ⌥ + click** a
  node to remove it, or **Ctrl / ⌘ + click** a segment to add a node.
  Holding the modifier previews what the click will do. A node shared
  with other ways is only detached from this way; a node with its own
  tags (`source` and `note` don't count) or relation memberships is kept,
  and the map explains why. Some Linux desktops reserve `Alt` + click
  for moving windows — you can rebind that in your desktop settings.
- **Buildings**: press **B**, then click one corner, the next corner,
  and finally the building's depth.

## Working on an area

- **Download Area (`D`; `⇧⌘D` in the macOS menu)**: drag a rectangle
  and press `Enter`. The bar lets you pick the server (development
  server by default, or OpenStreetMap) and toggle **Whole relations**.
  Downloads merge into the active layer without overwriting your edits;
  areas outside what you've downloaded appear hatched. Use **File →
  Download Visible Area (`Alt+D`)** to download the current viewport
  directly.
- **Download with a query** (**File** menu, or **Layers → Add**): fetch
  only objects matching a tag query (such as `highway=bus_stop` or
  `building -addr:housenumber`), automatically selected on arrival.
  Overpass QL works too: `{{bbox}}` expands to the selected area
  (`{{center}}` and `{{geocodeArea:…}}` from overpass-turbo also work),
  and queries should end with `out meta;` so objects remain editable.
  Click **Count** to preview how many objects a query would return;
  **Recent** and **Saved** store your queries; **Update Data** re-runs
  the layer's queries. If Overpass is slow, pick another instance in
  **Settings → Services** (**Test the instances** shows which responds
  fastest). When your chosen instance is busy or failing, Mapache falls
  back to other public instances unless you turn off **If it's busy, try the
  other public instances**.
- **Download Objects** (**File** menu, or **Layers → Add**): paste
  object IDs (`n123, w45, r6`, `way/45`) or openstreetmap.org URLs,
  each with its type. Pasting such text on the map (`Ctrl+V` / `⌘V`),
  copied from another editor or a web page, opens this window with it.
  An address downloads from its own server: an
  openstreetmap.org one from OpenStreetMap, even while you work on the
  development server. IDs alone come from the server in **From**: the
  active layer's at first, and you can pick another. Before downloading,
  Mapache shows what it parsed and lets you include:
  - Relation members, plus **Sublevels of member relations** (`∞` fetches
    every nested level of a relation of relations). A superroute's or a
    route master's routes come whole even without sublevels.
  - Parent ways and relations that reference those objects.
  - Putting the result in a new layer.

  The window stays open with progress and a **Cancel** button. If some
  objects fail to download, it reports which ones were deleted on the
  server (with their last version and a **History** button) or don't
  exist there, while still downloading and selecting the rest. You can fix
  the list and retry, or close the window.
- **Update Data / Update Selection** (**File** menu): fetch newer
  versions of untouched objects. Use **Download Parent Ways and
  Relations** before editing objects near the edge of your downloaded
  area.
- **Reference layers (`Ctrl+⇧+O` / `⇧⌘O`)**: open GeoJSON, KML, KMZ, or
  Shapefile layers. Click a polygon for **Download OSM data inside**, or
  a line for **Download along**.
- **Sessions and layers**: **File → Save Session…** saves all open
  layers, edits, imagery, and your current view into a single `.mapache`
  file. Each data layer can only upload to the server its data came
  from; right-click a layer → **Merge into the active layer** to combine
  two layers. A layer from a file that doesn't say its server (an
  extract, a file from another editor) shows a question mark:
  right-click it → **Check it against** to see whether its objects are
  that server's, even if they've changed there since, so it can be
  uploaded there and downloads go into it. A file without versions (from
  Overpass without metadata) can't be checked.

### Copy, paste, and bulk tag editing

- **Copy and paste objects**: `Ctrl+C` / `⌘C` copies the selected
  objects and their tags. `Ctrl+V` / `⌘V` pastes them as new objects at
  the pointer; `Ctrl+Alt+V` / `⌥⌘V` pastes them in their original
  coordinates (handy for moving data between layers).
- **Copy and paste tags**: `Ctrl+⇧+C` / `⇧⌘C` copies only the tags
  shared by the selection, and `Ctrl+⇧+V` / `⇧⌘V` pastes them onto the
  selection (the Tags section also has buttons for both). Tags copied as
  `key=value` lines from another app paste the same way. Pasting adds
  missing tags and replaces values of existing keys without removing
  other keys.
- **Find and Replace in Tags (`Ctrl+⇧+F` / `⇧⌘F`)**: search and replace
  keys or values across the selection or layer, with regular expression
  support (`$1` for capture groups; leaving the replacement empty
  removes matches).

## Tools

- **Connecting**: Join at crossings (`⇧J`), Extend to next way (`X`),
  Trim overshoot (`⇧T`), Connect loose ends, Merge nodes (`M`),
  Disconnect (`G`).
- **Shapes**: Orthogonalize (`Q`), Round corners, Align in line (`L`),
  Align in circle (`O`), Parallel way, Simplify way (`⇧Y`), Rotate,
  Scale, Mirror horizontally and vertically, Create circle, Extrude,
  Distribute nodes, Make perpendicular, Duplicate (`⇧D`).
- **Orthogonalize** squares every corner of the selected ways. With only
  nodes selected, it squares just the corners along them and moves no
  other node: part of a building or an outline without splitting it.
  The nodes must be in a row along a way, at least 3 (they make one
  corner); the order you select them in doesn't matter, so a box
  selection works.
- **Round corners** (or a corner's handle on the map, see above) turns
  sharp corners into arcs of the radius you give in meters (kerbs at junctions, sidewalks, pitches, landuse): the
  selected corner nodes, or every corner of the selected ways. The
  corner's node moves to the middle of its arc, so it keeps its history.
  Corners with tags, in relations or shared with another way stay sharp.
  A corner too tight for the radius gets the largest that fits. Its
  **Nodes** setting is how many nodes go between the ends of each arc
  (odd, so the corner's node stays in the middle); on **Auto** the arc
  gets as many as keep it within 10 cm of the true circle. Dragging a
  corner's handle uses the last setting. While its panel is open, the
  **Up** and **Down** arrow keys add or remove nodes and **Left** and
  **Right** change the radius (the map doesn't pan with them then);
  while dragging a corner's handle, **Up** and **Down** change the
  nodes.
- **Areas**: Join areas, Split area, Create multipolygon (`⇧M`), Update
  multipolygon.
- **Ways and points**: Split way (`P`), Combine ways (`C`), Reverse way
  (`R`; left and right, forward and backward swap, and `oneway=-1`
  becomes `oneway=yes`, its traffic as it was), Extract point (`E`),
  Purge (removes objects from the layer without deleting them from OSM).
- **Merge into…**: transfers the selected object's tags and relation
  memberships onto another object you click on the map (`Esc` cancels),
  then removes the original — ideal when replacing a mapped point (such
  as a shelter) with a drawn outline. If the merge would overwrite
  values, change object type, or trigger new validation warnings,
  Mapache asks for confirmation first. You can merge a standalone point
  or a way (not a way's node or a relation) into any target object. When
  an existing openstreetmap.org point is merged into a newly drawn
  outline, it isn't deleted: it becomes the outline's nearest corner
  without its tags, preserving its OSM history.

Tools are available in the tool column, the radial menu, the **Tools**
menu, and the command bar (`Ctrl+K` / `⌘K`). Tools with adjustable
parameters run immediately using your last values; a small options card
appears beside the tool column (named after the tool) so you can tweak
parameters and watch the result update live.

## Relations

Under each data layer in **Layers**, **Relations** shows a tree of
relations: click to select, double-click to frame, or click the focus
button to isolate that relation on the map. When there are many, of more
than one kind (Bus Route, Library…), they are grouped by kind: unfold a
kind to see all of its relations, including those inside another relation
(a route also appears under its route master). The filter field shows
the matches under their kinds.

### Inspecting and sorting members

Selecting a relation lists its members in the right panel. Points and
relations show their number (`ref`) before their name, so you can see
whether markers are in order or one is missing. A route without a name
shows where it goes (`from` and `to`). Hold the pointer over a name to
see its ID and tags.

- **Navigate and inspect**: click a member to highlight it in the list,
  click its position on the continuity bar at the left to zoom to it, or
  double-click to select it on the map. Gaps appear in red (orange where
  a route continues onto an unsplit way, with a button to split it
  there). In a route, each gap also has a row of its own between the
  two members it separates, with its length: clicking it zooms to the
  gap, and its buttons offer the fix (bring here the member that goes
  on, fill it along the streets). Hovering either side of a gap draws a
  dashed red line on the map; clicking a warning above the list jumps to
  the next issue.
  Clicking a mark opens its menu, **Zoom here** first: it zooms to what
  the mark is about even when that is already in sight, and a gap's
  dashed line stays until you click the map.
  Where a route splits into ways with the `forward` or `backward` role,
  going one way along some and coming back along others, the bar shows
  two lanes that part and meet again; a way the route goes along against
  its role gets an orange arrow and a button to change the role.
  In a superroute, each downloaded route is a row of the bar, joined to
  its neighbors by where it starts and ends; one with breaks of its own
  gets an orange ring, and clicking it offers to open that route.
  Members with the role `alternative`, `excursion`, `approach` or
  `connection` are drawn on the right, apart from the main line: they
  can leave the route anywhere, so they only show a gap (measured to the
  nearest point of the route) when nothing joins them to it. An
  alternative joined at one end only gets a note, not a warning. With
  the pointer on one of these members, white dots on the map show where
  it joins the rest of the route.
  Places by the route have nothing to join, so the bar leaves them out:
  stops and platforms, and members with a role such as `parking`,
  `station`, `guidepost`, `information` or `trailhead`. Points are left
  out too.
  Ways that close into a ring together, one after another in the list,
  are joined by a loop on the right of the bar (a closed way alone has a
  circle). A way or route joined to neither of its neighbors is a short
  line without an arrow, as which way it goes isn't known.
- **Sort and reverse**: the **Sort** icon in the Members header orders
  the whole relation, or right-click a member for **Sort from here**
  (keeps earlier members fixed and orders the rest — useful when a route
  crosses itself). In a superroute, its downloaded routes are ordered
  the same way, each after the one it starts from. Alternatives,
  excursions, approaches and connections go after the main line, in the
  order they had. The points of a hiking, fitness or similar route are
  ordered too: the `start` first, the `stop`, `end` or `finish` last, and
  between them the points of each role by number (`ref`) when they all
  have one, else by how far along the route they are, the way its ways
  are listed when they already go one after another (round a loop too).
  They stay as they are if the route has gaps, or if the numbers some of
  them have don't follow it either way. Public transport stops keep
  their order. The
  **Reverse** icon
  beside it flips the member order while keeping route stops at the
  front, each stop position with its platform in the order they had,
  and preserving roles. When members aren't downloaded, a yellow
  download icon with their number fetches them; for a superroute or a
  route master, its routes come whole, with their ways.
- **Multi-member editing**: click members with `⇧` (range) or
  `Ctrl` / `⌘` (toggle); selected members highlight in amber on the map.
  The toolbar above the list moves them up/down or to the top/bottom,
  reverses their order, assigns a role, zooms to them, selects them on
  the map, or removes them. When the list has focus: arrow keys navigate
  (`⇧` extends selection), `Alt` / `⌥` + arrows move selected members,
  `Ctrl+Alt` / `⌥⌘` + arrows move them to the top or bottom, `Delete`
  removes them, `Enter` edits the role, and `Esc` clears the list
  selection. A role typed in one of the selected members' role field
  goes to all of them.
- **Copy and paste members**: `Ctrl+C` / `⌘C` in the list (or Copy in
  a member's right-click menu) copies the selected members with their
  roles, also those not downloaded. In another relation, `Ctrl+V` /
  `⌘V` in its list pastes them below the selected members, else at the
  end; a member's right-click menu pastes them above or below it, and
  the paste button by Members works with no member there yet. One undo
  step.
- **Role suggestions**: a member's role field lists roles as it gets
  focus, narrowed as you type: first those of similar relations in the
  data (same `type`, and the same value of the key it names, such as
  `route=hiking`), then the preset's, then the most used for that
  `type` on taginfo. Click one, or pick it with the arrows and `Enter`.
- **Drag to reorder**: drag any member (or a group of selected members)
  to a new position; the list auto-scrolls near the edges, and `Esc`
  cancels.

### Adding and building relations on the map

- **Member of / Add to relation**: when objects are selected, **Member
  of** shows which relations contain them (with counts when multiple
  objects are selected), `✕` removes them, and `+` adds the remaining
  selected objects. Clicking a relation there selects it, with its
  members list scrolled to the objects you had selected, which stay
  selected in the list. **Add to relation** suggests nearby relations before
  you even type and inserts route ways where they connect.
- **Build on the map**: turn on the pointer button in the **Members**
  header to click objects directly on the map to add them (clicking an
  existing member removes it). New members insert after the currently
  highlighted list item (advancing the highlight as you go); if none is
  highlighted, route ways insert where they connect and other objects go
  at the end. Press `Backspace` to undo the last click, or `Enter` /
  `Esc` to finish. When the Public transport module is enabled, transit
  routes offer their own dedicated route-building flow.

## Focus mode and history

- **Focus mode**: the right-panel header displays the selection's type
  (**Mixed types** when mixed) with its icon and the object's name
  under it, a line with its id, version, state and who edited it last,
  and its count and measurements (length, area and perimeter, or a
  point's latitude and longitude: drag either sideways to nudge the
  point, ten times as fast with `Shift`, `Esc` while dragging to leave
  it where it was; or double-click to type, the point moving on `Enter`
  and `Esc` taking the typing back, or paste a pair into either; the
  buttons after them swap them, when they came the other way round, and
  copy them as a pair). Click the focus button beside the type
  — or use **View → Focus on the Selection** — to hide everything
  else on the map while you work. While focus mode is active, the top of
  the right panel shows how many objects are in focus, with **Select
  all** and **Focus mode off**.
- **Edit history** (left panel, clock tab): lists every edit in this
  session; click any entry to jump directly backward or forward to it.
- **OSM History (`H`)**: shows every version of the selected object on
  openstreetmap.org.

Validation and uploading are covered in
[Checking and uploading](checking-and-uploading.md).
