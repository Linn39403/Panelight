#!/usr/bin/env bash
# Build the Lite demo on x86_64 Linux with Rust's wasm32 target and cwebp.
set -euo pipefail
version=0.2.131
tool="wasm-bindgen-$version-x86_64-unknown-linux-musl"
if [[ ! -x target/$tool/wasm-bindgen ]]; then
    mkdir -p target
    curl -fLsS --retry 3 "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/$version/$tool.tar.gz" -o "target/$tool.tar.gz"
    echo "98086fb6ceb07d67906c476c7d1ea86fa1a0c6b8ccf5d1023acdaf7088fec862  target/$tool.tar.gz" | sha256sum -c -
    tar xzf "target/$tool.tar.gz" -C target "$tool/wasm-bindgen"
fi
cargo test --locked web_sample::export -- --ignored --exact
cwebp -quiet -q 88 "assets/sample/Last Train to Orbit.png" -o dist/web/sample.webp
CARGO_PROFILE_RELEASE_STRIP=false cargo build --locked --release -p panelight-web -p panelight-pdf --target wasm32-unknown-unknown
"target/$tool/wasm-bindgen" --target web --no-typescript --out-dir dist/web --out-name lite \
    target/wasm32-unknown-unknown/release/panelight_web.wasm
"target/$tool/wasm-bindgen" --target web --no-typescript --out-dir dist/web --out-name pdf \
    target/wasm32-unknown-unknown/release/panelight_pdf.wasm
{ cat LICENSE; ./scripts/notices.sh -p panelight-web -p panelight-pdf --target wasm32-unknown-unknown; } > dist/web/licenses.txt
