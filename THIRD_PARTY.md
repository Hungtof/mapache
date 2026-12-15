# Third-party material

Mapache's own code is under the GNU GPL, version 3 or later (see
`LICENSE`). It ships, or fetches on request, material of others under
their own licenses.

What is shipped from others is under permissive licenses: copyleft code
and material whose license limits its use are only fetched on request.
The exception is rules ported into Mapache's own code from a project
under the same license as Mapache (below). Every build handed
out carries `THIRD-PARTY-LICENSES.txt` with the full texts (made by
`scripts/third-party-licenses.sh` with cargo-about, which also refuses a
crate under a license `about.toml` doesn't accept), and the app shows it (Help → Third-party
licenses; on macOS, in the Mapache menu).

## Shipped with the app

| What | Where | License |
| --- | --- | --- |
| Inter (font) | `crates/app/assets/fonts/` | SIL Open Font License 1.1 (`Inter-LICENSE.txt`) |
| JetBrains Mono (font) | `crates/app/assets/fonts/` | SIL Open Font License 1.1 (`JetBrainsMono-OFL.txt`) |
| Lucide icons (interface icon font) | `crates/app/assets/fonts/` | ISC (`Lucide-LICENSE.txt`) |
| Map point icons: Maki, Temaki, Pinhead | `crates/app/assets/poi/` | CC0 1.0 |
| Map point icons: Font Awesome Free | `crates/app/assets/poi/` | CC BY 4.0 — © Fonticons, Inc., https://fontawesome.com/license/free |
| Map point icons: Röntgen | `crates/app/assets/poi/` | CC BY 4.0 — © Sergey Vartanov, https://github.com/enzet/Roentgen |
| country-coder's borders (countries and regions by place) | `crates/core/data/` | ISC (`country-coder-LICENSE.md`) |
| iD tagging schema (presets, fields, translations, deprecated tags) | `crates/presets/data/`, `crates/validator/data/`, `packs/id-tagging-schema/` | ISC (`id-tagging-schema/LICENSE.md`) |
| iD's address formats (how addresses are written in each country) | `crates/presets/data/id-editor/` | ISC (`id-editor/LICENSE.md`) |
| tag2link (where tags' values are seen on other sites: the link under a value) | `crates/packs/data/tag2link/`, `packs/tag2link/` | ISC — © 2020 Simon Legner (`tag2link/LICENSE`) |
| Packs of `packs/` (catalog, default packs, examples) | compiled into the app | each one's own (its `catalog.json` entry and README); only licences that allow redistribution |
| OpenSidewalkMap's pathway ontology (`pathways_oswm.owl`) | `packs/oswm/`, compiled into the app | MIT — © 2023 Kauê de Moraes Vestena (`packs/oswm/LICENSE`) |
| libphonenumber's metadata (which phone numbers exist in each country, their types and formats) | built into the `phonenumber` crate | Apache-2.0 — © The Libphonenumber Authors (in `THIRD-PARTY-LICENSES.txt` with the crate) |
| Rust crates (egui, wgpu, resvg, …) | linked into the binaries | their own licenses, all permissive (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode…); each one's text in `THIRD-PARTY-LICENSES.txt` |

The point icon atlas is built by `scripts/make-poi-icons.sh` and lists its
sources in `crates/app/assets/poi/LICENSES.md`.

## Ported into Mapache's code

| What | Where | License |
| --- | --- | --- |
| phone-report's rules for phone numbers (country tables, fixes for common slips, its test cases), rewritten in Rust | `crates/mod-phone/` | GPL-3.0-or-later, as Mapache — © confusedbuffalo and contributors, https://github.com/confusedbuffalo/phone-report |

## Fetched on request, not shipped

| What | When | License |
| --- | --- | --- |
| OpenStreetMap data | downloads, Overpass, notes, history | ODbL 1.0 — © OpenStreetMap contributors |
| JOSM validator rules | Settings → Validation → Get JOSM's rules | GPL (JOSM) |
| JOSM map paint styles | Settings → Map → Get JOSM styles… | each style's author's license |
| OSM wiki and taginfo | tag wiki cards, value suggestions, outdated tags, Settings → Interface → Download the wiki for offline use (taginfo-wiki.db and the wiki's data items, kept as `wiki-pack.json`) | wiki: CC BY-SA 2.0, its data items CC0; taginfo: its data is ODbL |
| OpenSidewalks Schema 0.3 | Settings → Modules → Ontologies → Install (after accepting its licence); converted on the user's computer, the conversion never shared | CC BY-ND 4.0 — Taskar Center for Accessible Technology, University of Washington |
| Ontologies installed from an address | Settings → Modules → Ontologies | each one's own |
| Background imagery and the editor-layer-index | Layers → Imagery | each source's terms (shown as attribution) |
| Mapillary and Panoramax photos | Layers → Photos and notes | their services' terms |
