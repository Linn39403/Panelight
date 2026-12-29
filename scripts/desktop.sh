#!/usr/bin/env bash
# Register the extracted Linux package in the current user's Open With menu.
set -eu
root=$(cd -- "$(dirname -- "$0")" && pwd -P)
edition=Lite
if [[ -d $root/assets/model ]]; then edition=AI; fi
data=${XDG_DATA_HOME:-}
if [[ $data != /* ]]; then data="$HOME/.local/share"; fi
apps="$data/applications"
file="$apps/panelight-${edition,,}.desktop"

case ${1:-} in
    install)
        if [[ ! -x $root/panelight || ! -f $root/assets/panelight.svg ]]; then
            echo "Run this script from an extracted Panelight Linux package." >&2
            exit 1
        fi
        if [[ $root == *[[:cntrl:]]* ]]; then
            echo "Move Panelight to a path without control characters." >&2
            exit 1
        fi
        # GLib checks the executable before expanding %% in Exec. Pass the
        # folder to env separately so even paths containing % work.
        command_path=$(printf '%s' "$root" | sed 's/\\/\\\\\\\\/g; s/["$`]/\\\\&/g; s/%/%%/g')
        mkdir -p "$apps"
        temp=$(mktemp "$apps/.panelight.XXXXXX")
        trap 'rm -f -- "$temp"' EXIT
        cat > "$temp" <<EOF
[Desktop Entry]
Type=Application
Name=Panelight $edition
Comment=Read comics and resume from recent covers
TryExec=${root//\\/\\\\}/panelight
Exec=env -C "$command_path" ./panelight %f
Icon=${root//\\/\\\\}/assets/panelight.svg
Terminal=false
Categories=Graphics;Viewer;
Keywords=Comic;Manga;CBZ;CBR;Reader;
StartupWMClass=Panelight
MimeType=application/vnd.comicbook+zip;application/vnd.comicbook-rar;application/x-cbz;application/x-cbr;application/x-cb7;application/x-cbt;application/zip;application/vnd.rar;application/x-7z-compressed;application/x-tar;application/pdf;image/jpeg;image/png;image/gif;image/webp;image/bmp;
EOF
        mv -T -- "$temp" "$file"
        ;;
    uninstall)
        rm -f -- "$file"
        ;;
    *)
        echo "Usage: $0 install|uninstall" >&2
        exit 2
        ;;
esac
if [[ -d $apps ]] && command -v update-desktop-database >/dev/null; then
    update-desktop-database "$apps"
fi
echo "Panelight $edition launcher: $1 complete."
