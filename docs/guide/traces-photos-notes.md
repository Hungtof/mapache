# GPS traces, photos and notes

English · [Español](es/traces-photos-notes.md)

Bring in tracks and photos you gathered on the ground alongside notes
reported by other mappers, and save your entire workspace in a session
file. Photos and notes are added as layers from **Layers → Photos and
notes → +**.

## Traces and photos

- **GPX files**: open a local `.gpx` file via **File → Open**
  (`Ctrl+O` / `⌘O`) or **Layers → Reference → +** to load it as a
  reference layer. Choose **Convert to data** (right-click the layer, or
  use the action bar on a selected track) to copy its tracks and
  waypoints into the active data layer as simplified ways and nodes
  ready to tag. Only do this with sources whose license permits OSM
  inclusion.
- **Your GPS traces on OpenStreetMap**: **Layers → Reference → + → Your
  GPS traces…** lists the traces you have uploaded to OSM (including
  private ones); click **Open** to add one as a reference layer. The
  first time, Mapache asks you to sign in again with permission to read
  your traces.
- **GPS traces in view**: in the same menu, loads all public OSM traces
  in the current viewport as a single reference layer. Identifiable
  traces appear as lines; anonymous traces appear as loose dots (OSM
  shuffles their points to protect privacy), which still show where
  people walk and ride. OpenStreetMap is about to give them only to
  signed-in mappers: if it refuses, sign in under **Settings >
  Services**.
- **Panoramax photos** and **Mapillary photos** (Mapillary works with
  Mapache's own token; a client token of yours in **Settings >
  Services** is used instead): click any dot to inspect the photo. If a source fails to load, the reason appears beneath its
  layer until it succeeds (open the
  [log window](getting-started.md#when-something-goes-wrong) from the
  bottom-left icon to see the exact URL and network error). Panoramax
  uses `api.panoramax.xyz` (the catalog across all Panoramax instances)
  by default; if your network blocks it or you prefer a specific
  instance, enter another server (such as `explore.panoramax.fr` — you
  can paste a browser URL directly) in **Settings → Services → Street
  photos**. You can also give the full address of a STAC API, such as
  `panoramax.ign.fr/api` or another server's `…/stac`: photos are
  searched at that address plus `/search` (a server that isn't
  Panoramax has no viewer, so its photos have no **Open on** link). If
  the server asks for a token, enter it under **Panoramax token**. It is
  sent as `Authorization: Bearer` only to that server, never to other
  hosts where its pictures may be stored.
- **Your photos…**: loads all JPEGs from a local folder, placed at
  their GPS coordinates and oriented along their compass bearing.

![Panoramax street photos and OSM notes as layers over the data, in the Photos and notes group](images/photos-notes.jpg)

## OSM notes

The **OSM notes** layer displays notes in the current area, grouped
under **My notes**, **Open**, and **Resolved**. When signed in with the
notes permission, you can comment on notes, resolve or reopen them, and
create new ones (press **N**, or click the note button in the top bar
while the layer is visible).

To get a note you can't solve out of the way, click **Hide** in its
window. It leaves the map and goes to the **Hidden** group, only for you
and also the next time you open Mapache. **Show again** (the eye on its
row, or the button in its window) brings it back.

## Sessions

**File → Save Session…** and **Open Session…** (or `Ctrl+O` / `⌘O`)
store your entire workspace in a single `.mapache` file, similar to
JOSM's `.joz`: all layers with their pending edits, background imagery,
map view, and open panels (undo history is not saved). **File → New
Session** starts from a clean slate.

**Autosave** writes unsaved edits every minute and offers to recover
them if Mapache closes unexpectedly. `.osc` change files open as
pending edits ready to review and upload.

If you quit (`Ctrl+Q` / `⌘Q`, closing the window, quitting from the
Dock, or logging out) or start a new session with unsaved or unuploaded
edits, Mapache asks how to proceed: **Save** each layer to its file,
**Save Session…**, **Review & Upload Changes…**, or discard the edits.
Edits kept in the session you just saved count as saved: it doesn't ask
about them until you change something again.
If the system terminates Mapache anyway, your edits are autosaved one
last time and offered for recovery on next launch.
