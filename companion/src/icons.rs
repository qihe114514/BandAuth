use std::{collections::BTreeMap, sync::Arc};

use bandtotp_core::icons::{PIXELS, SIDE};
use base64::Engine;

pub(crate) type CustomIcons = BTreeMap<String, Arc<[u8]>>;

fn cache_path(root: &std::path::Path, device: &str, issuer: &str) -> std::path::PathBuf {
    let hash = bandtotp_core::icons::path(&format!("{}:{device}{issuer}", device.len()));
    root.join(format!("{}.png", std::str::from_utf8(&hash[..38]).unwrap()))
}

pub(crate) fn load_cached(root: &std::path::Path, device: &str, issuer: &str) -> Option<Arc<[u8]>> {
    let path = cache_path(root, device, issuer);
    if path.metadata().ok()?.len() > 64 * 1024 {
        return None;
    }
    let png = std::fs::read(path).ok()?;
    pixels(&png)?;
    Some(png.into())
}

pub(crate) fn save_cached(
    root: &std::path::Path,
    device: &str,
    issuer: &str,
    png: &[u8],
) -> std::io::Result<()> {
    std::fs::create_dir_all(root)?;
    let path = cache_path(root, device, issuer);
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, png)?;
    std::fs::rename(temp, path)
}

pub(crate) const CACHE: &str = "custom-icons";

#[test]
fn cache_survives_reload_and_isolates_devices() {
    let root = std::env::temp_dir().join(format!("bandauth-icons-{}", std::process::id()));
    let png = import_png(include_bytes!("../rainyun.png")).unwrap();
    save_cached(&root, "band1", "../service", &png).unwrap();
    assert_eq!(load_cached(&root, "band1", "../service").unwrap(), png);
    assert!(load_cached(&root, "band2", "../service").is_none());
    assert!(load_cached(&root, "band1", "other").is_none());
    let path = cache_path(&root, "band1", "../service");
    std::fs::write(&path, b"broken").unwrap();
    assert!(load_cached(&root, "band1", "../service").is_none());
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(root).unwrap();
}

pub(crate) fn resolve<'a>(custom: &'a CustomIcons, issuer: &str) -> Option<&'a [u8]> {
    icon(issuer).or_else(|| custom.get(issuer).map(AsRef::as_ref))
}

#[path = "../../watch/bandtotp/src/brand.rs"]
pub(crate) mod brand;

pub(crate) fn icon(issuer: &str) -> Option<&'static [u8]> {
    let alias = brand::lookup(issuer)
        .logo_path
        .and_then(|path| std::str::from_utf8(path).ok())
        .and_then(|path| path.strip_suffix(".bin\0"));
    if alias == Some("rainyun") {
        return Some(include_bytes!("../rainyun.png"));
    }
    let direct = brand::issuer_host(issuer.trim())
        .and_then(|host| {
            let mut labels = host.split('.');
            let first = labels.next()?;
            if first.eq_ignore_ascii_case("www") {
                labels.next()
            } else {
                Some(first)
            }
        })
        .unwrap_or(issuer);
    let normalized: String = direct
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|letter| letter.to_ascii_lowercase())
        .collect();
    let alias = match alias {
        Some("firefox-browser") => Some("firefox"),
        Some("digital-ocean") => Some("digitalocean"),
        Some("stack-overflow") => Some("stackoverflow"),
        Some("wikipedia-w") => Some("wikipedia"),
        Some("x-twitter") => Some("twitter"),
        other => other,
    };
    let mut data = &include_bytes!("../stratum-icons.bin")[4..];
    let mut direct_match = None;
    while let [name_len, low, high, rest @ ..] = data {
        let (name, rest) = rest.split_at(usize::from(*name_len));
        let (png, rest) = rest.split_at(usize::from(u16::from_le_bytes([*low, *high])));
        if alias.is_some_and(|alias| alias.as_bytes() == name) {
            return Some(png);
        }
        if name
            .iter()
            .copied()
            .filter(u8::is_ascii_alphanumeric)
            .eq(normalized.bytes())
        {
            direct_match = Some(png);
        }
        data = rest;
    }
    direct_match
}

pub(crate) fn data_url(png: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    )
}

pub(crate) fn import_png(input: &[u8]) -> Result<Arc<[u8]>, &'static str> {
    if input.len() > 4 * 1024 * 1024 {
        return Err("图标文件超过 4 MiB。");
    }
    let invalid = "无法读取 PNG 图标，请选择有效的静态 PNG 文件。";
    let mut decoder = png::Decoder::new(std::io::Cursor::new(input));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let header = decoder.read_header_info().map_err(|_| invalid)?;
    if header.width > 2048 || header.height > 2048 {
        return Err("PNG 图标宽高均须在 2048 像素以内。");
    }
    let mut reader = decoder.read_info().map_err(|_| invalid)?;
    if reader.info().animation_control.is_some() {
        return Err(invalid);
    }
    let mut source = vec![0; reader.output_buffer_size().ok_or(invalid)?];
    let info = reader.next_frame(&mut source).map_err(|_| invalid)?;
    reader.finish().map_err(|_| invalid)?;

    let (width, height) = (info.width as usize, info.height as usize);
    let longest = width.max(height);
    let scaled_width = (SIDE * width / longest).max(1);
    let scaled_height = (SIDE * height / longest).max(1);
    let left = (SIDE - scaled_width) / 2;
    let top = (SIDE - scaled_height) / 2;
    let channels = info.color_type.samples();
    let mut rgba = vec![0; PIXELS];
    for y in 0..scaled_height {
        for x in 0..scaled_width {
            let source_x = (2 * x + 1) * width / (2 * scaled_width);
            let source_y = (2 * y + 1) * height / (2 * scaled_height);
            let offset = source_y * info.line_size + source_x * channels;
            let pixel = match &source[offset..offset + channels] {
                [gray] => [*gray, *gray, *gray, 255],
                [gray, alpha] => [*gray, *gray, *gray, *alpha],
                [r, g, b] => [*r, *g, *b, 255],
                [r, g, b, a] => [*r, *g, *b, *a],
                _ => return Err(invalid),
            };
            let output = ((top + y) * SIDE + left + x) * 4;
            rgba[output..output + 4].copy_from_slice(&pixel);
        }
    }
    let mut output = Vec::new();
    let mut encoder = png::Encoder::new(&mut output, SIDE as u32, SIDE as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder
        .write_header()
        .and_then(|mut writer| {
            writer.write_image_data(&rgba)?;
            writer.finish()
        })
        .map_err(|_| "无法转换图标。")?;
    Ok(output.into())
}

pub(crate) fn pixels(png: &[u8]) -> Option<Vec<u8>> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .ok()?;
    let mut pixels = vec![0; PIXELS];
    let info = reader.next_frame(&mut pixels).ok()?;
    if (info.width, info.height, info.color_type, info.bit_depth)
        != (
            SIDE as u32,
            SIDE as u32,
            png::ColorType::Rgba,
            png::BitDepth::Eight,
        )
    {
        return None;
    }
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Some(pixels)
}
