#!/usr/bin/env bash
set -eo pipefail
# Include the license files supplied by each runtime dependency and bundled font.
registry="${CARGO_HOME:-$HOME/.cargo}/registry/src"
cargo tree --locked -e normal --prefix none -f '{p} {l}' "$@" |
    sed '1d; s/ (\*)$//' | sort -u |
    while read -r crate version license; do
        printf '\n%s %s %s\n' "$crate" "$version" "$license"
        for file in "$registry"/*/"$crate-${version#v}"/{LICENSE*,LICENCE*,COPYING*,NOTICE*,fonts/*.txt}; do
            if [[ -f $file ]]; then cat "$file"; printf '\n'; fi
        done
    done
