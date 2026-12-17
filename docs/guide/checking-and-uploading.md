# Checking and uploading

English · [Español](es/checking-and-uploading.md)

Mapache validates your edits as you work and lets you review every
change before uploading. By default, uploads go to the OSM *development
server* (a testing sandbox with scattered sample data) until you select
openstreetmap.org in **Settings → Services**. Switch to
openstreetmap.org first when you're ready to edit real map data.

## Issues

The **Issues** tab (`⚠` in the left panel) lists problems found in
objects you created or modified: unjoined crossings, deprecated tags,
likely typos, duplicate nodes, unclosed areas, untagged objects, and
values that don't fit their field (such as an invalid Panoramax photo
ID).

A route you touch (hiking, cycling, bus…) is compared with how it was
before your edits. When a way you moved, shortened or split, or a member
you removed or moved, leaves two of its ways apart where they joined
before, the tab warns *Route broken by your edits* and says where: the
gap in meters between the two ways, a way that now starts or ends in the
middle of another, ways that now lead nowhere. Gaps the route already
had are not reported, nor its members that aren't downloaded: routes are
often mapped or downloaded incomplete. Undoing the edit takes the
warning away. The relation's members list shows every break, old or
new, in its continuity column. A superroute (a long route made of
routes) is checked the same way, between its routes: one that no longer
starts where the one before it ends is a gap. A route tagged
`roundtrip=yes` whose way back doesn't reach where it started gets the
warning *Round trip that doesn't close*, with the distance between its
two ends; only when the route is all downloaded and has no gaps, since
a gap already explains it. A route along a way closed to it gets *Route
along a way closed to it*: a bicycle route on a way with `bicycle=no`,
or with `access=no` and nothing more specific for bicycles; the same for
walking, horse and bus routes. Only `no` counts (`bicycle=dismount`
or `private` don't), and not where access changes with the time
(`:conditional`).

A turn restriction you touch, or whose roads you touch, is checked too:
that it has its `from`, `via` and `to`, and that the two roads end at
the `via`, a junction or a road. If you delete one of its roads, detach
it from the junction or make it run past it, the tab warns *Turn
restriction broken by your edits* and says what is wrong. Repair it, or
delete it if the turn no longer exists (an incomplete one has a
**Delete** button). One that was broken already gets *Turn restriction
is broken* or *Turn restriction is incomplete*. These are warnings; only
a broken restriction you created yourself is an error. Restrictions with
members that aren't downloaded are not checked.

A route of a node network (`network:type=node_network`, numbered
junctions with a route from each to the next) gets *Node network route
that doesn't end at a node* when one of its ends isn't a network node of
its kind: one with `rwn_ref` or `rwn_name` for a walking route
(`network=rwn`), `rcn_ref` or `rcn_name` for a cycling one, and so on
(a local network's, `lwn_ref`, will do too). A junction may be split
into several nodes with the same number. A route with more than two
different numbers along it gets *Node network route through more than
two nodes*. Both only when the route is all downloaded and has no gaps,
and not for routes with `state=connection` or `state=proposed`.

Click any issue to frame it on the map. **Fix** repairs it as an
undoable edit. Click the eye icon to ignore a warning (right-click to
ignore all warnings of that type, or disable the underlying check or
pack rule permanently); errors cannot be ignored. **Settings →
Validation** lists everything you've ignored so you can restore
individual items later. Multiple instances of the same problem fold into
a group showing the count and source module or pack, with a button to
select them all.

An issue about one key also shows under that key's field and tag in the
properties panel when the object is selected, with its fix as a button:
a value that doesn't fit its field (a website or email that isn't an
address), an invalid phone number or opening hours, a module's check on
a tag, a pack's rule. The key comes from the rule itself: the key its
fix changes, the key it says is missing, or the key it checks. The
field is outlined in the issue's color: yellow for a warning, red for an
error, grey for a note. A warning or an error also hides its **Open**
link. This shows for any object you select, edited or not.

![The Issues tab with an outdated tag, its Fix button beside it](images/issues.jpg)

## Review & Upload

**Review & Upload** (cloud button, `Ctrl+⇧+U` / `⇧⌘U`) lists every
created, modified, and deleted object, highlights them on the map, shows
the validator's verdict (errors block uploading), and suggests a
changeset comment. Under **Source**, it suggests imagery layers that
were visible while you edited (excluding maps rendered from OSM data) —
click any to add it. **Recent**, under the comment, the source, and the
tags, offers the last ten you uploaded with on that server; nothing is
filled in until you pick one.

- **Inspecting changes**: hover over a modified object in **Review &
  Upload** or the **Changes to upload** tab to preview the exact diff on
  the map: its previous geometry (dashed), added vertices (green),
  removed vertices (red `✕`), and moved vertices (orange, with a line
  from their previous position).
- **Reverting one object**: the arrow at the right of its row (shown
  under the pointer) puts it back as it was loaded, leaving nothing of it
  to upload, without undoing what you did after it. It is there when
  only its tags or its place changed (a way: its tags and the untagged
  vertices that moved), in this session: not for a way whose vertices
  were added or removed, a relation whose members changed, new or
  deleted objects, or changes from a recovered session. **Undo** brings
  the change back.
- **All changes go together**: an upload sends every pending change of
  the layer, so an edit that touched several objects (a split, a join)
  never reaches the map half done. To keep unrelated work in separate
  changesets, upload after each piece of work.
- **`.osc` export**: **Export .osc…** saves the pending changes to a file instead of uploading. The file
  says which server its objects came from, so it reopens ready to upload
  there. A file from another editor (or exported by an earlier Mapache)
  doesn't say it: click **Check it against** (here, or in the layer's
  menu in Layers) to verify its objects and versions on the target
  server before uploading. Until then, downloads go into a new layer instead of that
  one.
- **Automated edits**: when 10 or more objects were changed
  automatically (with **Find and Replace in Tags**, a macro, sidewalks
  generated for many streets or an AI agent), the review window flags it
  as a potential automated edit and names what changed them. A building
  or a road counts as one object, however many vertices it has. Unless
  you checked each object yourself, follow OSM's
  [Automated Edits code of
  conduct](https://wiki.openstreetmap.org/wiki/Automated_Edits_code_of_conduct).
  Clicking **Mark as mechanical** adds `mechanical=yes` and a
  `description` tag where you link to the wiki documentation page.
  Nothing is added unless you click it. Recovered and saved sessions
  (`.mapache`) remember which changes were automatic; `.osm` files do
  not. See also [Automation](automation.md).
- **Interrupted uploads**: if your connection drops and Mapache cannot
  tell whether an upload reached the server, it pauses further uploads
  until you click **Check the changeset again**, preventing duplicate
  object creation.
- **Limit of changes per hour**: openstreetmap.org takes a limited
  number of changes per hour from each account: 1,000 from a new one,
  growing to 100,000 in the week after its first upload. The review
  window warns you when your changes don't fit in what is left of this
  hour, and says when they will. The figure is approximate: an account
  that was blocked or reported gets less. When an upload reaches the
  limit, it stops, and whatever was not uploaded stays pending. Keep the
  layer open and upload again in an hour. Uploads of over 1,000 changes
  go in parts, so part of one may already be on the map: with a new
  account, upload often and in small amounts.
- **Area of a changeset**: openstreetmap.org also limits how large an
  area one changeset covers. For a new account, its width and height can
  add up to 3 degrees (some 300 km), and the limit grows during the
  first month. Upload the edits of one place before moving to another.
  If an upload is refused for this while adding to an open changeset,
  upload to a new one. Otherwise, revert the edits of one of the places,
  or keep the layer and upload it in a few days.

### Upload conflicts

If someone else modified an object on the server after you downloaded
it, the upload stops and opens the **Conflicts** resolver. For each
conflicting object, Mapache compares your version against the server's
latest version — tags, geometry, and relation members — so you can keep
your version, keep the server's version, or pick individual changes
before retrying the upload.

![Review changes: three new objects, no problems found, the suggested changeset comment](images/review.jpg)

## Accounts and changesets

**Settings → Services** lists all of your accounts across any server
(for example, your regular mapping account and a separate import
account). Each row shows its server (the development server is tagged
**Test**) and sign-in status. To add an account, choose the server,
enter your username, and click **Add account**, then click **Sign in…**
to authorize in your browser — Mapache never sees your password. **Sign
out** keeps the account listed; `✕` removes it.

The selected account determines which server downloads come from and
uploads go to, and switching to openstreetmap.org asks for confirmation.
When multiple accounts are signed in on the same server, **Upload as**
in **Review & Upload** selects which account sends the changeset.

Because sign-in uses your browser's active session on the site, if you
are logged into a different OSM account there, Mapache rejects the
mismatch and shows a sign-out link so you can switch accounts in the
browser and try again.

**File → Your changesets** lists your recent changesets so you can read
discussions, post comments, upload into an open changeset, or close it.

## Packs

Presets, tag links, validation rules, and ontology profiles are
distributed as **packs**, managed in **Settings → Packs**, where you can
toggle each one on or off:

- **Default packs**: four packs are installed and kept up to date
  automatically by Mapache:
  - **Mapache**: built-in tag checks (color values; phone numbers not
    separated by `;`, or an email or a website in a phone key; lane
    tags the OSM wiki calls mistakes, such as `lanes=0`) and links for
    `url` and `contact:email`.
  - **iD's presets**: object presets, form fields, and deprecated tags.
  - **Mapache for iD's presets**: extensions on top of iD's presets,
    for multi-value and numbered keys, and for crossings tagged with
    `crossing:markings` and `crossing:signals` (runs iD's presets inside it; if
    both are disabled, only presets from other packs appear).
  - **Tag links (`tag2link`)**: clickable external links beneath tag
    values in the Tags table.

  Until downloaded, built-in copies ship inside Mapache. Default packs
  can be disabled, but not removed.
- **Getting more packs**: install packs from the catalog, from a URL, or
  from a local file (**Add a file…**). Newly installed catalog packs
  start disabled so you can review them first; JOSM rule files and JOSM
  preset files are converted and enabled right away. Packs with
  non-open licenses ask for your confirmation before installing. A pack
  added from a local file reinstalls automatically whenever you save
  that file. Ontologies in OWL + SHACL or JSON Schema require the
  [Ontologies](modules/ontologies.md) module to convert them.
- **Customizing a pack**: each pack lives in `packs/<id>/` inside
  Mapache's settings folder. If you edit its files by hand, the pack is
  badged **Edited** and a **Restore** button reverts it. Next to each
  pack, the **Duplicate** icon button creates an independent copy that
  updates won't overwrite (replacing the original), while the **Extend**
  icon button creates a small override pack on top of it so upstream
  updates continue to arrive.

To author your own pack, see [`packs/README.md`](../../packs/README.md).

## Validation rules of your own

**Settings → Validation** lets you toggle built-in checks and change
their severity (**Error**, **Warning**, **Info**, or **Default**).
Structural integrity checks (ways with fewer than two nodes, references
to deleted objects, broken multipolygons, empty relations) always stay
on. **Packs' rules** lets you toggle or change the severity of rules
from any enabled pack; your overrides are stored separately so pack
updates keep them (**Settings → Packs** counts overrides under each
pack, with **Discard** to reset them).

- **JOSM validator rules**: under **Other packs** in **Settings →
  Packs**, click **Get JOSM's rules** to download JOSM's tag checks as a
  local pack (**JOSM's rules**). **Add a file…** and the URL field do
  the same for any JOSM MapCSS rule file (`.mapcss`). Most rules compile
  into simple tag checks; rules that inspect other objects or
  expressions run directly as JOSM wrote them and are listed in the
  pack's notes.
- **My rules (no MapCSS needed)**: create a rule in **Settings →
  Validation** by writing a tag query (such as `highway -surface`), the
  message to show, its severity, and an optional fix
  (`surface=asphalt -surface:note`). Click **Try on the data** to test
  what it flags right away.
- **My MapCSS**: write custom MapCSS rules directly. All of your custom
  rules live in a local pack named **My rules**, which you can toggle as
  a group in **Settings → Packs**.
