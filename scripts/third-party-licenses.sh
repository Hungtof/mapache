#!/bin/sh
# The licenses of everything a Mapache build hands out, in one text file.
#
#   scripts/third-party-licenses.sh [OUT] [TARGET]
#
# OUT defaults to target/THIRD-PARTY-LICENSES.txt, TARGET to the host's.
# Written: Mapache's own license, the material shipped with the app (fonts,
# icons, data: THIRD_PARTY.md), then every crate mapache-app links for
# TARGET (mapache-cli, handed out with it, links none other) with its license text (cargo-about: about.toml, about.hbs).
# Stops (exit 1) on a crate under a license about.toml doesn't accept.
#
# Needs cargo-about: cargo install cargo-about --locked --features cli
set -eu
cd "$(dirname "$0")/.."

out=${1:-target/THIRD-PARTY-LICENSES.txt}
target=${2:-$(rustc -vV | sed -n 's/^host: //p')}
mkdir -p "$(dirname "$out")"
crates=$(mktemp)
trap 'rm -f "$crates"' EXIT
cargo about generate --fail --locked -m crates/app/Cargo.toml --target "$target" about.hbs -o "$crates"

rule=$(printf '=%.0s' $(seq 78))
line=$(printf -- '-%.0s' $(seq 78))
# One piece of shipped material: what it is, then its license file(s).
shipped() {
    printf '\n%s\n%s\n%s\n' "$line" "$1" "$line"
    shift
    for f in "$@"; do cat "$f"; printf '\n'; done
}
{
    printf 'Mapache: third-party licenses\n\n'
    printf 'Mapache is free software under the GNU GPL, version 3 or later (below).\n'
    printf 'This build also contains the material and the Rust crates listed after\n'
    printf 'it, each under its own license, reproduced here as their licenses ask.\n\n'
    printf '%s\nMapache\n%s\n' "$rule" "$rule"
    cat LICENSE
    printf '\n%s\nMaterial shipped with the app\n%s\n' "$rule" "$rule"
    shipped "Inter (font), SIL Open Font License 1.1" crates/app/assets/fonts/Inter-LICENSE.txt
    shipped "JetBrains Mono (font), SIL Open Font License 1.1" crates/app/assets/fonts/JetBrainsMono-OFL.txt
    shipped "Lucide icons (interface icon font), ISC" crates/app/assets/fonts/Lucide-LICENSE.txt
    shipped "Map point icons: Maki, Temaki, Pinhead (CC0 1.0); Font Awesome Free and Röntgen (CC BY 4.0)" crates/app/assets/poi/LICENSES.md
    shipped "country-coder's borders (countries and regions by place), ISC" crates/core/data/country-coder-LICENSE.md
    shipped "iD tagging schema (presets, fields, translations, deprecated tags), ISC" crates/presets/data/id-tagging-schema/LICENSE.md
    shipped "iD's address formats (how addresses are written in each country), ISC" crates/presets/data/id-editor/LICENSE.md
    shipped "tag2link (links for tags' values: the pack packs/tag2link/), ISC" crates/packs/data/tag2link/LICENSE
    shipped "OpenSidewalkMap's pathway ontology (pathways_oswm.owl), MIT" packs/oswm/LICENSE
    printf '\n'
    cat "$crates"
} > "$out"
echo "$out: $(grep -c ', used by:$' "$out") license texts for $target"
