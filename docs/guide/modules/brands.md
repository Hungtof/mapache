# Brands (module)

English · [Español](../es/modules/brands.md)

Tag brands, operators, transit networks, and flags consistently using
the [Name Suggestion Index](https://nsi.guide) (NSI). Enable the module
in **Settings → Modules** (**Settings → Modules → Brands** shows its
cache status and lets you refresh the index). On first use, Mapache
downloads the NSI database and caches it locally for offline use,
keeping it up to date automatically.

## Using the Brand panel

When you select a single feature of a supported type (such as a bank,
supermarket, café, fuel station, or bus stop), the **Brand** panel
appears in the right sidebar:

- **Recognized brand**: if the object's `name`, `brand`, `operator`, or
  `network` matches an NSI entry for its feature type and location, the
  panel displays that entry, its Wikidata item, and the exact tags it
  would add (`+`) or update (`~`). Click **Apply these tags** to apply
  all of them at once.
- **Not this brand**: for a place that only shares the name (an
  independent *Burger King*). It writes the brand's Wikidata item in
  `not:brand:wikidata` (and removes it from `brand:wikidata` if it was
  there), so neither the panel nor the validator suggests it again, in
  Mapache or in other editors. Operators, networks, and flags have their
  own (`not:operator:wikidata`…). The entry stays in the search list:
  picking it removes it from the `not:` tag.
- **Searching local brands**: even on an unnamed object (or when
  switching brands), use the search list below to browse NSI entries
  matching that feature type in your area and pick one. Nothing is
  written until you click. Picking another brand replaces the one the
  object had: the tags of the old brand that the new one doesn't set
  are removed (its `brand:*` tags too, even when the old brand isn't in
  the NSI), so the object never carries two brands' tags. Its other
  tags (address, opening hours…) stay.

A place can have one entry of each kind: a **brand** (what the sign
says), an **operator** (who runs it), a **network** (the transport
system a stop belongs to) and a **flag** (on a flagpole). When its type
has entries of more than one kind (a clinic has brands and operators),
the panel shows a block for each, titled with its kind, and picking one
replaces only that kind. Click `X` beside the one recognized to remove
it: its own tags go (`brand` and `brand:*`, or `operator` and
`operator:*`…), and the name and everything else stay.

The **Brand** panel stays hidden when multiple objects are selected or
when editing a fictional map such as OpenGeofiction (where real-world
NSI entries do not apply).

![A bank selected: its brand recognized in the Brand panel, with its Wikidata item, and others to pick from](../images/brands.jpg)

## Validator check

> [!TIP]
> The validator's **Brand tags missing** check flags features whose name
> matches an NSI entry for that area and type but are missing canonical
> tags (such as `brand:wikidata`). Unlike **Apply these tags** in the
> panel (which also updates differing values), the validator's one-click
> **Fix** only adds missing tags and leaves existing values untouched.
