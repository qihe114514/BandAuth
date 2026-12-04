use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=Canopus.toml");
    let manifest = fs::read_to_string("Canopus.toml")
        .expect("read Canopus.toml")
        .parse::<toml::Table>()
        .expect("parse Canopus.toml");
    let module = &manifest["module"];
    let version = env::var("CARGO_PKG_VERSION").expect("Cargo package version");
    assert_eq!(
        module["version"].as_str(),
        Some(version.as_str()),
        "Cargo.toml and Canopus.toml must declare the same application version"
    );
    let code = module["version_code"].as_integer().expect("version code");
    let abi = module["canopus_abi"].as_str().expect("Canopus ABI");
    let profile = env::var("PROFILE").expect("Cargo build profile");
    let target = env::var("TARGET").expect("Rust target triple");
    println!("cargo:rustc-env=BANDTOTP_VERSION_CODE={code}");
    println!("cargo:rustc-env=BANDTOTP_CANOPUS_ABI={abi}");
    println!("cargo:rustc-env=BANDTOTP_BUILD_PROFILE={profile}");
    println!("cargo:rustc-env=BANDTOTP_BUILD_TARGET={target}");
    write_theme();
}

fn write_theme() {
    const CONFIG: &str = "aeris.config.toml";
    const COMPILED_THEME: &str = "AERIS_COMPILED_THEME";
    const COLOR_KEYS: [&str; 9] = [
        "background",
        "primary_text",
        "secondary_text",
        "accent",
        "switch",
        "error",
        "ring",
        "success",
        "warning",
    ];
    println!("cargo:rerun-if-changed={CONFIG}");
    println!("cargo:rerun-if-env-changed={COMPILED_THEME}");
    if let Some(source) = env::var_os(COMPILED_THEME) {
        let source = PathBuf::from(source);
        println!("cargo:rerun-if-changed={}", source.display());
        let compiled = fs::read_to_string(source).expect("read compiled Aeris theme");
        let compiled = compiled.replacen("fn apply_theme()", "pub fn apply_theme()", 1);
        fs::write(
            PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"))
                .join("aeris_theme.rs"),
            compiled,
        )
        .expect("write compiled Aeris theme");
        return;
    }
    let config: toml::Table = fs::read_to_string(CONFIG)
        .expect("read Aeris configuration")
        .parse()
        .expect("parse Aeris configuration");
    let theme = &config["theme"];
    let style = match theme["button_style"].as_str() {
        Some("glass") => "Glass",
        Some("flat") => "Normal",
        _ => panic!("{CONFIG}: button_style must be glass or flat"),
    };
    let mut palette = COLOR_KEYS.map(|_| String::from("None"));
    if let Some(colors) = theme.get("colors") {
        for (key, value) in colors.as_table().expect("theme.colors must be a table") {
            let index = COLOR_KEYS
                .iter()
                .position(|name| name == key)
                .unwrap_or_else(|| panic!("{CONFIG}: unknown theme color {key}"));
            let hex = value.as_str().unwrap_or_default();
            assert!(
                hex.len() == 7
                    && hex.starts_with('#')
                    && hex.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit),
                "{CONFIG}: theme.colors.{key} must use #RRGGBB"
            );
            palette[index] = format!("theme::Rgb::parse(b{hex:?})");
        }
    }
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    fs::write(
        output.join("aeris_theme.rs"),
        format!(
            "pub fn apply_theme() {{\n    use aeris_ui::theme::{{self, ButtonTheme}};\n    theme::apply_palette(ButtonTheme::{style}, [{}]);\n}}\n",
            palette.join(", ")
        ),
    )
    .expect("write Aeris theme");
}
