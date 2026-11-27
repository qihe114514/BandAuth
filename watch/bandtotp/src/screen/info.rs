use aeris_ui::device::{self, page, round_button, text_block};

use super::{
    lv, mount_list, mount_surface, page_indicator, set_label, title_motion, Callback, Color,
    DisplayProfile, Font, FooterLayout, HeaderBar, HeaderOptions, HeaderStyle, Obj, Rect, Viewport,
    APP_MARK, HEADER_HEIGHT, NULL, ROW_GAP, TEXT_ALIGN,
};

const APP_NAME: &str = "Band TOTP";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const BUILD_INFO: &str = "编译信息";
const ONE_LINE: i32 = 104;
const TWO_LINES: i32 = 140;
const MARK_SIZE: i32 = 54;

pub(super) fn mount_about(
    root: Obj,
    viewport: Viewport,
    on_back: Callback,
    on_build_info: Callback,
    shared_header: bool,
) -> Option<(Obj, Obj)> {
    let (surface, area, title) = if shared_header {
        let safe = viewport.content();
        let top = safe.y + HEADER_HEIGHT;
        (
            mount_surface(root, viewport)?,
            Rect::new(safe.x, top, safe.w, viewport.bounds().h - top),
            NULL,
        )
    } else {
        mount_frame(root, viewport, "关于", on_back, true)?
    };
    let compact = viewport == DisplayProfile::BAND_11.viewport;
    let credit_height = if compact { 82 } else { ONE_LINE };
    mount_identity(surface, area, compact)?;
    let credits_top = area.y + 80;
    text(
        surface,
        Rect::new(area.x, credits_top, area.w, credit_height),
        "开发者",
        "其核",
    )?;
    text(
        surface,
        Rect::new(area.x, credits_top + credit_height, area.w, credit_height),
        "特别感谢",
        "安龙",
    )?;
    let options = page::ButtonOptions {
        style: page::ButtonStyle::Secondary,
        ..Default::default()
    };
    let height = options.style.height_in(viewport);
    let button = unsafe {
        page::button_with_options(
            surface,
            Rect::new(area.x + 4, area.bottom() - height - 10, area.w - 8, height),
            BUILD_INFO,
            on_build_info,
            0,
            options,
        )
    };
    (!button.is_null()).then_some((surface, title))
}

fn mount_identity(parent: Obj, area: Rect, compact: bool) -> Option<()> {
    let icon_x = area.x + if compact { 8 } else { 18 };
    let icon_y = area.y + 18;
    let mark = unsafe { lv::image(parent, APP_MARK, icon_x, icon_y) };
    if mark.is_null() {
        return None;
    }
    unsafe { super::lvx_object_clear_flag(mark, lv::CLICKABLE | lv::SCROLLABLE) };
    let text_x = icon_x + MARK_SIZE + if compact { 4 } else { 14 };
    let width = area.right() - text_x;
    for (value, y, line, font, size, color) in [
        (
            APP_NAME,
            icon_y - 2,
            31,
            if compact {
                Font::Medium24
            } else {
                Font::Demibold32
            },
            if compact { 22 } else { 30 },
            Color::PrimaryText,
        ),
        (
            VERSION,
            icon_y + 31,
            26,
            Font::Small24,
            22,
            Color::SecondaryText,
        ),
    ] {
        let label =
            unsafe { lv::label(parent, b"\0", text_x, y, width, line, color.resolve(), font) };
        if label.is_null() {
            return None;
        }
        lv::text_px(label, width, line, 1, font, size);
        lv::style(label, TEXT_ALIGN, 1);
        set_label(label, value);
    }
    Some(())
}

pub(super) fn mount_build_info(root: Obj, viewport: Viewport, on_back: Callback) -> Option<Obj> {
    let (surface, area, _) = mount_frame(root, viewport, BUILD_INFO, on_back, false)?;
    let band11 = viewport == DisplayProfile::BAND_11.viewport;
    let padding = if band11 {
        ROW_GAP
    } else {
        FooterLayout::new(viewport).content_inset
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
    let options = HeaderOptions {
        style: HeaderStyle::Navigation,
        on_left: (!band11).then_some(on_back),
        ..Default::default()
    };
    let stock_title = if animated_title { "" } else { title };
    let header =
        unsafe { HeaderBar::new_for_viewport(surface, viewport, stock_title, None, options) }?;
    let title_layer = if animated_title {
        title_motion::mount(header.root(), viewport, header.height(), title)?
    } else {
        NULL
    };
    let safe = viewport.content();
    let top = header.height()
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
        if title == BUILD_INFO || band11 {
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
