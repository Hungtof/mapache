<p align="center">
  <a href="https://supporting.openstreetmap.org/"><img src="docs/images/donate-en.webp" alt="OSM moves the world, let's keep OSM moving. Donate to OpenStreetMap" width="100%"></a>
  <br>
  <a href="https://supporting.openstreetmap.org/"><b>Donate to OpenStreetMap →</b></a>
</p>

---

<p align="center">
  <img src="logo/mapache_logo_round.png" alt="Mapache logo: a raccoon with glasses" width="140">
</p>

<h1 align="center">Mapache</h1>

<p align="center">English · <a href="README.es.md">Español</a></p>

A desktop OpenStreetMap editor built to make mapping more approachable,
with a focus on data quality and user experience.

**[Download for macOS, Windows and Linux](https://oxcar.github.io/mapache/)** · [User guide](https://oxcar.github.io/mapache/guide/) · [Website](https://oxcar.github.io/mapache/)

> [!WARNING]
> **Mapache is in beta.** It works, but has some rough edges.
> Your feedback helps: [open an issue](https://github.com/oxcar/mapache/issues).

![Madrid](docs/images/madrid.webp)

![Mapache: a junction drawn lane by lane, with the selected road's sidewalks and lanes](docs/images/mapache.webp)

## Why Mapache

I built Mapache for my own mapping, and I'm sharing it in case it's useful
to someone else. As you map, it gives you feedback and tools that help you
make good data that follows the community's practices.

- **A modern, fast editor.** Native (it runs directly on your
  computer, not in a browser) and GPU-accelerated, so the map stays smooth
  as you pan and zoom.
- **Dark or light, in your language.** Pick the theme you like, or let
  it follow your computer's, and use the interface in English, Spanish
  or Brazilian Portuguese (German in progress).

  ![The light theme](docs/images/light.webp)

- **All of iD's presets.** Its 1,700 presets and their fields come with
  Mapache, so you can tag a café or a bus stop without remembering its
  keys. You can add JOSM presets files too.
- **One search box for everything.** Ctrl+K / ⌘K
  finds any command, preset, tag, place or coordinate, without digging
  through menus.
- **Undo any step.** Go back and forth through every edit of the session,
  one at a time or straight to any point in the edit history.
- **Handles large files.** `.osm`, `.osm.bz2` and `.osm.pbf`, extracts of
  small countries included, and stays smooth while you edit.
- **Catches mistakes before they reach OSM.** Checks run as you edit, many
  with a one-click fix. Before uploading you see every change on the map,
  and conflicts are yours to resolve. Add JOSM's rules, or write your own
  without MapCSS.
- **Modular features.** Streets lane by lane, sidewalks and crossings,
  turn restrictions, buildings in 3D, opening hours as a weekly calendar,
  bus routes. Each module stays off until you turn it on.
- **Your city in 3D (optional module).** Walk around the OSM data on real terrain to see
  where information is missing, such as buildings without a height or a
  roof shape, and to preview how your edits will look. You can export it
  too.

  ![The 3D view: the Basílica del Pilar in Zaragoza, from OpenStreetMap data](docs/images/pilar-3d.webp)

  ![The 3D view: Akihabara, Tokyo, from OpenStreetMap data](docs/images/tokyo-3d.webp)

- **Safe to try.** It starts on the OSM development server. Nothing reaches
  openstreetmap.org until you switch.
- **JOSM Remote Control compatible.** The "Edit in JOSM" buttons of
  openstreetmap.org, Osmose, MapRoulette, the Tasking Manager and other
  tools open in Mapache. [How it works](https://oxcar.github.io/mapache/guide/remote-control).
- **Automate the boring stuff.** Every operation is an action you can run
  from a CLI (mapache-cli) or your own macros.
- **Map side by side with an AI agent.** Mapache has an MCP server. Once
  you connect your own AI agent, it sees what you see — the map, your selection, and
  its issues. Ask it why the selected bus route has gaps, what's wrong
  with this junction, or which shops on screen have no opening hours, to
  check on your next walk. If it edits, it never uploads. You
  review everything and decide. [How to connect
  one](https://oxcar.github.io/mapache/guide/ai-agents).

> [!IMPORTANT]
> **Automation makes big changes easy, and OpenStreetMap has rules for
> them.** Changing many objects at once (from a macro, a program or an AI
> agent) is an automated edit, and the community expects it to be agreed
> first. Careless automated edits are hard to undo, and are treated as
> vandalism. Before uploading changes like these:
>
> - Follow the [Automated Edits code of
>   conduct](https://wiki.openstreetmap.org/wiki/Automated_Edits_code_of_conduct).
>   Document what you plan on the wiki, discuss it with the community it
>   affects (the [OSM forum](https://community.openstreetmap.org), your
>   country's or your town's channels) and wait for agreement.
> - If the data comes from another source, the
>   [Import guidelines](https://wiki.openstreetmap.org/wiki/Import/Guidelines)
>   apply too, and its license must be compatible with OpenStreetMap's.
> - Review every change before uploading. You're responsible for what you
>   upload, whoever made the edit, an AI agent included.
>
> Fixes you review one by one are normal mapping. When in doubt, ask
> first. See also [Good practice](https://wiki.openstreetmap.org/wiki/Good_practice).

## Download

Download Mapache for macOS, Windows and Linux from its
[website](https://oxcar.github.io/mapache/); every version, with what it brings, is on the
[Releases](https://github.com/oxcar/mapache/releases) page. [Getting
started](https://oxcar.github.io/mapache/guide/getting-started) has the first steps.

## Documentation

- [User guide](https://oxcar.github.io/mapache/guide/): getting started, editing, presets,
  the map, checking and uploading, modules, automation, and a reference of
  every action and MCP tool.

## Issues and pull requests

Issues are welcome: bugs (with steps to see them, and the data if you can
share it) and ideas. I can't promise to review pull requests: before
working on a change, open an issue saying what you'd like to do, to see
whether it fits the project ([CONTRIBUTING.md](CONTRIBUTING.md)).

## Contributors

Thanks to everyone who helps Mapache with bug reports 🪲, ideas 💡,
translations 🌐 and documentation 📖.

<!-- ALL-CONTRIBUTORS-LIST:START - Do not remove or modify this section -->
<!-- prettier-ignore-start -->
<!-- markdownlint-disable -->
<table>
  <tbody>
    <tr>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/MoiraPrime"><img src="https://avatars.githubusercontent.com/u/11623577?v=4?s=80" width="80px;" alt="MoiraPrime"/><br /><sub><b>MoiraPrime</b></sub></a><br /><a href="#ideas-MoiraPrime" title="Ideas, Planning, & Feedback">💡</a> <a href="https://github.com/oxcar/mapache/issues?q=author%3AMoiraPrime" title="Bug reports">🪲</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/maxwellward"><img src="https://avatars.githubusercontent.com/u/13861522?v=4?s=80" width="80px;" alt="Max Ward"/><br /><sub><b>Max Ward</b></sub></a><br /><a href="https://github.com/oxcar/mapache/issues?q=author%3Amaxwellward" title="Bug reports">🪲</a> <a href="#ideas-maxwellward" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/matkoniecz"><img src="https://avatars.githubusercontent.com/u/899988?v=4?s=80" width="80px;" alt="Mateusz Konieczny"/><br /><sub><b>Mateusz Konieczny</b></sub></a><br /><a href="https://github.com/oxcar/mapache/issues?q=author%3Amatkoniecz" title="Bug reports">🪲</a> <a href="#ideas-matkoniecz" title="Ideas, Planning, & Feedback">💡</a> <a href="https://github.com/oxcar/mapache/commits?author=matkoniecz" title="Documentation">📖</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/claudiush"><img src="https://avatars.githubusercontent.com/u/428616?v=4?s=80" width="80px;" alt="Claudius"/><br /><sub><b>Claudius</b></sub></a><br /><a href="#translation-claudiush" title="Translation">🌐</a> <a href="https://github.com/oxcar/mapache/issues?q=author%3Aclaudiush" title="Bug reports">🪲</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/Justin7654"><img src="https://avatars.githubusercontent.com/u/95324492?v=4?s=80" width="80px;" alt="Justin Olsen"/><br /><sub><b>Justin Olsen</b></sub></a><br /><a href="#ideas-Justin7654" title="Ideas, Planning, & Feedback">💡</a> <a href="https://github.com/oxcar/mapache/issues?q=author%3AJustin7654" title="Bug reports">🪲</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/nicolasmaia"><img src="https://avatars.githubusercontent.com/u/23157217?v=4?s=80" width="80px;" alt="nicolasmaia"/><br /><sub><b>nicolasmaia</b></sub></a><br /><a href="https://github.com/oxcar/mapache/issues?q=author%3Anicolasmaia" title="Bug reports">🪲</a></td>
    </tr>
    <tr>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/wangi"><img src="https://avatars.githubusercontent.com/u/1731109?v=4?s=80" width="80px;" alt="Lee Kindness"/><br /><sub><b>Lee Kindness</b></sub></a><br /><a href="#ideas-wangi" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/Horizon206"><img src="https://avatars.githubusercontent.com/u/34448964?v=4?s=80" width="80px;" alt="Horizon"/><br /><sub><b>Horizon</b></sub></a><br /><a href="https://github.com/oxcar/mapache/issues?q=author%3AHorizon206" title="Bug reports">🪲</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/SlavenDj"><img src="https://avatars.githubusercontent.com/u/53652906?v=4?s=80" width="80px;" alt="SlavenDj"/><br /><sub><b>SlavenDj</b></sub></a><br /><a href="#ideas-SlavenDj" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/Zkir"><img src="https://avatars.githubusercontent.com/u/874906?v=4?s=80" width="80px;" alt="Kirill B. aka Zkir"/><br /><sub><b>Kirill B. aka Zkir</b></sub></a><br /><a href="#ideas-Zkir" title="Ideas, Planning, & Feedback">💡</a> <a href="https://github.com/oxcar/mapache/issues?q=author%3AZkir" title="Bug reports">🪲</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/arpadgabor"><img src="https://avatars.githubusercontent.com/u/9270494?v=4?s=80" width="80px;" alt="Arpad Gabor"/><br /><sub><b>Arpad Gabor</b></sub></a><br /><a href="#ideas-arpadgabor" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/pyrog"><img src="https://avatars.githubusercontent.com/u/2158081?v=4?s=80" width="80px;" alt="Yves Pratter"/><br /><sub><b>Yves Pratter</b></sub></a><br /><a href="#ideas-pyrog" title="Ideas, Planning, & Feedback">💡</a> <a href="https://github.com/oxcar/mapache/issues?q=author%3Apyrog" title="Bug reports">🪲</a></td>
    </tr>
    <tr>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/mistenman"><img src="https://avatars.githubusercontent.com/u/22960424?v=4?s=80" width="80px;" alt="Mikael S."/><br /><sub><b>Mikael S.</b></sub></a><br /><a href="#ideas-mistenman" title="Ideas, Planning, & Feedback">💡</a> <a href="https://github.com/oxcar/mapache/issues?q=author%3Amistenman" title="Bug reports">🪲</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/mellangr"><img src="https://avatars.githubusercontent.com/u/20912330?v=4?s=80" width="80px;" alt="mellangr"/><br /><sub><b>mellangr</b></sub></a><br /><a href="#ideas-mellangr" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/patricks"><img src="https://avatars.githubusercontent.com/u/132167?v=4?s=80" width="80px;" alt="Patrick"/><br /><sub><b>Patrick</b></sub></a><br /><a href="#ideas-patricks" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/StC-OSM"><img src="https://avatars.githubusercontent.com/u/100076956?v=4?s=80" width="80px;" alt="StC-OSM"/><br /><sub><b>StC-OSM</b></sub></a><br /><a href="#ideas-StC-OSM" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/rodrigoes"><img src="https://avatars.githubusercontent.com/u/36699060?v=4?s=80" width="80px;" alt="Rodrigo"/><br /><sub><b>Rodrigo</b></sub></a><br /><a href="#translation-rodrigoes" title="Translation">🌐</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/Robot8A"><img src="https://avatars.githubusercontent.com/u/19521377?v=4?s=80" width="80px;" alt="Héctor Ochoa Ortiz"/><br /><sub><b>Héctor Ochoa Ortiz</b></sub></a><br /><a href="#ideas-Robot8A" title="Ideas, Planning, & Feedback">💡</a> <a href="https://github.com/oxcar/mapache/commits?author=Robot8A" title="Code">💻</a></td>
    </tr>
    <tr>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/ShiauPa46"><img src="https://avatars.githubusercontent.com/u/175497877?v=4?s=80" width="80px;" alt="晓怕ShiauPa"/><br /><sub><b>晓怕ShiauPa</b></sub></a><br /><a href="#ideas-ShiauPa46" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/LaoshuBaby"><img src="https://avatars.githubusercontent.com/u/42690037?v=4?s=80" width="80px;" alt="快乐的老鼠宝宝"/><br /><sub><b>快乐的老鼠宝宝</b></sub></a><br /><a href="#ideas-LaoshuBaby" title="Ideas, Planning, & Feedback">💡</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/hanming5"><img src="https://avatars.githubusercontent.com/u/249250047?v=4?s=80" width="80px;" alt="Han Ming"/><br /><sub><b>Han Ming</b></sub></a><br /><a href="https://github.com/oxcar/mapache/issues?q=author%3Ahanming5" title="Bug reports">🪲</a> <a href="https://github.com/oxcar/mapache/commits?author=hanming5" title="Code">💻</a></td>
      <td align="center" valign="top" width="16.67%"><a href="https://github.com/Hungtof"><img src="https://avatars.githubusercontent.com/u/370360852?v=4?s=80" width="80px;" alt="Hungtof"/><br /><sub><b>Hungtof</b></sub></a><br /><a href="https://github.com/oxcar/mapache/issues?q=author%3AHungtof" title="Bug reports">🪲</a> <a href="#translation-Hungtof" title="Translation">🌐</a></td>
    </tr>
  </tbody>
</table>

<!-- markdownlint-restore -->
<!-- prettier-ignore-end -->

<!-- ALL-CONTRIBUTORS-LIST:END -->

## License

Mapache is free software: you can redistribute it and/or modify it under
the terms of the [GNU General Public License](LICENSE), version 3 or (at
your option) any later version. Fonts, icons, presets and what is fetched
from other services keep their own licenses: see
[THIRD_PARTY.md](THIRD_PARTY.md). Map data © OpenStreetMap
contributors (ODbL).
