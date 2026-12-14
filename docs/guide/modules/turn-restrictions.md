# Turn restrictions (module)

English · [Español](../es/modules/turn-restrictions.md)

View and edit allowed, forbidden, and mandatory turns at road junctions.
Enable the module in **Settings → Modules**, then select a junction node
(where three or more roads meet, or any node that already participates
in a turn restriction); selecting an existing restriction relation also
opens its junction.

## Editing turns

The **Turns** panel draws a diagram of the roads meeting at the
junction:

1. **Pick the incoming road**: click the round handle at the end of the
   road traffic arrives from.
2. **Cycle each outgoing turn** (including U-turns back onto the same
   road): click any outgoing arm to cycle it through **allowed** (green)
   → **forbidden** (red, `no_*`) → **mandatory / only allowed** (blue,
   `only_*`) → **allowed**.

A turn that a restriction limits only for some vehicles or hours
(`except=psv`, `restriction:hgv`, `restriction:conditional`) is
yellow, **allowed with limits**; its hover says which restriction.
Turns already ruled out by one-way streets appear in gray. Each change
creates, updates, or removes the underlying `type=restriction` relation
and splits any road passing through the junction when needed. If a road
already has an `only_*` restriction and you re-allow another turn from
the same incoming road, Mapache automatically converts the remaining
disallowed turns into individual `no_*` restrictions.

> [!NOTE]
> The diagram edits single-node junctions (`via` = node). Restrictions
> that use a `via` way (common across dual carriageways) are listed as
> existing relations, but must be edited through their relation members.

![A junction selected: the Turns panel with the way traffic comes from and its turns, one restriction listed](../images/turn-restrictions.jpg)

## On the map and in the validator

- **Conditional and vehicle-specific restrictions** (`restriction:hgv`,
  `restriction:conditional`, `except`) are displayed in the panel and
  preserved untouched.
- **Map signs**: restrictions appear as small icons at the junction —
  red ring for forbidden (`no_*`), blue for mandatory (`only_*`), and
  orange for vehicle- or time-specific restrictions.
- **Validator checks**: flags unknown restriction values, contradictory
  restrictions, and pointless restrictions (forbidding a turn that
  one-way tags already disallow). Broken restrictions (missing or
  disconnected `from`/`via`/`to` members) are flagged with or without
  this module.
