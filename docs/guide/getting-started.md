# Getting started

English · [Español](es/getting-started.md)

Mapache is in beta: it works well for day-to-day mapping, though you may
still run into rough edges. If something goes wrong, please report it in
an [issue](https://github.com/oxcar/mapache/issues).

> [!NOTE]
> By default, Mapache connects to the **OSM development server** — a
> sandbox with test data — so nothing you try reaches openstreetmap.org.
> It has accounts of its own: to upload there, create one at
> [master.apis.dev.openstreetmap.org](https://master.apis.dev.openstreetmap.org/user/new)
> (your openstreetmap.org account doesn't sign in there). When you're ready to edit real map data, add your openstreetmap.org
> account in **Settings → Services** and select it.

## Download

Get Mapache from its [website](https://oxcar.github.io/mapache/) for your
operating system and processor: macOS (Apple silicon or Intel), Windows,
or Linux (`x86_64`, or `arm64` for ARM processors). Each download
includes the licenses of all bundled components
(`THIRD-PARTY-LICENSES.txt`; in the app, **Help → Third-party
licenses**, or **Mapache → Third-party licenses** on macOS).

- **macOS**: unzip `Mapache-macos-arm64.zip` (Apple silicon) or
  `Mapache-macos-x86_64.zip` (Intel) and move Mapache to Applications.
  The first time you open it, macOS may block it. In **System Settings →
  Privacy & Security**, click **Open Anyway** (on older versions,
  right-click the app → **Open**).
- **Windows**: unzip `mapache-windows-x86_64.zip` (or `-arm64` for ARM)
  and run `mapache.exe`. If Windows SmartScreen stops it, click **More
  info → Run anyway**.
- **Linux**: unpack `mapache-linux-x86_64.tar.gz` (or `-arm64` for ARM)
  and run `mapache`. It requires glibc 2.35 or later (Ubuntu 22.04,
  Debian 12, or newer). On an older system, [build it from
  source](../building.md).

## First steps

### The Start Window

![The Start Window: version, development server notice, recent files and downloads, and a mapping tip](images/start.jpg)

When Mapache launches, the **Start Window** helps you jump right in:

- **Unsaved edits**: if a previous session closed unexpectedly, you can
  recover or discard its unsaved edits.
- **Pick up where you left off**: reopens your previous files and
  downloads the same areas fresh, restoring your background imagery.
  The map itself always opens where you left it, with or without work
  to pick up.
- **Recent files, sessions, and downloads**: reopen local files,
  saved sessions (`.mapache` files that bundle all layers, edits,
  imagery, and view into one file), or re-download a recent area with a
  single click. Each server keeps its own history. While the lists are
  still empty, **Open…** and **Download Area…** get you started.
- **What's new and tips**: highlights changes the first time you open a
  new release, shows a quick mapping tip, and reminds you whenever
  uploads are pointed at the development server (or an alternate map).

The Start Window closes as soon as you open or download data. You can
reopen it anytime from **Help → Start Window**, or disable it at launch
in **Settings → General → At start** (or via its own checkbox). Unsaved
edits are still offered for recovery even when the Start Window is turned
off.

### Update checks

Mapache can check for new releases automatically. This is off by default;
turn it on in **Settings → General → Help and updates** or click **Tell me about
new versions** at the top of the Start Window. When enabled, Mapache
checks GitHub on startup (and again after 6 hours if you reopen the Start
Window from the Help menu), sending only its own version number, and
shows a link beside your version when an update is available.

### Your first edit

1. **Open or download data**: use **File → Open** (`Ctrl+O` / `⌘O`) to
   open `.osm`, `.osm.bz2`, or `.osm.pbf` files, or press **D**
   (**Download Area…**), drag a rectangle on the map, and press `Enter`.
2. **Edit**: select, draw, and tag features ([Editing](editing.md),
   [Presets and tags](presets-and-tags.md)).
3. **Check and upload**: add and sign in to your account in **Settings →
   Services**, then review and upload your changes
   ([Checking and uploading](checking-and-uploading.md)).

## Coming from JOSM or iD

Mapache lets you keep familiar habits and resources from both editors:

- **Coming from JOSM:**
  - **Shortcuts**: switch to **Settings → Keyboard and mouse → Shortcuts
    like JOSM** (see the full list in
    [Keyboard shortcuts](shortcuts.md#shortcuts-like-josm)).
  - **Remote control**: "Edit in JOSM" buttons on openstreetmap.org,
    Osmose, MapRoulette, and the Tasking Manager open directly in
    Mapache ([Remote control](remote-control.md)).
  - **Rules, presets, and map styles**: install JOSM's validator rules
    or custom `.mapcss` / `.xml` preset files in **Settings → Packs**
    ([Checking and uploading](checking-and-uploading.md#packs)), and add
    JOSM map paint styles in **Settings → Map → Get JOSM styles…**.
  - **Sessions**: `.mapache` sessions work like JOSM's `.joz`, and `.osm`
    / `.osc` files remain compatible.
- **Coming from iD:**
  - **Presets**: all of iD's presets and fields are built in by default
    ([Presets and tags](presets-and-tags.md)).
  - **Panning on empty map**: in **Settings → Keyboard and mouse → Mouse
    and trackpad**, set empty-map drag to **Pan** (and optionally let
    two-finger trackpad scrolling pan the map).

## When something goes wrong

Errors and warnings appear in the status bar at the bottom of the window
until the next message replaces them. Mapache also records them in its
log with timestamps — and when a server fails to respond, the exact URL
requested and the error returned.

Click the log icon at the far left of the status bar to open the log
window (newest entries at the bottom), with **Copy** and **Show in
folder**. The log is saved as `mapache.log` in Mapache's settings folder
(`~/Library/Application Support/Mapache` on macOS, `%APPDATA%\Mapache`
on Windows, `~/.config/mapache` on Linux). API keys and tokens in URLs
are automatically stripped, so it is safe to paste into an issue report.

If Mapache closes by itself, open it again and look at the log: it has
the internal error that closed it, when there was one, and what was being
done before (a download, how much data came). A line saying that Mapache
didn't close properly, with no error above it, means something else ended
it, such as running out of memory. Paste those lines in an
[issue](https://github.com/oxcar/mapache/issues), from the last "started"
before the crash.

If Mapache can't open its window (a graphics driver it can't use, for
instance), or an internal error stops it, a message says so and where the
log is. When Mapache doesn't start at all, open `mapache.log` from that
folder in a text editor and paste its last lines in the issue.

On Windows and Linux, Mapache tries the graphics interfaces it can use
and keeps one that works. If it still closes right away without a
message, open it again: it then leaves out the one it was using. To pick
one yourself on Windows, open a command prompt in the folder with
`mapache.exe` and run `set WGPU_BACKEND=gl`, then `mapache.exe` (or
`dx12` or `vulkan` instead of `gl`); on Linux, start it from a terminal
with `WGPU_BACKEND=gl` before its name (or `vulkan`). Say in the issue
which one worked.
