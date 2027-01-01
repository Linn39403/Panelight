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

./scripts/notices.sh "${features[@]}" > "$out/ThirdPartyNotices.txt"

if [[ $platform == Windows-x64 ]]; then
    cp "$release/panelight.exe" "$out/"
    # Generate a Windows icon alongside the executable if ImageMagick is available.
    if command -v magick >/dev/null; then
        magick -background none assets/panelight.svg -define icon:auto-resize=256,128,64,48,32,16 "$out/panelight.ico" || true
    fi
    # Windows ships bsdtar with ZIP support.
    /c/Windows/System32/tar.exe -a -cf "dist/$name.zip" -C "$(cygpath -w "$stage")" "$name"
elif [[ $platform == macOS-arm64 ]]; then
    # Build a proper double-clickable .app bundle.
    app="$out/Panelight $edition.app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    mv "$out/assets" "$app/Contents/Resources/assets"
    cp "$release/panelight" "$app/Contents/MacOS/panelight"
    chmod +x "$app/Contents/MacOS/panelight"
    icon_entry=""
    if command -v rsvg-convert >/dev/null && command -v iconutil >/dev/null; then
        iconset="$stage/Panelight.iconset"
        mkdir -p "$iconset"
        for sz in 16 32 128 256 512; do
            rsvg-convert -w "$sz" -h "$sz" assets/panelight.svg -o "$iconset/icon_${sz}x${sz}.png"
            rsvg-convert -w $((sz * 2)) -h $((sz * 2)) assets/panelight.svg -o "$iconset/icon_${sz}x${sz}@2x.png"
        done
        if iconutil -c icns "$iconset" -o "$app/Contents/Resources/Panelight.icns"; then
            icon_entry=$'    <key>CFBundleIconFile</key>\n    <string>Panelight</string>'
        fi
    fi
    version=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n1)
    id_edition=$(printf '%s' "$edition" | tr '[:upper:]' '[:lower:]')
    cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>Panelight $edition</string>
    <key>CFBundleDisplayName</key>
    <string>Panelight $edition</string>
    <key>CFBundleIdentifier</key>
    <string>io.github.linn39403.panelight.$id_edition</string>
    <key>CFBundleVersion</key>
    <string>${version:?Missing package version}</string>
    <key>CFBundleShortVersionString</key>
    <string>${version}</string>
    <key>CFBundleExecutable</key>
    <string>panelight</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>CFBundleDocumentTypes</key>
    <array>
        <dict>
            <key>CFBundleTypeName</key>
            <string>Comic Book ZIP Archive</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>Alternate</string>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>cbz</string>
            </array>
        </dict>
        <dict>
            <key>CFBundleTypeName</key>
            <string>Comic Book RAR Archive</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>Alternate</string>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>cbr</string>
            </array>
        </dict>
        <dict>
            <key>CFBundleTypeName</key>
            <string>Comic Book 7z Archive</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>Alternate</string>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>cb7</string>
            </array>
        </dict>
        <dict>
            <key>CFBundleTypeName</key>
            <string>Comic Book TAR Archive</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>Alternate</string>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>cbt</string>
            </array>
        </dict>
        <dict>
            <key>CFBundleTypeName</key>
            <string>EPUB Book</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>Alternate</string>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>epub</string>
            </array>
        </dict>
        <dict>
            <key>CFBundleTypeName</key>
            <string>PDF Document</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>Alternate</string>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>pdf</string>
            </array>
        </dict>
        <dict>
            <key>CFBundleTypeName</key>
            <string>ZIP Archive</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>Alternate</string>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>zip</string>
            </array>
        </dict>
        <dict>
            <key>CFBundleTypeName</key>
            <string>RAR Archive</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>Alternate</string>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>rar</string>
            </array>
        </dict>
        <dict>
            <key>CFBundleTypeName</key>
            <string>7z Archive</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>Alternate</string>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>7z</string>
            </array>
        </dict>
        <dict>
            <key>CFBundleTypeName</key>
            <string>TAR Archive</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>Alternate</string>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>tar</string>
            </array>
        </dict>
        <dict>
            <key>CFBundleTypeName</key>
            <string>PNG Image</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>Alternate</string>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>png</string>
            </array>
        </dict>
        <dict>
            <key>CFBundleTypeName</key>
            <string>JPEG Image</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>Alternate</string>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>jpg</string>
                <string>jpeg</string>
                <string>jfif</string>
            </array>
        </dict>
        <dict>
            <key>CFBundleTypeName</key>
            <string>WebP Image</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>Alternate</string>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>webp</string>
            </array>
        </dict>
        <dict>
            <key>CFBundleTypeName</key>
            <string>GIF Image</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>Alternate</string>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>gif</string>
            </array>
        </dict>
        <dict>
            <key>CFBundleTypeName</key>
            <string>BMP Image</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>Alternate</string>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>bmp</string>
            </array>
        </dict>
    </array>
$icon_entry
</dict>
</plist>
EOF
    # The linker signs only the executable. Seal the finished bundle last.
    plutil -lint "$app/Contents/Info.plist"
    if [[ -n ${MACOS_SIGNING_IDENTITY:-} || -n ${MACOS_NOTARY_PROFILE:-} ]]; then
        if [[ -z ${MACOS_SIGNING_IDENTITY:-} || -z ${MACOS_NOTARY_PROFILE:-} ]]; then
            echo "Set both MACOS_SIGNING_IDENTITY and MACOS_NOTARY_PROFILE for notarization." >&2
            exit 1
        fi
        sign=(--sign "$MACOS_SIGNING_IDENTITY" --options runtime --timestamp)
        notary=(--keychain-profile "$MACOS_NOTARY_PROFILE" --wait)
        if [[ -n ${MACOS_SIGNING_KEYCHAIN:-} ]]; then
            sign+=(--keychain "$MACOS_SIGNING_KEYCHAIN")
            notary+=(--keychain "$MACOS_SIGNING_KEYCHAIN")
        fi
    else
        echo "Using ad hoc signing. Gatekeeper may require approval for downloads."
        sign=(--sign - --timestamp=none)
    fi
    for lib in "$out"/*.dylib; do
        [[ -f $lib ]] || continue
        lipo "$lib" -verify_arch arm64
        codesign --force "${sign[@]}" "$lib"
        mv "$lib" "$app/Contents/MacOS/"
    done
    codesign --force "${sign[@]}" "$app"
    codesign --verify --deep --strict --verbose=2 "$app"

    if [[ -n ${MACOS_NOTARY_PROFILE:-} ]]; then
        ditto -c -k --keepParent "$app" "$stage/submit.zip"
        xcrun notarytool submit "$stage/submit.zip" "${notary[@]}"
        xcrun stapler staple "$app"
    fi

    # Test what users extract. Only promote a verified archive into dist.
    archive="$stage/$name.tar.gz"
    tar -czf "$archive" -C "$stage" "$name"
    mkdir "$stage/check"
    tar -xzf "$archive" -C "$stage/check"
    extracted="$stage/check/$name/Panelight $edition.app"
    test -x "$extracted/Contents/MacOS/panelight"
    test -s "$extracted/Contents/_CodeSignature/CodeResources"
    codesign --verify --deep --strict --verbose=2 "$extracted"
    if [[ -n ${MACOS_NOTARY_PROFILE:-} ]]; then
        xcrun stapler validate "$extracted"
        spctl --assess --type execute --verbose=2 "$extracted"
    fi
    mv "$archive" "dist/$name.tar.gz"
else
    cp "$release/panelight" "$out/"
    tar -czf "dist/$name.tar.gz" -C "$stage" "$name"
fi
