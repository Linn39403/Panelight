use crate::detect;
use std::{fs, path::Path};

// Generate only the public sample and panel bounds, with no desktop code in the browser.
#[test]
#[ignore = "build the GitHub Pages demo"]
fn export() {
    let out = Path::new("dist/web");
    fs::create_dir_all(out).unwrap();
    let image = image::open("assets/sample/Last Train to Orbit.png")
        .unwrap()
        .to_rgb8();
    let panels = detect::detect(&image, false).unwrap();
    assert_eq!(panels.len(), 5);
    let mut reversed = panels.clone();
    detect::order(&mut reversed, true);
    let (w, h) = image.dimensions();
    fs::write(
        out.join("sample.js"),
        format!("const samplePage = [0, 0, {w}, {h}];\nconst samplePanels = {panels:?};\nconst sampleReversed = {reversed:?};\n"),
    )
    .unwrap();
    fs::copy("assets/panelight.svg", out.join("panelight.svg")).unwrap();
    for name in [
        "index.html",
        "reader.css",
        "reader.js",
        "worker.js",
        "preview.css",
        "preview.js",
        "editor.css",
        "editor.js",
        "library.css",
        "library.js",
        "manifest.json",
        "sw.js",
    ] {
        fs::copy(Path::new("web").join(name), out.join(name)).unwrap();
    }
}
