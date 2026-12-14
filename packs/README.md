# Packs for Mapache

A **pack** bundles OSM validation rules, feature classes (ontologies),
accessibility ratings, presets, form fields, or tag links into a single
unit. Mapache lists available packs in **Settings → Packs**, installs
them locally, and evaluates your data against every pack you enable.

Ontology packs (OWL + SHACL or OpenSidewalks-style JSON Schema) are
converted into Mapache's pack format by the **Ontologies** module when
it is enabled; JOSM validator MapCSS files (`.mapcss`) and JOSM preset
files (`.xml`) are always converted automatically.

Anyone can author a pack for a survey, local mapping guidelines, or a
community campaign — from scratch or by extending an existing pack.

## Contents

- [Writing a pack](#writing-a-pack)
- [A first pack](#a-first-pack)
- [The pack format](#the-pack-format)
  - [Top-level fields](#top-level-fields)
  - [Classes](#classes)
  - [Conditions](#conditions)
  - [Keys](#keys)
  - [Rules](#rules)
  - [Presets and fields](#presets-and-fields)
- [A pack as a folder](#a-pack-as-a-folder)
- [Extending a pack](#extending-a-pack)
- [Writing in Turtle: OWL + SHACL with `mapache:` terms](#writing-in-turtle-owl--shacl-with-mapache-terms)
- [Assessments](#assessments)
- [Mapping files](#mapping-files)
- [Exporting](#exporting)
- [Default packs and the catalog](#default-packs-and-the-catalog)
- [Adding a pack to the catalog](#adding-a-pack-to-the-catalog)

---

## Writing a pack

There are two authoring formats:

- **Native JSON pack format**: the format Mapache runs directly, either
  as one JSON file or as a folder of files
  ([A pack as a folder](#a-pack-as-a-folder)). Every feature is
  supported, no external vocabulary is needed, and Mapache reads it
  directly. **Start here.**
- **OWL + SHACL in Turtle**, extended with a few `mapache:` terms for
  OSM tag matching and rule strictness. Ideal if you already author
  ontologies and want a file other Semantic Web tools can also read.
  Mapache's **Ontologies** module converts it into a pack and reports
  any statements it did not recognize. See
  [Writing in Turtle](#writing-in-turtle-owl--shacl-with-mapache-terms).

Any installed pack can be exported to Turtle later, so starting in JSON
does not lock you in ([Exporting](#exporting)).

### Installing and live-reloading while you write

Install your pack file once via **Settings → Packs → Add a file…**, or
from the command line using `mapache-cli`:

```sh
mapache-cli do pack.install '{"path":"/path/to/rest-and-water.json","enable":true}'
```

Newly installed packs start disabled unless `enable` is set, so turn
yours on in **Settings → Packs**. While Mapache is open, every time you
save that file (or its mapping file), Mapache automatically reinstalls
it, announces the reload in the status bar, and immediately updates the
**Issues** tab, **Ontologies** panel, and **Analysis** tab. If a save
cannot be parsed (for example, a syntax error or incomplete write),
Mapache keeps the previous working version active and shows the error
beneath the pack in Settings until the next valid save. Changing `id` in
the file replaces the old pack and preserves its enabled state.

### Editing an installed pack

Installed packs live in `packs/<id>/` inside Mapache's settings folder
(`~/Library/Application Support/Mapache` on macOS, `%APPDATA%\Mapache`
on Windows, `~/.config/mapache` on Linux). You can edit their files by
hand — Mapache reads them as edited and marks the pack **Edited**, with
a **Restore** button to reinstall the original. To build on an existing
pack cleanly:

- **Duplicate** (icon button) creates an independent copy under a new ID
  that upstream updates will not overwrite.
- **Extend** (icon button) creates an empty extension pack on top of it
  ([Extending a pack](#extending-a-pack)) while continuing to receive
  upstream updates.

To inspect how a pack evaluates a feature, select it: the **Ontologies**
panel displays its matching classes, any unmet requirements, and
*near-miss* classes with the single tag missing (e.g. `"Not Bench: needs
amenity=bench"`). To evaluate an entire area, enable the **Analysis**
module and open the **Analysis** tab.

---

## A first pack

Suppose a walking group wants to survey benches and drinking water along
its trails. Save the following as `rest-and-water.json`:

```json
{
  "format": "mapache-pack/1",
  "id": "rest-and-water",
  "name": { "en": "Rest and water", "es": "Descanso y agua" },
  "description": { "en": "Benches and drinking water along walking routes." },
  "version": "1",
  "licence": "CC0-1.0",
  "attribution": "My walking group",
  "properties": {
    "surveyed": {
      "type": "date",
      "need": "expected",
      "reason": { "en": "the survey records when each one was seen" }
    }
  },
  "classes": [
    {
      "id": "rest_stop",
      "abstract": true,
      "geometry": ["point", "vertex"],
      "properties": { "check_date": "surveyed" }
    },
    {
      "id": "bench",
      "parent": "rest_stop",
      "label": { "en": "Bench", "es": "Banco" },
      "match": ["amenity=bench"],
      "properties": {
        "backrest": { "need": "expected", "type": "boolean" },
        "seats": { "type": "integer", "min": 1, "max": 30 },
        "material": {
          "values": ["wood", "metal", "stone", "concrete", "plastic"],
          "open": true
        }
      }
    },
    {
      "id": "drinking_water",
      "parent": "rest_stop",
      "label": { "en": "Drinking water", "es": "Agua potable" },
      "match": ["amenity=drinking_water"],
      "properties": {
        "bottle": { "need": "expected", "type": "boolean" },
        "fee": {
          "need": "suspicious",
          "reason": { "en": "public fountains are free" }
        }
      }
    }
  ],
  "rules": [
    {
      "id": "water-by-a-bench",
      "near": { "class": "drinking_water", "of": "bench", "within": 50 },
      "severity": "info",
      "reason": { "en": "walkers rest where they drink" }
    }
  ]
}
```

How each piece works:

- `rest_stop` is **abstract**: objects never match it directly, but its
  child classes inherit its allowed geometry (`point` or `vertex`) and
  its `check_date` property.
- `check_date` references the shared property `surveyed` defined at the
  top: an expected ISO date with an explanation.
- `bench` matches objects tagged `amenity=bench`. It expects a yes/no
  `backrest`, validates `seats` as an integer between 1 and 30, and
  suggests common `material` values (`"open": true` reports other values
  as info rather than warnings).
- `drinking_water` expects `bottle`, and marks `fee` as **suspicious**
  (informational prompt to double-check, not an error).
- The `water-by-a-bench` rule flags drinking water with no bench within
  50 m as info.

Install `rest-and-water.json`, enable it, and select a bench tagged
`seats=40` and `material=bamboo`. The **Ontologies** panel will report
that `backrest` and `check_date` are missing, `seats` is outside 1–30,
and `bamboo` isn't one of the suggested materials. Raise `max` to `50`,
save the file, and the `seats` issue disappears immediately.

To share your pack, send the JSON file (or folder) — anyone can install
it the same way. To contribute it to Mapache's catalog, see
[Adding a pack to the catalog](#adding-a-pack-to-the-catalog).

---

## The pack format

A pack is a JSON object. Localized text fields (`name`, `label`,
`reason`, `description`, `say`…) accept either a plain string (treated
as English) or a language map (`{ "en": "Bench", "es": "Banco" }`);
Mapache shows the user's language and falls back to English. Misspelled
fields inside a class, key definition, or rule are rejected so typos
never slip through silently. Unknown top-level fields are ignored for
forward compatibility.

Note that the JSON schema field name for license is spelled `"licence"`.

### Top-level fields

| Field | Description |
| --- | --- |
| `format` | `"mapache-pack/1"` (required; `"mapache-ontology/1"`, the earlier format name, is still accepted) |
| `id` | Unique pack identifier using letters, digits, `-`, `_`, `.` (required) |
| `name` | Display name (required) |
| `description` | Short summary of what the pack provides |
| `version` | Version string shown in Settings and compared by the catalog |
| `licence` | SPDX license identifier (`CC0-1.0`, `MIT`, `CC-BY-4.0`…) or text |
| `attribution` | Author/project credit displayed alongside the pack |
| `source`, `homepage` | Upstream source URL and project homepage |
| `extends` | Base pack ID or ontology IRI to extend ([Extending a pack](#extending-a-pack)) |
| `iri` | Ontology IRI (preserved when converted from OWL/Turtle so `owl:imports` can reference it) |
| `classes` | Feature classes ([Classes](#classes)) |
| `properties` | Shared key definitions by ID so classes can reuse them |
| `rules` | Cross-class, spatial, graph, or plain query rules ([Rules](#rules)) |
| `assessments` | Accessibility ratings by user profile ([Assessments](#assessments)) |
| `mapcss` | Raw JOSM MapCSS rule files run verbatim: `{"file": "mapcss/<name>.mapcss", "rules": [ids]}` (used for rules an importer cannot lower into plain rules) |
| `presets`, `fields`, `deprecated` | Tagging presets, form fields, and deprecated tag upgrades ([Presets and fields](#presets-and-fields)) |
| `checks` | Overrides for Mapache's built-in validator checks by code (as listed in **Settings → Validation**): `{ "crossing_ways": { "off": true }, "fixme": { "severity": "error" } }`. `"off": false` enables a check that starts off. Structural integrity checks (`degenerate_way`, `empty_relation`, `deleted_reference`, `multipolygon_unclosed`, `multipolygon_inner_outside`) always stay active at their own severity |

### Classes

| Field | Description |
| --- | --- |
| `id` | Unique class ID within the pack (required) |
| `label`, `description` | Human-readable class name and description |
| `match` | List of conditions that must all hold for an object to match ([Conditions](#conditions)) |
| `parent` | Parent class ID: child requires the parent's conditions and inherits its geometry and key definitions |
| `abstract` | `true`: serves only as a parent class and is never matched directly |
| `geometry` | Allowed geometries: `point` (standalone node), `vertex` (node of a way), `line`, `area` (closed way or multipolygon), `relation`. If omitted, inherits from parent, else allows any geometry |
| `properties` | Map of OSM keys to constraints ([Keys](#keys)) or shared property IDs |
| `closed` | `true`: reports keys not listed in `properties` (opt-in via **Settings → Validation**) |
| `same_as` | Built-in or module check ID that already flags geometry mismatches; skips this class's own geometry finding while that check is active |

An object belongs to every class whose `match` conditions and `geometry`
fit, as well as their parent classes. Only the **most specific**
matching classes (most conditions, then deepest in the hierarchy) have
their keys checked: a sidewalk is checked as a sidewalk, not a second
time as a generic footway. Tags matching a class on the wrong geometry
(such as a sidewalk mapped as a point) are reported as info.

A key in `properties` can specify alternatives (`addr:street|addr:place`,
where any one satisfies the requirement) and wildcard prefixes
(`sidewalk|sidewalk:*`, which matches `sidewalk:left=no`).

### Conditions

Conditions use the same tag query syntax as the command bar and **Select
by tags** ([Tag queries](../docs/guide/editing.md#tag-queries)). Every
term in a class's `match` array must hold.

| Condition | Matches when the object… |
| --- | --- |
| `highway=footway` | has that exact value |
| `highway=footway\|path` | has one of those values |
| `kerb`, `-name` | has the key (any value) / lacks the key |
| `name!=Main`, `name~main` | has another value / contains the substring (case-insensitive) |
| `ref~/^A-?\d+$/`, `ref~/^a/i` | matches a regular expression (`i`: case-insensitive) |
| `width>=1.5m`, `maxspeed<30km/h`, `lanes>2` | passes a numeric comparison (`>`, `>=`, `<`, `<=`) in the written unit (no space before unit; `150cm` = `1.5m`; non-numeric values fail) |
| `\|incline\|>8%` | same numeric comparison ignoring sign (uphill or downhill) |
| `type:way`, `closed`, `untagged` | has that element type / is a closed way / has no tags |
| `only:highway,name` | has no keys other than those listed |
| `in:way`, `in:type=route`, `-in:relation` | is a node of a way / member of a matching relation / not so |

Supported units: `m` (`cm`, `mm`, `km`, `ft`, `in`, `mi`), `km/h`
(`mph`, `knots`), `t` (`kg`, `lbs`), `%`, `°`. Quote values containing
spaces (`name="Main Street"`); quoted values are matched literally
(`turn:lanes="left|through"`).

### Keys

Constraints a class places on a single key. Every field is optional — a
child class only specifies fields it overrides from its parent.

| Field | Description |
| --- | --- |
| `need` | `required` (warning when absent), `expected` (info when absent), `optional` (default, no presence check), `suspicious` (info when present), or `forbidden` (warning when present) |
| `values` | Allowed values (other values produce a warning; case/whitespace-only mismatches like `Asphalt` offer an automatic fix) |
| `open` | `true`: treats `values` as suggestions so unlisted values report info instead of warnings |
| `type` | `text`, `number`, `integer`, `boolean` (`yes`/`no`), `date` (ISO 8601, partial dates like `2024` or `2024-05` allowed), `url`, `wikidata` (`Q42`), `list` (`;`-separated items validated individually) |
| `min`, `max` | Numeric bounds in `unit` |
| `unit` | `m`, `km/h`, `t`, `ratio` (`5%` = `0.05`), `deg`: values are compared after unit conversion (`200 cm` = `2 m`) without rewriting |
| `pattern` | Regular expression that the entire value must match |
| `replace` | Deprecated values with replacement tags offered as one-click fixes: `{ "zebra": { "tags": ["crossing:markings=zebra"], "reason": "…" } }`. Removes the original key unless overwritten; optional `same_as` skips the replacement while a matching built-in check is active |
| `replaced_by` | Target key for a `forbidden` key (the one-click fix moves the value there) |
| `reason` | Human-readable explanation displayed with the issue |
| `severity` | `error`, `warning`, or `info`, overriding `need`'s default. Use `error` sparingly — errors block uploads |
| `element` | ISO 19157 data quality element override (see [Rules](#rules)) |
| `same_as` | Built-in or module check ID (e.g. `sw_surface`) that already covers this key; skipped while that check is active |

Mapache never writes to your data automatically — fixes run only when
the user clicks them.

### Rules

Each rule is an object with a required `id`, exactly one rule clause
from the table below, and optional `reason`, `severity`, `element`, and
`same_as`. The `id` identifies the rule in issues and lets extension
packs replace or drop it cleanly. (In legacy `mapache-ontology/1` packs,
rules without an `id` receive a deterministic ID like
`disjoint-sidewalk-curb_ramp` or `when-3` on install.)

| Rule | Reports… |
| --- | --- |
| `"disjoint": ["a", "b"]` | an object matching both classes (warning) |
| `"implies": { "class": "a", "tags": ["oneway=yes"] }` | redundant tags already implied by the class (info) |
| `"older_than": { "class": "a", "years": 5 }` | objects of the class not edited within that many years (info) |
| `"nodes_of": { "class": "crossing", "node_class": "kerb", "min": 2, "at": "ends" }` | a way of `class` with fewer than `min` nodes of `node_class`, at `"ends"` or `"any"` (default) |
| `"on": { "class": "kerb", "way_class": "crossing" }` | a node of `class` not belonging to any way of `way_class` |
| `"connected": { "class": "sidewalk", "to": ["footway", "street"] }` | a way of `class` sharing no node with any way of the listed classes |
| `"inside": { "class": "bench", "area_class": "park" }` | an object of `class` outside all areas of `area_class` (closed way or multipolygon) |
| `"near": { "class": "drinking_water", "of": "bench", "within": 50 }` | an object of `class` with no object of `of` within `within` meters |
| `"when": "highway maxspeed~/mph$/", "say": "{1.tag} in miles"` | any object matching the query, with `say` as the message (warning; no class required) |

In a `when` rule, ` | ` separates query alternatives (as in
[Conditions](#conditions)). `say` can be a string or language map and
supports `{0.key}`, `{0.value}`, and `{0.tag}` (`key=value`) for the
first term of the matching alternative, `{1.…}` for the second, and so
on. `reason` appears beneath the message.

A `when` rule can include an optional one-click `fix`:

```json
{
  "id": "decimal-comma",
  "when": "height~/,/",
  "say": "{0.key} with a decimal comma",
  "fix": { "tags": { "{0.key}": "{0.value|replace(',', '.')}" } }
}
```

- `tags` sets each key (`null` removes it). The fix button displays the
  tag change (`height=7.5`) unless `label` overrides it.
- Instead of `tags`, `action` and `params` can invoke any data-editing
  action (`edit.…`, `tool.…`, `relation.…`; see
  [Actions](../docs/guide/actions-and-mcp.md)) on the flagged objects
  (`label` is required in this case).

Template expressions support piped filters applied left to right:

| Filter | Result |
| --- | --- |
| `replace(',', '.')` | replaces every `,` with `.` |
| `regex('^(\d+) ?mph$', '${1} mph')` | regex substitution (`${1}` = first capture group) |
| `lower`, `upper`, `trim` | lowercase, uppercase, or strip surrounding whitespace |

Use single quotes around filter arguments (`\'` escapes a quote, `\\`
escapes a backslash).

`nodes_of`, `on`, `connected`, `inside`, and `near` default to
`warning`. `implies`, `older_than`, and `closed` on classes start
disabled until turned on in **Settings → Validation**, though the
**Analysis** tab always counts them in its quality elements.

Every issue maps to an ISO 19157 data quality element (overridable via
`element`): `omission`, `commission`, `conceptual_consistency`,
`domain_consistency`, `topological_consistency`,
`non_quantitative_attribute`, `classification_correctness`, or
`temporal_validity`.

### Presets and fields

Presets in an enabled pack appear in **Change type…** and search
alongside iD's presets (which are themselves a pack). A pack can contain
only presets, only checks, or both.

Example preset and field inside a pack:

```json
{
  "fields": [
    {
      "id": "trail_blazes",
      "key": "osmc:symbol",
      "type": "text",
      "label": { "en": "Trail blaze symbol", "es": "Símbolo de baliza" },
      "placeholder": "red:white:red_bar"
    }
  ],
  "presets": [
    {
      "id": "hiking/trail_post",
      "name": { "en": "Trail signpost", "es": "Poste de sendero" },
      "terms": { "en": ["waymark", "blaze"], "es": ["baliza", "señal"] },
      "geometry": ["point", "vertex"],
      "tags": { "information": "guidepost", "hiking": "yes" },
      "fields": ["name", "trail_blazes", "ele"]
    }
  ]
}
```

#### Preset fields

| Field | Description |
| --- | --- |
| `id` | Unique preset ID; `/` groups related presets (`amenity/bench`) (required) |
| `name` | Display name |
| `terms`, `aliases` | Additional search keywords as per-language arrays (`{ "en": ["seat"], "es": ["asiento"] }`) |
| `geometry` | Allowed geometries: `point`, `vertex`, `line`, `area`, `relation` |
| `tags` | Matching tags (`*` matches any value) |
| `add_tags`, `remove_tags` | Tags added when chosen and removed when switching presets (default: `tags`). `*` in `add_tags` writes `yes`, or keeps the value already there when `tags` does not have the key |
| `fields`, `more_fields` | Field IDs shown by default and offered under "+ Add field" |
| `match_score` | Tie-breaker priority when multiple presets match (default `1`) |
| `searchable` | `false`: recognizes existing objects without appearing in search |
| `roles` | Expected relation member roles: `{"role": "stop", "label": {…}, "types": ["node"]}` |
| `icon`, `expected_vertices` | Icon name and common presets suggested on vertices of this feature (most common first) |
| `location_set` | Regional scope (same format as fields below); omitted means global |

#### Form field properties

| Field | Description |
| --- | --- |
| `id` | Unique field ID referenced by presets (required) |
| `key`, `keys` | Single OSM key or multiple keys (for addresses, access by mode, etc.) |
| `label`, `placeholder` | Field label and empty-input hint |
| `type` | `text`, `number`, `combo`, `check`, `multicombo`, `radio`, `textarea`, `url`, `tel`, `email`, `address`, `structure`, `checks`, `localized`, `wikidata`, `date`, `colour`, `identifier`, `access` |
| `options`, `option_labels`, `option_descriptions` | Selectable values with localized labels and descriptions |
| `key_labels` | Labels for each entry in `keys` |
| `universal` | `true`: offered on every preset |
| `requires` | Prerequisite tag to show this field: `{"key": "oneway", "value": "yes"}` (supports `value`, `value_not`, `key_not`) |
| `geometry` | Applicable geometries (`point`, `vertex`, `line`, `area`, `relation`); omitted means any |
| `location_set` | Country/region filter matching iD's `locationSet`: `{"include": ["it"]}`, `{"include": ["001"], "exclude": ["us"]}` (`001` = world); omitted means everywhere |
| `pattern` | Regular expression validating the value (mismatches are flagged) |
| `url_format` | External URL template (`https://…/{value}`) enabling the **Open** link |
| `separator`, `numbered` | Multi-value delimiter (`;`); `numbered: true` also links `key:1`, `key:2`… |

#### Deprecated tags

`deprecated` follows iD's schema:
`{"old": {"amenity": "swimming_pool"}, "replace": {"leisure": "swimming_pool"}}`.
Every tag in `old` (`*` matches any value) is replaced by `replace` (`*`
preserves the existing value; `$1` substitutes the value the first `*`
matched, `$2` the second's, and so on, in alphabetical order of their
keys).
Matching objects are flagged with a one-click **Upgrade tags** button.

---

## A pack as a folder

A pack can live in a single JSON file or as a folder — which is how
Mapache stores installed packs and is easier to maintain for larger
packs (one file per class). Auto-generated packs with thousands of
classes (from the OSM wiki, presets, or JOSM rules) stay in a single
`pack.json` for fast loading.

Example folder layout:

```text
my-pack/
├── pack.json
├── properties.json
├── rules.json
├── assessments.json
├── deprecated.json
├── classes/
│   ├── rest_stop.json
│   └── amenity/
│       └── bench.json
├── presets/
│   └── amenity/
│       └── bench.json
├── fields/
│   └── backrest.json
└── mapcss/
    └── extra.mapcss
```

| File | Contents |
| --- | --- |
| `pack.json` | Metadata (`format`, `id`, `name`, `version`, `licence`, `extends`…); may also contain inline content |
| `classes/<id>.json` | One class or a list of classes; IDs with `/` use subfolders (`amenity/bench` → `classes/amenity/bench.json`) |
| `properties.json` | Shared key definitions |
| `rules.json`, or files under `rules/` | Rules (each file holds one rule or a list) |
| `assessments.json` | Accessibility assessments |
| `mapcss/<name>.mapcss` | MapCSS rule files referenced by `mapcss` |
| `presets/<id>.json`, `fields/<id>.json` | One preset/field or a list; IDs with `/` use subfolders |
| `deprecated.json` | Deprecated tag upgrades |

Install a folder the same way as a file (`mapache-cli do pack.install
'{"path":"/path/to/my-pack"}'`). Extra files such as `README.md` or
notes are ignored.

---

## Extending a pack

A pack can extend another pack (from the catalog or installed locally)
without copying it, so upstream updates keep arriving. Installing an
extension automatically fetches its base from the catalog if missing.
When both are enabled, the base runs inside the extension rather than
twice.

An extension can:

- **Add classes**: new classes can inherit from any base class via
  `parent`.
- **Refine a base class**: reusing a base class's `id` lets you add
  keys, tighten or relax constraints (`"need": "optional"` silences a
  key the base requires), and override `label`, `description`, `closed`,
  or `same_as`. Key constraints merge field by field. Refinements cannot
  change class membership (`match`, `geometry`, `parent`, `abstract`) —
  define a child class for that.
- **Replace or drop rules**: a rule matching a base rule's `id` replaces
  it; `"off": true` drops it (including rules inside the base's `mapcss`
  files); `{ "id": "decimal-comma", "severity": "info" }` keeps the base
  rule with a new severity. Assessment rules, profiles, levels, and
  categories override by `id` the same way.
- **Add or refine presets and fields**: matching a base preset or field
  `id` overrides only the specified properties (for example,
  `mapache-id/` adds `separator` and `numbered` to iD's `panoramax`
  field, and changes the tags iD's crossing presets write). The editor
  shows the presets under the base's name unless the extension adds at
  least as many as the base has. Deprecated tag entries append to the base's list.
- **Override built-in checks**: `checks` entries merge over the base's
  by code and field.

Customizations you make in **Settings → Validation** (toggling rules or
changing severities) work the same way: Mapache saves them in a hidden
extension named `local-<id>` (`local-mapache` for built-in checks).
**Settings → Packs** counts those overrides under the pack with a
**Discard** button to reset them. Pack IDs starting with `local-` are
reserved for this.

### Example: a shop access survey

A neighborhood group wants to survey step-free access to shops,
building on [Mapping basics](analysis-basics/pack.json):

```json
{
  "format": "mapache-pack/1",
  "id": "shop-access",
  "name": { "en": "Shop access survey", "es": "Accesibilidad de comercios" },
  "version": "1",
  "licence": "CC0-1.0",
  "attribution": "My neighborhood survey",
  "extends": "analysis-basics",
  "classes": [
    {
      "id": "shop",
      "properties": {
        "wheelchair": {
          "need": "required",
          "values": ["yes", "limited", "no"],
          "reason": { "en": "the survey records step-free access of every shop" }
        },
        "opening_hours": { "need": "optional" }
      }
    },
    {
      "id": "supermarket",
      "parent": "shop",
      "label": { "en": "Supermarket", "es": "Supermercado" },
      "match": ["shop=supermarket"],
      "properties": {
        "toilets:wheelchair": { "need": "expected", "values": ["yes", "no"] }
      }
    },
    {
      "id": "entrance",
      "label": { "en": "Entrance", "es": "Entrada" },
      "match": ["entrance"],
      "geometry": ["vertex"],
      "properties": {
        "wheelchair": { "need": "expected", "values": ["yes", "limited", "no"] },
        "step_count": { "type": "integer", "min": 0 },
        "door": {
          "values": ["hinged", "sliding", "revolving", "no"],
          "open": true
        }
      }
    }
  ]
}
```

- `shop` reuses the base class ID with no `match`: it refines `shop` so
  `wheelchair` becomes required and `opening_hours` becomes optional,
  while keeping the base's other keys (`name`, `website`…).
- `supermarket` is a new child class of `shop` that adds
  `toilets:wheelchair`.
- `entrance` is a brand-new class.

Enable `shop-access` (you don't need to enable **Mapping basics**
separately — it runs inside the extension). To inspect the fully merged
pack as Mapache runs it:

```sh
mapache-cli do pack.get '{"id":"shop-access","merged":true}'
```

To drop a base rule by ID — for example, keeping OpenSidewalkMap's
checks while dropping its pathway-age rule:

```json
{
  "format": "mapache-pack/1",
  "id": "my-sidewalks",
  "name": { "en": "My sidewalks" },
  "version": "1",
  "licence": "MIT",
  "extends": "oswm",
  "rules": [{ "id": "pathway-age", "off": true }]
}
```

`extends` accepts either a pack ID or an ontology IRI.

### Extending in Turtle

On the `owl:Ontology` node:

- `owl:imports <base ontology IRI>` references an installed pack by its
  preserved IRI; `mapache:extends "pack-id"` references a pack by ID
  (for JSON packs or generated packs without an IRI). Unrecognized
  imports are ignored.
- Reference base classes by IRI (their local name is the class ID).
  `rdfs:subClassOf base:Sidewalk` creates a child class. A class with a
  base class IRI and no `mapache:osmTag` refines that class via SHACL
  shapes targeting it.
- Name blank-node rules with `mapache:id` (`mapache:nodesOf [ … ]`,
  `mapache:near [ … ]`…), and drop a base rule with `mapache:dropRule
  "id"` on the ontology. Plain class statements (`owl:disjointWith`,
  `mapache:implies`, `mapache:olderThan`) receive generated IDs such as
  `disjoint-sidewalk-curb_ramp` (visible via `pack.get`).

If a base pack is removed or drops a class/rule that an extension
references, Mapache pauses the extension and explains why in **Settings
→ Packs** instead of guessing.

---

## Writing in Turtle: OWL + SHACL with `mapache:` terms

This section assumes familiarity with OWL and SHACL. OWL defines class
hierarchies, SHACL defines expected properties, and `mapache:` terms
bridge them to OSM tags and rule strictness. Each statement maps to a
field in [The pack format](#the-pack-format). See
[`example-pedestrian/ontology.ttl`](example-pedestrian/ontology.ttl) for
a complete working example.

```turtle
@prefix mapache: <https://w3id.org/mapache/ontology#> .
@prefix key: <https://wiki.openstreetmap.org/wiki/Key:> .
```

### Classes (OWL)

| Statement | In the pack |
| --- | --- |
| `a owl:Class` | Class whose ID is the IRI's local name |
| `rdfs:subClassOf` | Parent class (child inherits conditions and constraints) |
| `rdfs:label`, `rdfs:comment` (with language tags) | `label` and `description` |
| `owl:disjointWith`, `owl:AllDisjointClasses` | Mutually exclusive classes |
| `mapache:osmTag "highway=footway"` (repeatable) | Condition term in `match` (`k=v`, `k=v1\|v2`, `k`, `-k`, `width>=1.5m`, `\|incline\|>8%`, `ref~/^A/`…) |
| Wikidata `wdt:P1282 "Tag:highway=footway"` / `"Key:kerb"` | Equivalent to `mapache:osmTag` |
| `mapache:geometry "line"` (`point`, `vertex`, `line`, `area`, `relation`) | Allowed geometry (inherits from parent if omitted) |
| `mapache:abstract true` | Abstract parent class |
| `mapache:closed true` (or `sh:closed` on shape) | Reports unlisted keys when enabled |
| `mapache:sameAs "mismatched_geometry"` | Skips geometry mismatch when that check is active |
| `mapache:implies "oneway=yes"` | Implied tag rule (opt-in) |
| `mapache:olderThan 5` | Age rule in years (opt-in) |
| `mapache:nodesOf [ mapache:nodeClass :Kerb ; mapache:min 2 ; mapache:at "ends" ]` | Required node count along a way (`"ends"` or `"any"`) |
| `mapache:onWay :Crossing` (or `[ mapache:class :Crossing ; … ]`) | Node must lie on a way of the target class |
| `mapache:connectedTo :Path` (repeatable, or `[ mapache:class :A, :B ; … ]`) | Way must share a node with at least one target class |
| `mapache:inside :Park` (or `[ mapache:class :Park ; … ]`) | Object must lie inside an area of the target class |
| `mapache:near [ mapache:class :Bench ; mapache:within 15 ]` | Object must be within `within` meters of the target class |
| `mapache:plainRules """[ { "id": "…", "when": "…", "say": "…" } ]"""` (on ontology) | Plain JSON `when` rules (no RDF vocabulary exists for them) |

Blank-node rule forms accept `mapache:reason`, `mapache:severity`,
`mapache:element`, `mapache:sameAs`, and `mapache:id`.

OWL cardinality restrictions are intentionally not treated as required
keys because OWL uses the open-world assumption; declare requirements
in SHACL instead.

### Properties (SHACL)

Attach `sh:property` blocks to a `sh:NodeShape` with `sh:targetClass`
(or directly on a class that is also a `sh:NodeShape`):

| Statement | In the pack |
| --- | --- |
| `sh:path key:surface` | OSM key via the wiki `Key:` namespace (percent-encode `:`, e.g. `key:sidewalk%3Aleft`; supports alternatives `addr:street\|addr:place` and prefixes `sidewalk:*`) |
| `sh:path :material` + `:material mapache:osmKey "material"` | Custom property mapped to an OSM key |
| `sh:minCount 1` | `need: "required"` (warning when absent) |
| `sh:maxCount 0` | `need: "forbidden"` (warning when present) |
| `sh:in ( "asphalt" "concrete" )`, `sh:hasValue` | Allowed `values` |
| `sh:datatype` (`xsd:integer`, `xsd:decimal`, `xsd:boolean`, `xsd:date`, `xsd:anyURI`) | Value `type` |
| `sh:pattern` | Regular expression `pattern` |
| `sh:minInclusive`, `sh:maxInclusive` | `min` / `max` in `mapache:unit` |
| `sh:severity` (`sh:Info`; others become `warning`), `mapache:severity` (`error`, `warning`, `info`) | Issue severity |
| `sh:message`, `sh:description`, `mapache:reason` (localized) | Explanation shown with the issue |
| `mapache:need` | `required`, `expected`, `optional`, `suspicious`, `forbidden` |
| `mapache:unit` | `m`, `km/h`, `t`, `ratio`, `deg` |
| `mapache:open true` | Treats `values` as open suggestions |
| `mapache:type` (`"list"`, `"url"`, `"wikidata"`) | Types not built into SHACL |
| `mapache:replace [ mapache:value "zebra" ; mapache:tags "crossing:markings=zebra" ; mapache:reason "…" ]` | Value replacement fix (supports `mapache:sameAs`) |
| `mapache:replacedBy "key"` | Replacement key fix for forbidden keys |
| `mapache:element "omission"` | ISO 19157 data quality element |
| `mapache:sameAs "sw_surface"` | Deduplicates against a module check |

**Ontology metadata**: `dcterms:title` (name), `dcterms:description`,
`owl:versionInfo`, `dcterms:license` (SPDX or Creative Commons IRI),
`dcterms:creator`, `dcterms:source`, `foaf:homepage`, and `mapache:id`
(pack ID when installed outside the catalog).

Any statements Mapache cannot convert are reported on install (displayed
under the pack in Settings and returned by `pack.install`).

---

## Assessments

A pack can also provide informational **accessibility ratings** per user
profile without creating validator issues. Each profile rates matching
objects on a numeric level (0–4 by default, from "no issue detected" to
"critical") and optionally marks them `impassable`.

```json
"assessments": {
  "profiles": [
    { "id": "wheelchair", "label": { "en": "Wheelchair user" } }
  ],
  "rules": [
    {
      "id": "steps",
      "when": ["highway=steps"],
      "effects": {
        "wheelchair": {
          "level": 4,
          "impact": { "en": "Step-free passage blocked" },
          "impassable": true
        }
      }
    }
  ]
}
```

Each rule needs at least one of `when` (tag [Conditions](#conditions)),
`node_when` (conditions that must all hold on the same node of a way,
such as `kerb=flush` with `tactile_paving=no`), or `class`. `effects`
maps profile IDs to `{ level (0–9), impact, impassable }`. You can also
define custom `levels` (`level`, `label`, `description`, `colour` as
`#rrggbb`), group rules into `categories` (referencing `category` on
each rule), and attach `confidence` (0–100).

In Turtle, embed the same JSON object as a literal on the ontology:

```turtle
: mapache:assessments """{ "profiles": [ … ], "rules": [ … ] }""" .
```

In a mapping file, place it under `"pack": { "assessments": { … } }`
(see [`oswm/mapping.json`](oswm/mapping.json)).

---

## Mapping files

External ontologies (such as OWL/XML exports from ontology editors)
often omit OSM tags. Pair them with a JSON mapping file overlaid on top
of the converted ontology:

```json
{
  "format": "mapache-ontology-mapping/1",
  "pack": { "licence": "MIT", "attribution": "…" },
  "classes": {
    "Sidewalk": {
      "match": ["highway=footway", "footway=sidewalk"],
      "geometry": ["line"],
      "properties": { "surface": { "need": "required" } }
    }
  },
  "properties": {},
  "rules": [
    {
      "nodes_of": {
        "class": "Crossing",
        "node_class": "Kerb",
        "min": 2,
        "at": "ends"
      }
    }
  ]
}
```

Class entries accept all fields from [Classes](#classes), and classes
missing from the ontology are added automatically. `rules` supports the
full pack rule syntax including graph rules. `ignore` lists statement
predicates or IRIs to omit from conversion reports (such as editor
annotations like `"rdfs:domain"`). See
[`oswm/mapping.json`](oswm/mapping.json) for a full example.

---

## Exporting

With the **Ontologies** module enabled, any installed pack (unless its
license forbids derivatives) can be exported to OWL + SHACL in Turtle —
either from the pack's export button in **Settings → Packs** or via
`mapache-cli`:

```sh
mapache-cli do ontology.export '{"id":"rest-and-water","path":"rest-and-water.ttl"}'
```

Exported classes use
`https://w3id.org/mapache/ontologies/<pack id>#<class id>` (with IDs and
keys percent-encoded) and round-trip cleanly back into the same pack.
Extension packs export with `owl:imports` / `mapache:extends` pointing
to their base; pass `"merged": true` to export the fully flattened pack.

---

## Default packs and the catalog

Everything in `packs/` is compiled into Mapache as a fallback. Whenever
the repository's `main` branch is reachable, Mapache fetches the live
catalog instead so packs can update between releases.

Four **default packs** are installed and kept up to date automatically
by Mapache (matching the release tag) unless their files have been
edited locally. While downloading or if their local files cannot be
read, Mapache runs the embedded fallback copies. Default packs can be
disabled, but not removed:

- `mapache/`: Mapache's built-in tag checks and clickable field links
  for `url` and `contact:email`.
- `id-tagging-schema/`: presets, form fields, and deprecated tag rules
  from the iD editor's tagging schema.
- `mapache-id/`: Mapache's extension over `id-tagging-schema/` adding
  multi-value separators and numbered keys, tagging crossings with
  `crossing:markings` and `crossing:signals`, and with the fields of
  crossings and sidewalks in its own order.
- `tag2link/`: clickable links beneath tag values in the Tags table
  (websites, Wikipedia articles, external service IDs), matching osm.org
  and JOSM.

Maintainer regeneration commands:

- `id-tagging-schema/pack.json` is generated from
  `crates/presets/data/id-tagging-schema/` (version 7.4.0, ISC license)
  — never edit it by hand. After updating that data, run
  `MAPACHE_UPDATE_ID=1 cargo test -p mapache-packs id_pack`.
- `tag2link/pack.json` is generated from `crates/packs/data/tag2link/`
  (ISC license) via
  `MAPACHE_UPDATE_TAG2LINK=1 cargo test -p mapache-packs tag2link`.

---

## Adding a pack to the catalog

1. Create a folder named after the pack's `id` (letters, digits, `-`,
   `_`, `.`). Place the pack files (`pack.json`/folder, or `.ttl`/`.owl`
   ontology), an optional mapping file, and a `README.md` naming its
   authors and license inside.
2. Add an entry to `catalog.json`:

   ```json
   {
     "id": "my-ontology",
     "name": { "en": "…", "es": "…" },
     "description": { "en": "…", "es": "…" },
     "licence": "CC0-1.0",
     "attribution": "…",
     "format": "turtle",
     "url": "my-ontology/ontology.ttl",
     "mapping": "my-ontology/mapping.json",
     "version": "1",
     "homepage": "…"
   }
   ```

   - `format`: `native`, `turtle`, `owl-xml`, `jsonschema-osw`,
     `mapcss`, or `josm-presets`.
   - `url` and `mapping`: relative paths in `packs/` or external URLs.
     Folder packs end `url` with `/` (`"my-pack/"`) and list every file
     in `files` (`["pack.json", "classes/bench.json"]`).
   - `default: true`: reserved for Mapache's four default packs.
   - `licence` and `version`: must match the pack's own metadata.
3. Verify the catalog and conversions:

   ```sh
   cargo test -p mapache-packs catalog
   cargo test -p mapache-mod-ontology repository_ontologies
   ```

Only packs whose license permits redistribution for any purpose (`CC0`,
`CC BY`, `CC BY-SA`, `ODbL`, `MIT`, etc. — not `CC BY-NC`) are stored
directly in this repository. Ontologies whose license forbids
derivatives (such as OpenSidewalks Schema) are listed by external URL
only: users accept the license before installing, and the converted copy
stays local to their computer.
