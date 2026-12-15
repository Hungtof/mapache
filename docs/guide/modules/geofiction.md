# OpenGeofiction (module)

English · [Español](../es/modules/geofiction.md)

> [!NOTE]
> **Early development.** This module works, but is still evolving and
> may change. Check its edits carefully before uploading.

[OpenGeofiction](https://opengeofiction.net) is a shared fictional world
mapped with the same software stack as OpenStreetMap. This module lets
Mapache edit it while keeping its data strictly isolated from real-world
OpenStreetMap data. Enable it in **Settings → Modules → OpenGeofiction**
(nothing appears while the module is off).

## Turning on OpenGeofiction mode

Enabling the module only makes OpenGeofiction available. To switch into
**OpenGeofiction mode**, open **Settings → Services**, sign in in the
**OpenGeofiction** box, and select it as the active server. Mapache asks
for confirmation and explains what changes:

- **Fresh session**: all open layers close and the clipboard and edit
  history clear (if you have unsaved edits, Mapache asks what to do
  first, just as when quitting). Any autosave from the other mode stays
  preserved so you can recover it when switching back.
- **Dedicated endpoints**: downloads, uploads, notes, place search, and
  Overpass queries all go to OpenGeofiction's own servers.
- **Isolated data**: files and sessions saved from OpenStreetMap cannot
  be opened, and "Edit" links from non-OpenGeofiction sites are blocked.
- **Real-world features disabled**: features built for Earth are turned
  off automatically (see [Good to know](#good-to-know)).

Each server keeps its own recent files, recent downloads, and "Pick up
where you left off" history in the Start Window. While active, an
**OpenGeofiction mode** banner stays visible at the top of the window,
and the Start Window confirms where uploads go. Select the OSM
development server or openstreetmap.org in **Settings → Services** (or
disable the module) to return to normal mode with a fresh session.

![OpenGeofiction mode active: top-bar badge, OpenGeofiction Carto imagery, and Start Window notice](../images/geofiction.jpg)

## Imagery and remote-control links

- **Background maps**: OpenGeofiction Carto (default) and OpenGeofiction
  Topo appear in the imagery list only in OpenGeofiction mode.
  Real-world Earth imagery is closed on switch and hidden from menus,
  the imagery browser, and remote-control links; only OpenGeofiction's
  maps and custom URLs you add remain available.
- **Download Area**: offers only OpenGeofiction while in its mode, and
  only OpenStreetMap servers in normal mode.
- **"Edit" links**: *Edit with Remote Control* links from
  opengeofiction.net, its wiki, and its overpass turbo load
  OpenGeofiction data. Clicking one in normal mode prompts to switch
  into OpenGeofiction mode first; clicking an OSM link while in
  OpenGeofiction mode prompts to switch back to normal mode (keeping
  your configured OSM server intact and loading the link into its own
  layer). If a browser omits the referring site, the link defaults to
  OpenGeofiction in OpenGeofiction mode, or prompts you to choose in
  normal mode. With the module off, OpenGeofiction links simply suggest
  enabling it.

## Keeping OpenGeofiction and OpenStreetMap separate

> [!IMPORTANT]
> OpenGeofiction's rules prohibit copying OpenStreetMap data, real-world
> geography, or real companies and brands into OpenGeofiction, and doing
> so can result in a block. Read its
> [site policies](https://wiki.opengeofiction.net/index.php/OpenGeofiction:Site_policies).

Mapache enforces strict separation between the two worlds:

- Each layer remembers its origin server and can never upload to the
  other world — not even newly drawn objects.
- Objects copied from one world cannot be pasted into a layer from the
  other; pasting into a new layer binds that layer to their origin map.
- A busy Overpass server never falls back to the other world's Overpass.

What Mapache cannot inspect remains your responsibility: text pasted
from other apps, files without server metadata, and external imports.
Note that an `.osm` file saved from an OpenGeofiction layer records its
server only for Mapache — another editor such as JOSM may offer to
upload it to whatever server it is configured for.

## Good to know

- **Real-world features turned off**: while in OpenGeofiction mode,
  Settings hides Earth-only options (OSM Overpass instances, imagery API
  keys, street-level photos), and Earth-based features stay disabled:
  the Brands module and its checks, Wikidata lookups and checks (its
  field acts as plain text), street-level photos, 3D terrain elevation
  (the ground renders flat), and Earth imagery. Traffic drives on the
  right unless a road sets `driving_side` or **Settings → Modules →
  Lanes** overrides it, and center lines are white unless that page
  says yellow.
- **OAuth registration**: signing in requires the build to include an
  OpenGeofiction OAuth client ID (official releases do; custom builds
  say so if missing).
- **GPS traces**: OpenGeofiction's sign-in does not expose private GPS
  traces, so **Your GPS traces…** is unavailable there.
- **Place search delay**: OpenGeofiction's place search index refreshes
  weekly, so newly mapped names can take a few days to appear.
