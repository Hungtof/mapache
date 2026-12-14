# OpenSidewalkMap pathways

The pathway ontology and data quality checks of
[OpenSidewalkMap](https://github.com/kauevestena/oswm_codebase) (OSWM), by
Kauê de Moraes Vestena, MIT licence (`LICENSE`), as a pack for Mapache.

- `pathways_oswm.owl`: OSWM's ontology (OWL/XML, written with the Onto4ALL
  editor), unchanged, from commit `6f811852641f5dfab29d522535556999c683d8eb`
  (2026-11-11), `other/onthology/pathways_oswm.owl`.
- `mapping.json`: written for Mapache from OSWM's sources at that commit:
  - the OSM tags of each class: `constants.py` (`layer_tags_dict`) and
    `other/templates/config.py` (`OTHER_FOOTWAY_RULES`,
    `other_footways_subcatecories`);
  - the checks: `data_quality/quality_dicts.py`. Improper keys are
    forbidden, uncanny keys suspicious, replaceable values replacements,
    missing tags expected. Crossings with fewer than 2 kerbs, kerbs on no
    crossing and disjointed sidewalks and crossings are graph rules.
    Features older than five years are an age rule. Each keeps OSWM's
    reason and ISO 19157 element.

The pack's version is OSWM's commit date, with the mapping's revision
after the dot (`2026-11-11.5`).

`mapping.json` also carries OSWM's hazard analysis
(`hazard_analysis/rules.py` at that commit) as the pack's
`assessments`: its four profiles, five levels with their colours, six
categories, and 28 of its 29 rules with their confidence and impacts.
How they were translated:
- a crossing's associated kerbs and tactile paving are conditions on the
  crossing's nodes (`node_when`); a kerb paired with tactile paving is
  both conditions on the same node, as OSWM pairs them;
- OSWM rates slopes per direction of travel. Here an object has one
  rating and a way is walked both ways, so the uphill and downhill rules
  both use `|incline|`;
- `uniform_transition_surface` (crossing, kerb and sidewalk sharing one
  surface, confidence 45) isn't carried: it compares three objects.

Where OSWM's rules join tags with "or" across keys, the mapping takes the
main one:
- kerbs are `barrier=kerb`, and `kerb=*` is an expected key with OSWM's
  values;
- informal footways are roads with `foot=yes|permissive`;
- pedestrian areas are `highway=pedestrian|footway` drawn as areas.

Not carried over: OSWM's keys without a wiki page and its lists of valid
values (separate data files), invalid characters, and its accessibility
scores and hazard profiles, which are assessments, not conformance.

Checks the sidewalks module also makes name it (`same_as`) and are skipped
while that module's check runs: kerbs tagged on ways, missing surface,
crossings without kerbs, crossings not joined.

Left out too: OSWM's replacements of `crossing=zebra` and
`crossing=marked` with `crossing=uncontrolled`. All three values are
deprecated since December 2026 for `crossing:markings` and
`crossing:signals`.
