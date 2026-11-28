use aeris_ui::{
    device::{self, assets, font, page, round_button, text_block},
    header::{HeaderLayout, HeaderProps, HeaderVariant, HEADER_HEIGHT},
};

use super::{
    lv, lvx_image_set_scale, lvx_object_clear_flag, mount_list, mount_surface, page_indicator,
    set_label, title_motion, Callback, Color, DisplayProfile, Font, FooterLayout, HeaderBar,
    HeaderOptions, HeaderStyle, Obj, Rect, Viewport, ABOUT_GLOW, APP_MARK, LARGE_APP_MARK, NULL,
    ROW_GAP, TEXT_ALIGN,
};

const APP_NAME: &str = "Band TOTP";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const BUILD_INFO: &str = "编译信息";
const ONE_LINE: i32 = 104;
const TWO_LINES: i32 = 140;
const MARK_SIZE: i32 = 54;
const LARGE_MARK_SIZE: i32 = 92;
const GLOW_WIDTH: i32 = 128;
const GLOW_HEIGHT: i32 = 96;
const TRANSFORM_ROTATION: u32 = 110;

pub(super) fn mount_about(
    root: Obj,
    viewport: Viewport,
    on_back: Callback,
    on_build_info: Callback,
) -> Option<(Obj, Obj, Obj)> {
    let (surface, area, title) = mount_frame(root, viewport, "关于", on_back, true)?;
    let compact = viewport == DisplayProfile::BAND_11.viewport;
    let credit_height = if compact { 82 } else { ONE_LINE };
    let (content, area, credits_top) = if compact {
        let scroll = mount_list(surface, area, 0, ROW_GAP as u32);
        if scroll.is_null() {
            return None;
        }
        unsafe { super::lvx_object_move_to_index(scroll, 0) };
        let local = Rect::new(0, 0, area.w, area.h);
        let identity_bottom = mount_centered_identity(scroll, local)?;
        (scroll, local, identity_bottom + ROW_GAP)
    } else {
        mount_identity(surface, area)?;
        (surface, area, area.y + 80)
    };
    text(
        content,
        Rect::new(area.x, credits_top, area.w, credit_height),
        "开发者",
        "其核",
    )?;
    text(
        content,
        Rect::new(area.x, credits_top + credit_height, area.w, credit_height),
        "特别感谢",
        "安龙",
    )?;
    let options = page::ButtonOptions {
        style: page::ButtonStyle::Secondary,
        ..Default::default()
    };
    let height = options.style.height_in(viewport);
    let button_top = if compact {
        credits_top + 2 * credit_height + ROW_GAP
    } else {
        area.bottom() - height - 10
    };
    let button = unsafe {
        page::button_with_options(
            content,
            Rect::new(area.x + 4, button_top, area.w - 8, height),
            BUILD_INFO,
            on_build_info,
            0,
            options,
        )
    };
    mount_glow(surface, viewport);
    let scroll = if compact { content } else { NULL };
    (!button.is_null()).then_some((surface, title, scroll))
}

fn mount_identity(parent: Obj, area: Rect) -> Option<()> {
    let icon_x = area.x + 18;
    let icon_y = area.y + 18;
    mount_mark(parent, APP_MARK, icon_x, icon_y)?;
    let text_x = icon_x + MARK_SIZE + 14;
    let width = area.right() - text_x;
    mount_identity_text(
        parent,
        Rect::new(text_x, icon_y - 2, width, 31),
        Rect::new(text_x, icon_y + 31, width, 26),
        1,
    )
}

fn mount_centered_identity(parent: Obj, area: Rect) -> Option<i32> {
    mount_mark(parent, LARGE_APP_MARK, (area.w - LARGE_MARK_SIZE) / 2, 0)?;
    let name = Rect::new(0, 111, area.w, 36);
    let version = Rect::new(0, 151, area.w, 28);
    mount_identity_text(parent, name, version, 2)?;
    Some(version.bottom())
}

fn mount_mark(parent: Obj, asset: &[u8], x: i32, y: i32) -> Option<()> {
    let mark = unsafe { lv::image(parent, asset, x, y) };
    if mark.is_null() {
        return None;
    }
    unsafe { super::lvx_object_clear_flag(mark, lv::CLICKABLE | lv::SCROLLABLE) };
    Some(())
}

fn mount_glow(parent: Obj, viewport: Viewport) {
    let image = unsafe { lv::image(parent, ABOUT_GLOW, 0, 0) };
    if image.is_null() {
        return;
    }
    let bounds = viewport.bounds();
    let height = bounds.h * 46 / 100;
    lv::style(image, lv::TRANSFORM_PIVOT_X, 0);
    lv::style(image, lv::TRANSFORM_PIVOT_Y, 0);
    unsafe {
        lvx_image_set_scale(
            image,
            ((bounds.w + 1) * 256 + GLOW_WIDTH - 1) / GLOW_WIDTH,
            (height * 256 + GLOW_HEIGHT - 1) / GLOW_HEIGHT,
        );
        lvx_object_clear_flag(image, lv::CLICKABLE | lv::SCROLLABLE);
        super::lvx_object_move_to_index(image, 0);
    }
}

fn mount_about_header(parent: Obj, viewport: Viewport, on_back: Callback) -> Option<(Obj, i32)> {
    let bounds = viewport.bounds();
    let safe = viewport.content();
    let time = page::clock_bytes();
    if viewport == DisplayProfile::BAND_11.viewport {
        let height = 86;
        let header = unsafe { font::clip(parent, bounds.w, height, 0) }?;
        let clock = unsafe { font::clip(header, 86, 40, 0) }?;
        unsafe { super::lvx_object_align(clock, 1, (bounds.w - 86) / 2 + 1, 0) };
        for (digit, x, y, angle) in [
            (time[0], 7, 7, -160i32),
            (time[1], 21, 4, -70),
            (time[2], 32, 2, 0),
            (time[3], 43, 4, 70),
            (time[4], 57, 7, 160),
        ] {
            let glyph = unsafe {
                lv::label(
                    clock,
                    &[digit, 0],
                    x,
                    y,
                    22,
                    30,
                    Color::PrimaryText.resolve(),
                    Font::Small24,
                )
            };
            if glyph.is_null() {
                return None;
            }
            lv::text_px(glyph, 22, 30, 1, Font::Small24, 22);
            lv::style(glyph, lv::TRANSFORM_PIVOT_X, 11);
            lv::style(glyph, lv::TRANSFORM_PIVOT_Y, 14);
            lv::style(glyph, TRANSFORM_ROTATION, angle as u32);
        }
        return Some((header, height));
    }
    if viewport == DisplayProfile::REDMI_WATCH.viewport {
        let height = 108;
        let header = unsafe { font::clip(parent, bounds.w, height, 0) }?;
        unsafe {
            round_button::create(
                header,
                Rect::new(20, 20, 76, 76),
                round_button::Icon::Back,
                Default::default(),
                Some(on_back),
                0,
            )?;
            let (clock, _) = font::clock(header, &time, [96, 26, bounds.w - 126, 32], 3);
            return (!clock.is_null()).then_some((header, height));
        }
    }
    let layout = HeaderLayout::measure_in(HeaderProps::new("", "", HeaderVariant::Right), safe.w)?;
    let header = unsafe { font::clip(parent, safe.w, HEADER_HEIGHT, 0) }?;
    let button = layout.left_button?;
    let clock = layout.time;
    unsafe {
        super::lvx_object_align(header, 1, safe.x, safe.y);
        let back = lv::round_button_with_style(
            header,
            button.x,
            button.y,
            assets::ICON_BACK,
            lv::RoundButtonStyle::Neutral,
        )
        .root;
        if back.is_null() {
            return None;
        }
        lv::bind(back, on_back, 0);
        let (clock, _) = font::clock(
            header,
            &time,
            [clock.x + 10, clock.y, clock.w - 20, clock.h],
            3,
        );
        (!clock.is_null()).then_some((header, HEADER_HEIGHT))
    }
}

fn mount_identity_text(parent: Obj, name: Rect, version: Rect, align: u32) -> Option<()> {
    for (value, area, font, size, color) in [
        (APP_NAME, name, Font::Demibold32, 30, Color::PrimaryText),
        (VERSION, version, Font::Small24, 22, Color::SecondaryText),
    ] {
        let label = unsafe {
            lv::label(
                parent,
                b"\0",
                area.x,
                area.y,
                area.w,
                area.h,
                color.resolve(),
                font,
            )
        };
        if label.is_null() {
            return None;
        }
        lv::text_px(label, area.w, area.h, align, font, size);
        lv::style(label, TEXT_ALIGN, align);
        set_label(label, value);
    }
    Some(())
}

pub(super) fn mount_build_info(root: Obj, viewport: Viewport, on_back: Callback) -> Option<Obj> {
    let (surface, area, _) = mount_frame(root, viewport, BUILD_INFO, on_back, false)?;
    let padding = if viewport == DisplayProfile::REDMI_WATCH.viewport {
        FooterLayout::new(viewport).content_inset
    } else {
        ROW_GAP
    };
    let scroll = mount_list(surface, area, ROW_GAP, padding as u32);
    if scroll.is_null() {
        return None;
    }
    unsafe {
        super::lvx_object_move_to_index(scroll, 0);
    }
    let mut top = 0;
    for (title, body, height) in [
        ("应用版本", VERSION, ONE_LINE),
        ("版本代码", env!("BANDTOTP_VERSION_CODE"), ONE_LINE),
        ("构建模式", env!("BANDTOTP_BUILD_PROFILE"), ONE_LINE),
        ("设备机型", device::display_profile().name, TWO_LINES),
        ("Canopus ABI", env!("BANDTOTP_CANOPUS_ABI"), ONE_LINE),
        ("Rust 目标", env!("BANDTOTP_BUILD_TARGET"), TWO_LINES + 36),
    ] {
        text(scroll, Rect::new(0, top, area.w, height), title, body)?;
        top += height;
    }
    Some(surface)
}

fn mount_frame(
    root: Obj,
    viewport: Viewport,
    title: &str,
    on_back: Callback,
    animated_title: bool,
) -> Option<(Obj, Rect, Obj)> {
    let surface = mount_surface(root, viewport)?;
    let band11 = viewport == DisplayProfile::BAND_11.viewport;
    let (header_height, title_layer) = if animated_title {
        let (header, height) = mount_about_header(surface, viewport, on_back)?;
        (
            height,
            title_motion::mount(header, viewport, height, title)?,
        )
    } else {
        let options = HeaderOptions {
            style: HeaderStyle::Navigation,
            on_left: (!band11).then_some(on_back),
            ..Default::default()
        };
        let header =
            unsafe { HeaderBar::new_for_viewport(surface, viewport, title, None, options) }?;
        (header.height(), NULL)
    };
    let safe = viewport.content();
    let top = header_height
        + if viewport == DisplayProfile::BAND_10_PRO.viewport {
            safe.y
        } else {
            0
        };
    let mut bottom = viewport.bounds().h;
    if band11 {
        bottom -= super::band11::list_footer_inset(viewport)? as i32;
    }
    unsafe {
        if band11 || (title == BUILD_INFO && viewport == DisplayProfile::REDMI_WATCH.viewport) {
            page_indicator::footer_background_in(surface, viewport);
        }
        if band11 {
            round_button::create(
                surface,
                Rect::new(0, 4, viewport.bounds().w, viewport.bounds().h - 8),
                round_button::Icon::Back,
                round_button::Options {
                    position: round_button::Position::Bottom,
                    ..Default::default()
                },
                Some(on_back),
                0,
            )?;
        }
    }
    Some((
        surface,
        Rect::new(safe.x, top, safe.w, bottom - top),
        title_layer,
    ))
}

fn text(parent: Obj, area: Rect, title: &str, body: &str) -> Option<Obj> {
    unsafe { text_block::create(parent, area, title, body, Default::default()) }
}
