mod bitmaps;

use aeris_ui::theme::{self, AccentButton, ButtonTheme, Color, Rgb};
use material_colors::{color::Rgb as HctRgb, hct::Hct};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, env, error::Error, fs, io, path::Path, process::Command};

const TONES: [u8; 9] = [8, 20, 35, 45, 55, 65, 78, 90, 98];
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
const UNSET: u32 = 0x1000000;
type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Appearance {
    #[default]
    Glass,
    Flat,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Tone {
    Dark,
    Light,
    #[serde(rename = "default")]
    Original,
}

#[derive(Default, Deserialize)]
struct Settings {
    #[serde(default)]
    button_style: Appearance,
    accent_button_tone: Option<Tone>,
    #[serde(default)]
    colors: BTreeMap<String, String>,
}

#[derive(Serialize)]
struct Pair {
    fill: String,
    foreground: String,
    contrast: f64,
}

#[derive(Serialize)]
struct Palette {
    tones: [u8; 9],
    swatches: [String; 9],
    text: String,
    text_contrast: f64,
    dark: Pair,
    light: Pair,
    default: Pair,
    stock_buttons: bool,
}

struct Resolved {
    palette: Palette,
    colors: [Option<Rgb>; 9],
    style: ButtonTheme,
    text: u32,
    button: AccentButton,
    gradients: [Option<[u32; 9]>; 3],
}

fn hex(rgb: u32) -> String {
    format!("#{rgb:06X}")
}

fn luminance(rgb: u32) -> f64 {
    let [_, r, g, b] = rgb.to_be_bytes();
    let linear = |channel: u8| {
        let value = f64::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

fn contrast(first: u32, second: u32) -> f64 {
    let (first, second) = (luminance(first), luminance(second));
    (first.max(second) + 0.05) / (first.min(second) + 0.05)
}

fn resolve(settings: Settings) -> Result<Resolved> {
    let mut colors = [None; COLOR_KEYS.len()];
    for (key, value) in settings.colors {
        let index = COLOR_KEYS
            .iter()
            .position(|&name| name == key)
            .ok_or_else(|| format!("未知主题色 {key}"))?;
        colors[index] =
            Some(Rgb::parse(value.as_bytes()).ok_or_else(|| format!("{key} 须使用 #RRGGBB"))?);
    }
    let style = match settings.button_style {
        Appearance::Glass => ButtonTheme::Glass,
        Appearance::Flat => ButtonTheme::Normal,
    };
    theme::apply_palette(style, colors);
    let seed = Color::Accent.resolve();
    let background = Color::Background.resolve();
    let rgb = HctRgb::from_u32(seed);
    let source = Hct::new(rgb);
    let gray = rgb.red == rgb.green && rgb.green == rgb.blue;
    let swatches = TONES.map(|tone| {
        let tone = f64::from(tone);
        if gray {
            HctRgb::from_lstar(tone).as_u32()
        } else {
            HctRgb::from(Hct::from(source.get_hue(), source.get_chroma(), tone)).as_u32()
        }
    });
    let text = if !matches!(seed, 0 | 0xffffff) && contrast(seed, background) >= 4.5 {
        seed
    } else {
        swatches
            .into_iter()
            .zip(TONES)
            .min_by(|&(a, at), &(b, bt)| {
                let (ar, br) = (contrast(a, background), contrast(b, background));
                let (ad, bd) = (
                    (f64::from(at) - source.get_tone()).abs(),
                    (f64::from(bt) - source.get_tone()).abs(),
                );
                (br >= 4.5)
                    .cmp(&(ar >= 4.5))
                    .then_with(|| {
                        if ar >= 4.5 && br >= 4.5 {
                            ad.total_cmp(&bd)
                        } else {
                            br.total_cmp(&ar)
                        }
                    })
                    .then_with(|| br.total_cmp(&ar))
            })
            .unwrap()
            .0
    };
    let dark = AccentButton {
        fill: swatches[2],
        foreground: swatches[8],
    };
    let light = AccentButton {
        fill: swatches[6],
        foreground: swatches[0],
    };
    let original = theme::primary_icon_button().unwrap();
    let stock_seed = seed == Color::Accent.default_rgb();
    let tone = settings.accent_button_tone.unwrap_or(if stock_seed {
        Tone::Original
    } else {
        Tone::Dark
    });
    let stock = stock_seed && matches!(tone, Tone::Original);
    let button = match tone {
        Tone::Dark => dark,
        Tone::Light => light,
        Tone::Original => original,
    };
    let pair = |button: AccentButton| Pair {
        fill: hex(button.fill),
        foreground: hex(button.foreground),
        contrast: contrast(button.fill, button.foreground),
    };
    let gradients =
        [Color::Success, Color::Warning, Color::Error].map(Color::custom_status_gradient);
    Ok(Resolved {
        palette: Palette {
            tones: TONES,
            swatches: swatches.map(hex),
            text: hex(text),
            text_contrast: contrast(text, background),
            dark: pair(dark),
            light: pair(light),
            default: pair(original),
            stock_buttons: stock,
        },
        colors,
        style,
        text,
        button,
        gradients,
    })
}

fn main() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [command] if command == "palette" => {
            let theme = resolve(serde_json::from_reader(io::stdin().lock())?)?;
            serde_json::to_writer(io::stdout().lock(), &theme.palette)?;
        }
        [command, target, output] if command == "compile" => {
            let theme = resolve(serde_json::from_reader(io::stdin().lock())?)?;
            bitmaps::compile(&theme, target, Path::new(output), None, &[])?;
        }
        [command, target, config, manifest, staged, output, options @ ..]
            if command == "package" => {
            #[derive(Deserialize)]
            struct Config {
                #[serde(default)]
                theme: Settings,
            }
            let config: Config = toml::from_str(&fs::read_to_string(config)?)?;
            let theme = resolve(config.theme)?;
            let staged = Path::new(staged);
            let output = Path::new(output);
            let selection = options
                .first()
                .map(|path| {
                    let selection = toml::from_str::<bitmaps::Selection>(&fs::read_to_string(path)?)?;
                    selection.for_target(target)
                })
                .transpose()?;
            let mut manifest: toml::Value = toml::from_str(&fs::read_to_string(manifest)?)?;
            let resources = manifest.as_table_mut().ok_or("无效 Canopus 清单")?
                .entry("resources").or_insert_with(|| toml::Value::Table(Default::default()));
            let values = resources.as_table_mut().ok_or("无效资源表")?
                .entry("files").or_insert_with(|| toml::Value::Array(Vec::new()));
            let files_out = values.as_array_mut().ok_or("无效资源文件列表")?;
            let root = staged.parent().ok_or("缺少清单目录")?;
            let relative = output.strip_prefix(root)?;
            let packer = options.get(1);
            let mut app_bitmaps = Vec::new();
            if packer.is_some() {
                let keep_raw = &options[2..];
                files_out.retain(|resource| {
                    if let Some(path) = resource.as_str().filter(|path| {
                        path.ends_with(".bin") && !keep_raw.iter().any(|raw| raw.as_str() == *path)
                    }) {
                        app_bitmaps.push(root.join(path));
                        false
                    } else {
                        true
                    }
                });
            }
            let files = bitmaps::compile(&theme, target, output, selection, &app_bitmaps)?;
            if let Some(packer) = packer {
                let status = Command::new("node")
                    .arg("--experimental-strip-types")
                    .arg(packer)
                    .args(files.iter().map(|file| output.join(file)))
                    .status()?;
                if !status.success() {
                    return Err(format!("位图压缩失败: {status}").into());
                }
            }
            for file in files {
                let file = if packer.is_some() { format!("{file}.lz4") } else { file };
                files_out.push(toml::Value::String(relative.join(file).to_str().ok_or("无效资源路径")?.into()));
            }
            fs::write(staged, toml::to_string(&manifest)?)?;
        }
        _ => return Err("用法：aeris-theme-build palette | compile TARGET OUT | package TARGET CONFIG MANIFEST STAGED OUT [BITMAPS [PACKER [RAW_BITMAP ...]]]".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hct_roles_cover_vivid_pastel_and_achromatic_seeds() {
        let seeds = [
            "#5EE7FE", "#F5B2D2", "#FFE48A", "#12258C", "#808080", "#000000", "#FFFFFF", "#FF0000",
        ];
        for seed in seeds {
            for tone in [Tone::Dark, Tone::Light] {
                let result = resolve(Settings {
                    colors: BTreeMap::from([("accent".into(), seed.into())]),
                    accent_button_tone: Some(tone),
                    ..Settings::default()
                })
                .unwrap();
                let to_rgb = |hex: &str| Rgb::parse(hex.as_bytes()).unwrap().to_u32();
                let swatches = result.palette.swatches.each_ref().map(|hex| to_rgb(hex));
                assert!(
                    swatches
                        .windows(2)
                        .all(|pair| luminance(pair[0]) < luminance(pair[1])),
                    "{seed}"
                );
                assert!(swatches[0] > 0 && swatches[8] < 0xffffff, "{seed}");
                let (fill, foreground) = match tone {
                    Tone::Dark => (swatches[2], swatches[8]),
                    Tone::Light => (swatches[6], swatches[0]),
                    Tone::Original => unreachable!(),
                };
                assert_eq!(result.button, AccentButton { fill, foreground });
                assert!(contrast(fill, foreground) >= 4.5, "{seed}");
                assert!(contrast(result.text, 0) >= 4.5, "{seed}");
                let original = to_rgb(seed);
                if contrast(original, 0) >= 4.5 && original != 0xffffff {
                    assert_eq!(result.text, original);
                }
                if matches!(seed, "#808080" | "#000000" | "#FFFFFF") {
                    assert!(swatches.iter().all(|rgb| *rgb == (rgb & 255) * 0x010101));
                }
            }
        }
        let stock = resolve(Settings::default()).unwrap();
        assert!(stock.palette.stock_buttons);
        assert_eq!(stock.button.fill, 0x0091ff);
        let explicit_stock = resolve(Settings {
            accent_button_tone: Some(Tone::Original),
            ..Settings::default()
        })
        .unwrap();
        assert_eq!(explicit_stock.button, stock.button);
        assert!(explicit_stock.palette.stock_buttons);
        let original = resolve(
            serde_json::from_str::<Settings>(
                r##"{"accent_button_tone":"default","colors":{"accent":"#5EE7FE"}}"##,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            original.button,
            AccentButton {
                fill: 0x5ee7fe,
                foreground: 0
            }
        );
        assert_eq!(original.palette.default.fill, "#5EE7FE");
        assert_eq!(original.palette.default.foreground, "#000000");
        assert!(!original.palette.stock_buttons);
        let cyan = resolve(Settings {
            colors: BTreeMap::from([("accent".into(), "#5EE7FE".into())]),
            ..Settings::default()
        })
        .unwrap();
        assert_eq!(cyan.palette.swatches[2], "#005B67");
        assert_eq!(cyan.palette.swatches[8], "#EEFCFF");
        assert_eq!(cyan.palette.text, "#5EE7FE");
    }
}
