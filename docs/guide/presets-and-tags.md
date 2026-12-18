# Presets and tags

English · [Español](es/presets-and-tags.md)

Presets give each type of feature a human-readable name and a structured
form, so you can tag a café or a bus stop without memorizing OSM keys.
All of iD's presets and fields are built into Mapache as a default pack
(**iD's presets** in **Settings → Packs**).

## Presets

Click the type's name at the top of the right panel (**Restaurant ▾**,
for example) to browse your starred presets and recently used ones;
typing filters the list with favorites shown first. Click the star next
to any preset to favorite or unfavorite it. Presets that only apply to
another geometry appear grayed out so you can see why they aren't
selectable (for example, *Building* only applies to areas, not points).

When you select a node that belongs to a line or area, Mapache also
suggests features commonly placed there (matching iD's presets): towers
and poles along a power line, or an entrance on a building's wall. These
rank first when you type, so typing `t` on a power line puts *Power
Tower* at the top. If a node connects multiple ways, features suggested
by more of those ways appear first.

Some presets and fields apply only in specific countries (such as a Blue
Plaque in Britain and Ireland, the CAI hiking scale in Italy, or
Germany's crossing-marking tags). Mapache filters them automatically
using its built-in country boundaries. On a fictional map
(OpenGeofiction), where real-world countries do not apply, all presets
remain available and global field variants are used. Fields also adapt
to geometry — *Elevation* appears on a peak, not on a hiking route.

![Searching with Ctrl+K / ⌘K: the bakery preset among the results, the selected shop's fields on the right](images/presets-search.jpg)

The **Marked Crossing**, **Unmarked Crossing** and **Crossing With
Traffic Signals** presets write `crossing:markings` and
`crossing:signals`. The values of `crossing=*` for this have been
deprecated since December 2026: crossings that have them are still
recognized, and choosing a type replaces them.

Form fields make common tagging patterns quick and consistent:

- **Lists** (cuisines, payment methods, fuel types, etc.) appear as chips
  with **+ Add**, whose choices are in alphabetical order. Start typing
  to narrow them down, and press Enter to add the first one. Lists of
  keys under a prefix, such as **Currency Types** (`currency:EUR=yes`),
  offer the ones used in your data and across OpenStreetMap.
- **Multilingual names** can be added with the **+** and languages button at the right of the name.
- **Wikidata fields** search Wikidata live and display items by their
  human-readable label.
- **Date fields** include a **Today** button.
- **Addresses** have the parts, in the order, used in the object's
  country: prefecture, ward and block in Japan, street, number and unit in
  Spain, both house numbers in Czechia and Slovakia. A part the object
  already has (such as `addr:suburb` in Berlin) always has its own box.
  Hover over a box to see its name and key. Where an address goes by its
  street or by a place without street names, the arrow next to the box
  chooses which one is written (`addr:street` or `addr:place`). Those
  boxes list the names around the object, nearest first: streets and
  squares within 200 m, places (hamlets, neighborhoods, islands) within
  1 km, and the ones nearby addresses use. Picking a place from the list
  writes `addr:place`. **City** and **Postcode** list the ones of
  addresses within 1 km and of the area the object is in. Those on the
  same street come first (**Same street**): check the postcode all the
  same, since it can change along a street. Only downloaded data is
  searched.
- **External service IDs** (such as a Panoramax photo or an Instagram
  account) have a link icon at the right end of their field, and values
  that look invalid are flagged. Multi-value keys (`panoramax=a;b`) get
  a chip per value under the field, each opening its own; numbered keys
  (`panoramax:1`, `panoramax:2`…) appear underneath with their own
  links. Keys without a dedicated field show their links (**Open**)
  under their row in the Tags table.
- **Websites, emails, and phone numbers** open from the link icon at the
  right end of their field: websites open in your browser (`example.com` opens as
  `https://example.com`), emails in your mail app, and phone numbers in
  your system's calling app. Multiple values separated by `;`
  (`phone=+34 600 000 000;+34 911 000 000`) each get their own chip
  under the field.
  Many other keys link out directly beneath their row in the Tags table
  (`wikipedia` to its article, `mapillary` to its image), just like
  osm.org and JOSM — these come from the default **Tag links
  (tag2link)** pack in **Settings → Packs**, which you can turn off at
  any time. Only web URLs, email addresses, and phone numbers are ever
  opened.

Click any section header in the right panel (**Fields**, **Tags**,
**Member of**, **Members**, and module panels) to collapse or expand it.
Drag the grip handle on the right side of a header to reorder sections;
your layout is saved automatically.

**JOSM presets**: active presets come from the packs enabled in
**Settings → Packs** (iD's by default) and are listed under **Settings →
Tagging → Presets**. To load a JOSM tagging presets file (`.xml`, such
as those published on the JOSM wiki), use **Add a file…** or the URL
field under **Other packs** in **Settings → Packs**. Mapache converts
and enables it as a pack, preserving every language included in the
file, and you can toggle or remove it there like any other pack.

## Tags and the tag wiki

![The wiki card of highway=residential: its status, where it goes, how much it is used and what goes with it](images/tag-wiki.jpg)

- **Autocomplete and copy/paste**: keys and values autocomplete from
  your loaded data, taginfo (with usage counts), and active presets.
  Use `Ctrl+⇧+C` / `⇧⌘C` and `Ctrl+⇧+V` / `⇧⌘V` (or the buttons in the
  Tags header) to copy and paste tags as `key=value` lines. You can also
  switch the Tags table to **Edit as text** to edit raw `key=value`
  lines directly.
- **Session diff colors**: tags added in this session appear in green
  and modified values appear in orange; hover over a changed row to see
  its previous value.
- **Deprecated tags**: outdated tags are flagged above the table with a
  one-click **Upgrade tags** button.
- **OSM tag wiki**: click the book icon on any tag row (or field label)
  to view its OSM wiki card — description, status, usage count,
  applicable geometries, implied tags, commonly paired tags, and **Open
  in the wiki**. Pressing `Ctrl+K` / `⌘K` and typing a tag such as
  `highway=residential` opens the same card.
- **Offline wiki and privacy**: in **Settings → Tagging → Tagging help**,
  you can turn off online lookups (free text such as names and addresses
  is never sent) or click **Download the wiki for offline use**. With
  the offline wiki downloaded, the Tags table also highlights implied
  tags and shows one-click **Often with** suggestions.
