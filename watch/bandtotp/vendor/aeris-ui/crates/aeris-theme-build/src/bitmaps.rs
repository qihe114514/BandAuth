use aeris_ui::{
    theme::{self, BitmapRole, ButtonTheme, Color, SliderArt},
    theme_asset_decoder::{self as decoder, BLOCK_SIZE},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

use super::{Resolved, Result, UNSET};

#[derive(Serialize)]
struct Entry {
    logical: String,
    role: u8,
    file: String,
    size: usize,
}

#[derive(Serialize)]
struct Manifest {
    values: Vec<u32>,
    bitmaps: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Selection {
    common: Vec<String>,
    targets: BTreeMap<String, Vec<String>>,
}

impl Selection {
    pub(super) fn for_target(self, target: &str) -> Result<BTreeSet<String>> {
        let device = self
            .targets
            .get(target)
            .ok_or_else(|| format!("未配置位图目标 {target}"))?;
        let mut names = BTreeSet::new();
        for key in self.common.into_iter().chain(device.iter().cloned()) {
            if !names.insert(key.clone()) {
                return Err(format!("重复的位图选择 {key}").into());
            }
        }
        Ok(names)
    }
}

fn solid(pixels: &mut [[u8; 4]], color: u32, opacity: u8) {
    let [_, r, g, b] = color.to_be_bytes();
    let opacity = u32::from(opacity);
    for pixel in pixels.iter_mut().filter(|pixel| pixel[3] != 0) {
        for (channel, tint) in pixel.iter_mut().zip([b, g, r]) {
            *channel = ((u32::from(*channel) * (255 - opacity) + u32::from(tint) * opacity + 127)
                / 255) as u8;
        }
    }
}

fn logical_name(name: &str) -> String {
    if name.starts_with("round-")
        && (name.ends_with("-neutral.bin") || name.ends_with("-accent.bin"))
        || name.starts_with("capsule-large-")
    {
        return if name.starts_with("round-") {
            name.replace(".bin", "-v2.bin")
        } else {
            name.replace("capsule-large-", "capsule-large-neutral-v2-")
        };
    }
    name.to_owned()
}

fn paint(name: &str, role: BitmapRole, theme: &Resolved, pixels: &mut [[u8; 4]]) {
    use BitmapRole::*;
    let accent = theme.button;
    let stock = theme.palette.stock_buttons;
    match role {
        Button => solid(pixels, accent.foreground, 255),
        NeutralButton => solid(pixels, Color::PrimaryText.resolve_or(0xDDDDDD), 255),
        Background => solid(pixels, Color::Background.resolve(), 255),
        SecondaryText => solid(pixels, Color::SecondaryText.resolve(), 255),
        FixedGray => solid(pixels, 0x777777, 255),
        RoundButton => solid(
            pixels,
            if stock {
                Color::PrimaryText
                    .resolve_or(theme::accent_button().map_or(0xD7E8FF, |button| button.foreground))
            } else {
                accent.foreground
            },
            255,
        ),
        Default => {
            if let Some(mut slider) = SliderArt::for_asset_with_accent(name, Some(accent)) {
                slider.pixels(pixels);
            } else if let Some(tint) = theme::status_art_tint(name) {
                tint.pixels(pixels);
            } else if name.starts_with("button-normal-") || name.ends_with("-normal-accent-v2.bin")
            {
                solid(
                    pixels,
                    accent.fill,
                    if name.starts_with("button-normal-dimmed-") {
                        128
                    } else {
                        255
                    },
                );
            } else if name.ends_with("-glass-accent-v2.bin") {
                if !stock {
                    let reference =
                        if name.starts_with("round-top-") || name.starts_with("round-bottom-") {
                            [35, 139, 250]
                        } else {
                            [29, 134, 243]
                        };
                    accent.tint_pixels(pixels, reference);
                }
            } else if name.starts_with("gallery-capsule-primary-") {
                if stock {
                    solid(pixels, accent.fill, 160);
                } else {
                    accent.tint_pixels(pixels, [0, 136, 255]);
                }
            } else if name.starts_with("capsule-primary-") || name == "header-button-primary.bin" {
                let reference = if name == "header-button-primary.bin" {
                    [255, 157, 0]
                } else {
                    [255, 132, 0]
                };
                if stock {
                    solid(pixels, accent.fill, 160);
                } else {
                    accent.tint_pixels(pixels, reference);
                }
            } else if name == "band11-slide-glass.bin" {
                accent.tint_pixels(pixels, [29, 134, 243]);
            } else if name.ends_with("switch-on.bin") || name == "card-switch-on-bg.bin" {
                solid(pixels, Color::Switch.resolve(), 255);
            } else if name == "progress-ring-track.bin" {
                solid(pixels, Color::PrimaryText.resolve(), 255);
            } else if name.starts_with("progress-ring-") || name.starts_with("timer-ring-") {
                solid(pixels, Color::Ring.resolve(), 255);
            }
        }
    }
}

fn rust_theme(theme: &Resolved, bitmaps: &[Entry]) -> String {
    let mut source = String::from("fn apply_theme() {\n    use aeris_ui::theme::{self, BitmapRole, ButtonTheme, CompiledBitmap, CompiledTheme};\n");
    writeln!(
        source,
        "    static THEME: CompiledTheme = CompiledTheme {{\n        style: ButtonTheme::{:?},",
        theme.style
    )
    .unwrap();
    source.push_str("        colors: [");
    for color in theme.colors {
        if let Some(color) = color {
            write!(source, "Some(theme::Rgb::from_u32({})), ", color.to_u32()).unwrap();
        } else {
            source.push_str("None, ");
        }
    }
    writeln!(source, "],\n        accent_text: {},", theme.text).unwrap();
    writeln!(
        source,
        "        accent_button: theme::{:?},\n        stock_buttons: {},\n        status_gradients: {:?},\n        bitmaps: &[",
        theme.button, theme.palette.stock_buttons, theme.gradients
    ).unwrap();
    for entry in bitmaps {
        writeln!(source, "            CompiledBitmap {{ logical: b{:?}, role: BitmapRole::{:?}, file: b{:?}, size: {} }},",
            format!("{}\0", entry.logical), BitmapRole::ALL[entry.role as usize], format!("{}\0", entry.file), entry.size).unwrap();
    }
    source.push_str("        ],\n    };\n    theme::apply_compiled(&THEME);\n}\n");
    source
}

fn store_bitmap(output: &Path, files: &mut BTreeSet<String>, data: &[u8]) -> Result<String> {
    let hash = Sha256::digest(data);
    let digest = hash[..16].iter().fold(String::new(), |mut value, byte| {
        write!(value, "{byte:02x}").unwrap();
        value
    });
    let file = format!("aeris-{digest}.bin");
    if files.insert(file.clone()) {
        fs::write(output.join(&file), data)?;
    }
    Ok(file)
}

pub(super) fn compile(
    theme: &Resolved,
    target: &str,
    output: &Path,
    mut requested: Option<BTreeSet<String>>,
    app_bitmaps: &[PathBuf],
) -> Result<Vec<String>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../aeris-ui/assets");
    let mut sources = fs::read_dir(root)?.collect::<std::io::Result<Vec<_>>>()?;
    sources.sort_unstable_by_key(|entry| entry.file_name());
    fs::create_dir_all(output)?;
    let mut bitmaps = Vec::new();
    let mut files = BTreeSet::new();
    let mut scratch = [0; BLOCK_SIZE];
    let band11 = target == "preview" || target.starts_with("xiaomi-band-11-");
    for source in sources {
        let filename = source.file_name();
        let Some(original) = filename.to_str().and_then(|name| name.strip_suffix(".lz4")) else {
            continue;
        };
        if original.starts_with("band11-") && !band11 {
            continue;
        }
        let logical = logical_name(original);
        let mut roles = BitmapRole::ALL
            .into_iter()
            .filter(|role| role.is_builtin(&logical))
            .filter(|role| {
                requested
                    .as_mut()
                    .is_none_or(|names| names.remove(&format!("{logical}:{role:?}")))
            })
            .map(Some)
            .collect::<Vec<_>>();
        if requested
            .as_mut()
            .is_some_and(|names| names.remove(&logical))
        {
            if roles.contains(&Some(BitmapRole::Default)) {
                return Err(format!("{logical} 不能同时选择原图和 Default 角色").into());
            }
            roles.push(None);
        }
        if roles.is_empty() {
            continue;
        }
        let packed = fs::read(source.path())?;
        let mut raw = Vec::new();
        decoder::decode(&packed, &mut scratch, |chunk| {
            raw.extend_from_slice(chunk);
            Some(())
        })
        .ok_or_else(|| format!("无法解包 {original}"))?;
        let [magic, format, _, _, w0, w1, h0, h1, s0, s1, _, _, ..] = raw[..] else {
            return Err(format!("无效 LVGL 位图 {original}").into());
        };
        let width = usize::from(u16::from_le_bytes([w0, w1]));
        let height = usize::from(u16::from_le_bytes([h0, h1]));
        let stride = usize::from(u16::from_le_bytes([s0, s1]));
        if magic != 0x19
            || format != 0x10
            || width == 0
            || height == 0
            || stride != width * 4
            || raw.len() != 12 + stride * height
        {
            return Err(format!("无效 LVGL 位图 {original}").into());
        }
        for role in roles {
            let mut data = raw.clone();
            if let Some(role) = role {
                paint(&logical, role, theme, data[12..].as_chunks_mut::<4>().0);
            }
            let file = store_bitmap(output, &mut files, &data)?;
            bitmaps.push(Entry {
                logical: logical.clone(),
                role: role.unwrap_or(BitmapRole::Default) as u8,
                file,
                size: data.len(),
            });
        }
    }
    if let Some(missing) = requested.filter(|names| !names.is_empty()) {
        return Err(format!(
            "主题位图白名单包含未匹配项: {}",
            missing.into_iter().collect::<Vec<_>>().join(", ")
        )
        .into());
    }
    for path in app_bitmaps {
        let logical = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("无效资源文件名")?;
        let data = fs::read(path)?;
        bitmaps.push(Entry {
            logical: logical.to_owned(),
            role: BitmapRole::Default as u8,
            file: store_bitmap(output, &mut files, &data)?,
            size: data.len(),
        });
    }
    bitmaps.sort_unstable_by(|a, b| a.logical.cmp(&b.logical).then_with(|| a.role.cmp(&b.role)));
    if bitmaps
        .windows(2)
        .any(|pair| pair[0].logical == pair[1].logical && pair[0].role == pair[1].role)
    {
        return Err("位图资源文件名和角色重复".into());
    }
    fs::write(output.join("aeris_theme.rs"), rust_theme(theme, &bitmaps))?;
    let mut values = vec![match theme.style {
        ButtonTheme::Glass => 1,
        ButtonTheme::Normal => 2,
    }];
    values.extend(
        theme
            .colors
            .map(|color| color.map_or(UNSET, |rgb| rgb.to_u32())),
    );
    values.push(theme.text);
    values.extend([
        theme.button.fill,
        theme.button.foreground,
        u32::from(theme.palette.stock_buttons),
    ]);
    for stops in theme.gradients {
        values.extend(stops.unwrap_or([UNSET; 9]));
    }
    fs::write(
        output.join("manifest.json"),
        serde_json::to_vec(&Manifest { values, bitmaps })?,
    )?;
    Ok(files.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::{compile, Selection};
    use crate::{resolve, Settings};
    use std::{collections::BTreeSet, env, fs, process};

    #[test]
    fn selection_combines_common_and_target_bitmaps() {
        let selection: Selection = toml::from_str(
            r#"
                common = ["header-background.bin:Background"]
                [targets]
                watch = ["round-standard-glass-neutral-v2.bin"]
            "#,
        )
        .unwrap();

        assert_eq!(
            selection.for_target("watch").unwrap(),
            BTreeSet::from([
                "header-background.bin:Background".to_owned(),
                "round-standard-glass-neutral-v2.bin".to_owned(),
            ])
        );
    }

    #[test]
    fn selection_rejects_duplicate_and_unknown_targets() {
        let duplicate: Selection = toml::from_str(
            r#"
                common = ["same.bin"]
                [targets]
                watch = ["same.bin"]
            "#,
        )
        .unwrap();
        assert!(duplicate.for_target("watch").is_err());

        let missing_target: Selection = toml::from_str(
            r#"
                common = []
                [targets]
                watch = []
            "#,
        )
        .unwrap();
        assert!(missing_target.for_target("other").is_err());
    }

    #[test]
    fn compile_rejects_raw_and_default_for_the_same_bitmap() {
        let theme = resolve(Settings::default()).unwrap();
        let output = env::temp_dir().join(format!("aeris-bitmap-conflict-{}", process::id()));
        fs::create_dir(&output).unwrap();
        let selection = BTreeSet::from([
            "timer-ring-detail-0.bin".to_owned(),
            "timer-ring-detail-0.bin:Default".to_owned(),
        ]);
        let result = compile(&theme, "preview", &output, Some(selection), &[]);
        let emitted_manifest = output.join("manifest.json").exists();
        fs::remove_dir_all(&output).unwrap();

        assert!(result
            .unwrap_err()
            .to_string()
            .contains("不能同时选择原图和 Default 角色"));
        assert!(!emitted_manifest);
    }
}
