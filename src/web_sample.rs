use crate::{SAMPLE, archive::Archive, detect};
use std::{fmt::Write, fs, path::Path};

// Generate only the public sample and panel bounds, with no desktop code in the browser.
#[test]
#[ignore = "build the GitHub Pages demo"]
fn export() -> Result<(), Box<dyn std::error::Error>> {
    let out = Path::new("dist/web");
    fs::create_dir_all(out)?;
    let file = fs::File::open(Path::new("assets").join(SAMPLE))?;
    let mut comic = Archive::open(file, "cbz")?;
    let mut script = String::from("const samplePages = [\n");
    for n in 1..=comic.len() {
        let bytes = comic.page(n - 1)?;
        let image =
            image::load_from_memory_with_format(&bytes, image::ImageFormat::WebP)?.into_rgb8();
        let (w, h) = image.dimensions();
        let panels = detect::detect(&image, false)?;
        let mut reversed = panels.clone();
        detect::order(&mut reversed, true);
        fs::write(out.join(format!("sample-{n}.webp")), bytes)?;
        image::imageops::thumbnail(&image, 160, 240).save(out.join(format!("thumb-{n}.jpg")))?;
        writeln!(
            script,
            "  {{page:[0,0,{w},{h}], panels:{panels:?}, reversed:{reversed:?}, src:'sample-{n}.webp', thumb:'thumb-{n}.jpg'}},"
        )?;
    }
    script.push_str("];\n");
    fs::write(out.join("sample.js"), script)?;
    fs::copy("assets/panelight.svg", out.join("panelight.svg"))?;
    // Keep the offline reader's cache and its displayed version in sync.
    for name in ["index.html", "sw.js"] {
        let template = fs::read_to_string(Path::new("web").join(name))?;
        fs::write(
            out.join(name),
            template.replace("{{VERSION}}", crate::VERSION),
        )?;
    }
    for name in [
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
    ] {
        fs::copy(Path::new("web").join(name), out.join(name))?;
    }
    Ok(())
}

#[test]
#[ignore = "desktop half of the browser interoperability test"]
fn corrections() {
    use crate::progress::{Layout, Layouts, export_layouts_json, read_layouts_json_file};
    let root = Path::new("target/validation");
    fs::create_dir_all(root).unwrap();
    let mut layout = Layout {
        size: [1024, 1536],
        panels: vec![[0, 0, 512, 1536], [512, 0, 1024, 1536]],
    };
    if std::env::var_os("PANELIGHT_CHECK_IMPORT").is_some() {
        layout.panels.reverse();
        let imported = read_layouts_json_file(&root.join("web.json")).unwrap();
        assert_eq!(imported.len(), 1);
        // Web detection uses a 1024-pixel long edge. Compare in that space
        // to preserve the reader's actual rounding at the middle boundary.
        let web = &imported[&0];
        assert_eq!(web.size, [683, 1024]);
        assert_eq!(web.panels, layout.scaled_to(web.size).unwrap());
    } else {
        let json = export_layouts_json(&Layouts::from([(0, layout)]));
        fs::write(root.join("desktop.json"), json).unwrap();
    }
}
