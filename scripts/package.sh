#!/usr/bin/env bash
# Package a release build from the repository root.
set -eo pipefail
edition=${1:?Expected Lite or AI}
release="target/${CARGO_BUILD_TARGET:+$CARGO_BUILD_TARGET/}release"
case "$(uname -s)" in
    Linux) platform=Linux-x64 ;;
    Darwin) platform=macOS-arm64; lipo "$release/panelight" -verify_arch arm64 ;;
    MINGW*|MSYS*) platform=Windows-x64 ;;
    *) exit 1 ;;
esac
name="Panelight-$edition-$platform"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
out="$stage/$name"
mkdir -p "$out/assets" "$out/docs" dist
cp LICENSE "$out/"
cp docs/{architecture.svg,PERFORMANCE.md,RAM.csv} "$out/docs/"
sed '/^\[Guided reading\]/d' docs/GUIDE.md > "$out/docs/GUIDE.md"
cp -R assets/sample assets/panelight.svg "$out/assets/"
if [[ $platform == Linux-x64 ]]; then
    cp scripts/desktop.sh "$out/"
fi
features=()
if [[ $edition == AI ]]; then
    features=(--features ai)
    mkdir "$out/assets/model"
    cp assets/model/{panels.onnx,LICENSE,NOTICE,ONNXRuntime.txt} "$out/assets/model/"
    for lib in "$release"/*.{dll,dylib,so,so.*}; do
        if [[ -f $lib ]]; then cp -L "$lib" "$out/"; fi
    done
elif [[ $edition != Lite ]]; then
    exit 1
fi

# Include the license files supplied by each runtime dependency and bundled font.
registry="${CARGO_HOME:-$HOME/.cargo}/registry/src"
cargo tree --locked -e normal --prefix none -f '{p} {l}' "${features[@]}" |
    sed '1d; s/ (\*)$//' | sort -u |
    while read -r crate version license; do
        printf '\n%s %s %s\n' "$crate" "$version" "$license"
        for file in "$registry"/*/"$crate-${version#v}"/{LICENSE*,LICENCE*,COPYING*,NOTICE*,fonts/*.txt}; do
            if [[ -f $file ]]; then cat "$file"; printf '\n'; fi
        done
    done > "$out/ThirdPartyNotices.txt"

if [[ $platform == Windows-x64 ]]; then
    cp "$release/panelight.exe" "$out/"
    # Windows ships bsdtar with ZIP support.
    /c/Windows/System32/tar.exe -a -cf "dist/$name.zip" -C "$(cygpath -w "$stage")" "$name"
else
    cp "$release/panelight" "$out/"
    tar -czf "dist/$name.tar.gz" -C "$stage" "$name"
fi
