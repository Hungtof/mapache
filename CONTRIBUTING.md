# Contributing to Mapache

## Use it

The best way to support Mapache is to use it:
[download it](https://oxcar.github.io/mapache/), map with it, and
open an issue when something goes wrong or could be better.

- **A bug**: what you did, what you expected, and what happened; the
  version (**Help → About Mapache**, or **Mapache → About Mapache** on
  macOS), your operating system, and the data if you can share it
  (a small `.osm` file, or the area and object IDs).
- **An idea**: what you want to map or do, and what gets in the way today.

If you open and issue, please test it against the release to give feedback so we can close the issue. 

## Test on Windows or Linux

Mapache is made and tried mostly on macOS, so a fix for Windows or Linux
(a graphics driver, a trackpad, a window that misbehaves) often goes out
without anyone having seen it work. If you use one of them, you can help
a lot by trying those fixes:

- Issues waiting for someone to try them are labeled
  [`windows`](https://github.com/oxcar/mapache/issues?q=is%3Aissue+is%3Aopen+label%3Awindows)
  or [`linux`](https://github.com/oxcar/mapache/issues?q=is%3Aissue+is%3Aopen+label%3Alinux).
- Each one says what to try. Download the latest version and try it on
  your computer.
- Comment on the issue with what happened, even if it all worked: the
  version, your system (Windows 11, Ubuntu 24.04 with Wayland…), and for
  graphics problems your graphics card. If something went wrong, add the
  lines of the log from the last "started" on (**Show in folder** in
  the log window, or `mapache.log` in Mapache's settings folder, as
  [Getting started](docs/guide/getting-started.md) explains).

## Translations

The interface strings live in [`crates/app/locales/`](crates/app/locales/),
one file per language: `es.po` (Spanish, complete), `pt-BR.po`
(Brazilian Portuguese), plus `de.po` (German),
`fr.po` (French) and `it.po` (Italian), which are partial and in
progress, and `ja.po` (Japanese), `zh-CN.po` (Simplified Chinese),
`zh-TW.po` and `zh-HK.po` (Traditional Chinese, Taiwan and Hong Kong),
ready to translate.
`mapache.pot` is the template containing every English string.

- Translate with [Poedit](https://poedit.net) or any text editor: each
  `msgid` is the English text, its `msgstr` the translation.
- Keep what is in braces as it is (`{name}`, `{n}`): Mapache fills it in.
- A text you aren't sure about can stay empty: the English one shows.
- For a language that isn't there yet, open an issue and it will be added.

A pull request with the translated file is welcome.

## Pull requests

For anything other than translations, I can't promise to review the pull
requests that come in. If you'd like to change something, open an issue
first and say what you'd like to do: we can see whether it fits the
project before you put work into it.

## Building from source

See [docs/building.md](docs/building.md).
