# Public transport (module)

English · [Español](../es/modules/public-transport.md)

> [!NOTE]
> **Early development.** This module works, but is still evolving and
> may change. Always review its edits before uploading.

Build, inspect, and validate public transit routes in the PTv2 scheme
(`public_transport:version=2`) — supporting bus, trolleybus, minibus,
share taxi, tram, train, subway, light rail, monorail, and ferry routes.
Enable the module in **Settings → Modules**; its tools appear under
**Tools → Public transport**, and its panels appear when you select a
route, a line (`route_master`), or a stop area.

In PTv2, each direction or variant is its own `type=route` relation
listing its stops (`stop` on the road/rail, `platform` where passengers
wait) followed by its ordered ways, and a `type=route_master` relation
groups all directions and variants of the same line. Download all
members of a route first (using **Download Objects** or **Download
Parent Ways and Relations**) so routing and validation see the complete
line.

## Creating and editing routes

- **New route** (also in a stop's radial menu): creates a PTv2 route
  with a short form for vehicle type, line number (`ref`), network,
  operator, and color, then launches **Edit on the map**.
- **Edit on the map**: click stops or platforms in travel order and
  Mapache traces the route along streets or tracks that the vehicle is
  allowed to use; click a street beside the route to steer it onto that
  way. Press `Backspace` to undo the last click, and `Enter` or `Esc` to
  finish.
- **Names**: the first and last stops fill in `from` and `to`. Mapache
  doesn't write a `name`: it is for routes that really have one, not for
  `Bus 7: Uno → Dos`, which `ref`, `from` and `to` already say. A name of
  that kind that is already there is kept, and follows the end stops and
  **Reverse** so that it isn't left wrong. Routes without a name are
  shown by their number and where they go (`7 · Uno → Dos`).
- **Route panel**: summarizes continuity (connected ways, ordered stops,
  valid roles, one-way compliance), lists **Stops** and **Ways**, and
  draws directional arrows, numbered stops, and red gap markers on the
  map.
- **Route tools**: **Fill gaps** closes breaks using the shortest legal
  path for the vehicle; **Reverse** flips the route; **Sort members**
  and **Fix route roles** tidy ordering and roles.
- **Lines (`type=route_master`)**: lists member routes and checks that
  their metadata agrees. **Create line** creates a `route_master` from
  selected routes; **Create return route** duplicates a route in the
  opposite direction and adds it to the line.
- **Stop areas (`public_transport=stop_area`)**: lists the area's stops,
  platforms, and every route serving them. A member listed twice, here
  or in a group of stop areas, is marked as an error: **Remove the extra
  copies** keeps one, a copy with a role over one without. When the
  copies have different roles, remove the wrong one yourself.

![A bus route selected: its stops numbered on the map, its checks and its stops in the panel](../images/public-transport.jpg)

## Validator checks

The validator checks PTv2 relations for gaps, one-way violations, ways
the route's vehicle cannot use, stops out of order or off the route,
invalid member roles, missing required tags or `public_transport:version`,
routes missing a `route_master`, metadata mismatches on a `route_master`,
incomplete `stop_area` relations, and stop areas or groups that list a
member twice. Legacy PTv1 routes are left
untouched.
