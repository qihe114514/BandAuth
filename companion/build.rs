use std::{env, fs};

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
}
