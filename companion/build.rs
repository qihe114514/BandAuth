use base64::Engine;
use std::{env, fmt::Write, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=manifest.json");

    let manifest = fs::read_to_string("manifest.json").expect("read AstroBox manifest");
    let manifest: serde_json::Value =
        serde_json::from_str(&manifest).expect("parse AstroBox manifest");
    assert_eq!(
        manifest["version"].as_str(),
        Some(env!("CARGO_PKG_VERSION")),
        "AstroBox manifest and Cargo package versions must match"
    );

    for (field, variable) in [("name", "PLUGIN_NAME"), ("author", "PLUGIN_AUTHOR")] {
        let value = manifest[field].as_str().expect("expected manifest string");
        println!("cargo:rustc-env={variable}={value}");
    }
    for (field, variable) in [("wasi_version", "PLUGIN_WASI"), ("api_level", "PLUGIN_API")] {
        let value = manifest[field].as_u64().expect("expected manifest integer");
        println!("cargo:rustc-env={variable}={value}");
    }
    let target = env::var("TARGET").expect("Cargo compilation target");
    println!("cargo:rustc-env=PLUGIN_BUILD_TARGET={target}");
    build_icons();
}

fn build_icons() {
    let assets = Path::new("../watch/bandtotp/assets");
    let brands = assets.join("brands");
    println!("cargo:rerun-if-changed={}", assets.display());
    let mut files = fs::read_dir(brands)
        .unwrap()
        .map(|item| item.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "bin"))
        .collect::<Vec<_>>();
    files.sort();
    let mark = icon(&assets.join("bandtotp-mark.bin"), None);
    let mut source = format!(
        "const APP_MARK: &str = {mark:?};\nfn brand_icon_src(name: &str) -> Option<&'static str> {{\n    Some(match name {{\n"
    );
    for path in files {
        let name = path.file_stem().unwrap().to_str().unwrap();
        let data = icon(&path, Some([47, 144, 104]));
        writeln!(source, "        {name:?} => {data:?},").unwrap();
    }
    source.push_str("        _ => return None,\n    })\n}\n");
    fs::write(
        Path::new(&env::var_os("OUT_DIR").unwrap()).join("brand_icons.rs"),
        source,
    )
    .unwrap();
}

fn icon(path: &Path, color: Option<[u8; 3]>) -> String {
    let bytes = fs::read(path).unwrap();
    let width = u16::from_le_bytes([bytes[4], bytes[5]]);
    let height = u16::from_le_bytes([bytes[6], bytes[7]]);
    assert_eq!(bytes[1], 0x10, "expected ARGB8888: {path:?}");
    assert_eq!(
        bytes.len() - 12,
        usize::from(width) * usize::from(height) * 4
    );
    let rgba: Vec<_> = bytes[12..]
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| {
            let [red, green, blue] = color.unwrap_or([pixel[2], pixel[1], pixel[0]]);
            [red, green, blue, pixel[3]]
        })
        .collect();
    let mut output = Vec::new();
    let mut encoder = png::Encoder::new(&mut output, u32::from(width), u32::from(height));
    encoder.set_color(png::ColorType::Rgba);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&rgba)
        .unwrap();
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(output)
    )
}
