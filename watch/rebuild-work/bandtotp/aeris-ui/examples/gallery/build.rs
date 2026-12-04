use std::{env, fs, path::PathBuf};

fn main() {
    const CONFIG: &str = "aeris.config.toml";
    const COLOR_KEYS: [&str; 9] = [
        "background", "primary_text", "secondary_text", "accent", "switch", "error", "ring",
        "success", "warning",
    ];

    println!("cargo:rerun-if-changed={CONFIG}");
    const PREPARED: &str = "AERIS_COMPILED_THEME";
    println!("cargo:rerun-if-env-changed={PREPARED}");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("aeris_theme.rs");
    if let Some(source) = env::var_os(PREPARED) {
        let source = PathBuf::from(source);
        println!("cargo:rerun-if-changed={}", source.display());
        fs::copy(source, &output).expect("could not copy the compiled Aeris theme");
        return;
    }
    assert!(
        env::var_os("CANOPUS_TARGET_ID").is_none(),
        "构建 Gallery 安装包请运行 examples/gallery/build.sh，以便同时生成主题位图"
    );
    let source = fs::read_to_string(CONFIG).expect("could not read aeris.config.toml");
    let config: toml::value::Table =
        toml::from_str(&source).expect("invalid TOML in aeris.config.toml");
    let theme = config
        .get("theme")
        .and_then(toml::Value::as_table)
        .expect("aeris.config.toml requires a [theme] table");
    for key in theme.keys() {
        assert!(matches!(key.as_str(), "button_style" | "accent_button_tone" | "colors"), "{CONFIG}: unknown key {key}");
    }
    let style = match theme.get("button_style").and_then(toml::Value::as_str) {
        Some("glass") => "Glass",
        Some("flat") => "Normal",
        _ => panic!("{CONFIG}: button_style must be glass or flat"),
    };
    let mut colors = COLOR_KEYS.map(|_| String::from("None"));
    if let Some(configured) = theme.get("colors") {
        let configured = configured.as_table().expect("colors must be a table");
        for (key, value) in configured {
            let index = COLOR_KEYS
                .iter()
                .position(|&name| name == key.as_str())
                .unwrap_or_else(|| panic!("{CONFIG}: unknown color {key}"));
            let hex = value.as_str().unwrap_or_default();
            assert!(
                hex.len() == 7
                    && hex.starts_with('#')
                    && hex.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit),
                "{CONFIG}: colors.{key} must use #RRGGBB"
            );
            colors[index] = format!("theme::Rgb::parse(b{hex:?})");
        }
    }
    let colors = colors.join(", ");
    fs::write(
        output,
        format!(
            "fn apply_theme() {{
                use aeris_ui::theme::{{self, ButtonTheme}};
                theme::apply_palette(ButtonTheme::{style}, [{colors}]);
            }}\n"
        ),
    )
    .unwrap();
}
