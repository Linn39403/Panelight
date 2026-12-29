#!/bin/sh
set -eu
cd "$(dirname "$0")/../assets/model"
url=https://huggingface.co/forkger/manga-panel-rfdetr/resolve/4affe8220ac7869e8b0ae9469364147ab9e7d7a5/manga-panel-rfdetr-med-576.onnx
sha=38d42cd9717359914aa40376ec554c7741e4abf37c989ce8a16e6c7c9bc37a29

verify() {
    if command -v sha256sum >/dev/null; then
        echo "$sha  $1" | sha256sum -c -
    else
        echo "$sha  $1" | shasum -a 256 -c -
    fi
}
if [ -f panels.onnx ] && verify panels.onnx; then exit 0; fi
part=$(mktemp panels.part.XXXXXX)
trap 'rm "$part"' EXIT
curl --fail --location --retry 3 "$url" -o "$part"
verify "$part" || { echo 'Model checksum mismatch' >&2; exit 1; }
mv "$part" panels.onnx
trap - EXIT
