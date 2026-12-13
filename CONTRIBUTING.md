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

## Translations

The interface strings live in [`crates/app/locales/`](crates/app/locales/),
one file per language: `es.po` (Spanish, complete), `pt-BR.po`
(Brazilian Portuguese), plus `de.po` (German),
`fr.po` (French) and `it.po` (Italian), which are partial and in
progress, and `zh-CN.po` (Simplified Chinese), `zh-TW.po` and `zh-HK.po`
(Traditional Chinese, Taiwan and Hong Kong), ready to translate.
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
