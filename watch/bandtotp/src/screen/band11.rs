use aeris_ui::device::{anim, font, progress_bar::ProgressBar, round_button, text_block};

use super::{
    assets, brand, lv, lvx_image_set_scale, lvx_label_set_long_mode, lvx_object_align,
    lvx_object_clear_flag, lvx_object_move_to_index, mount_surface, page_indicator, set_label,
    Callback, Color, DetailLabels, DetailProgress, Entry, Font, HeaderBar, HeaderOptions,
    HeaderStyle, Obj, Rect, ScreenActions, Slider, Viewport, DELETE_ICON, HEADER_HEIGHT,
    HEADER_WIDTH, INFO_ICON, LOGO_SIZE, NO_CODE, ROW_GAP, TEXT_ALIGN,
};

const CARD_HEIGHT: i32 = 106;
const CARD_INSET: i32 = 16;
const LOGO_EDGE: i32 = 30;
const EDGE_MARGIN: i32 = 4;
const ACTION_ICON_SIZE: i32 = 40;
const IMAGE_RECOLOR: u32 = 69;
const IMAGE_RECOLOR_OPA: u32 = 70;

fn edge_slot(viewport: Viewport) -> Rect {
    let bounds = viewport.bounds();
    Rect::new(0, EDGE_MARGIN, bounds.w, bounds.h - EDGE_MARGIN * 2)
}

pub(super) fn list_footer_inset(viewport: Viewport) -> Option<u32> {
    let options = round_button::Options {
        position: round_button::Position::Bottom,
        ..Default::default()
    };
    let button = options.bounds(edge_slot(viewport))?;
    Some((viewport.bounds().bottom() - button.y + ROW_GAP) as u32)
}

pub(super) fn mount_home_header(
    parent: Obj,
    viewport: Viewport,
    actions: ScreenActions,
) -> Option<i32> {
    let top = mount_header(parent, viewport, "验证码", None)?;
    unsafe { page_indicator::footer_background_in(parent, viewport) };
    mount_footer_action(
        parent,
        viewport,
        INFO_ICON,
        round_button::Status::Primary,
        actions.on_about,
    )?;
    Some(top)
}

pub(super) fn mount_detail(
    root: Obj,
    viewport: Viewport,
    actions: ScreenActions,
) -> Option<(Obj, DetailLabels)> {
    let parent = mount_surface(root, viewport)?;
    let top = mount_header(parent, viewport, "详情", None)?;
    let safe = viewport.content();
    let area = safe.horizontal_inset(8)?;
    let brand = label(
        parent,
        Rect::new(area.x, top + 14, area.w, 34),
        "",
        Color::PrimaryText,
        Font::Medium24,
        24,
        2,
    )?;
    let account = label(
        parent,
        Rect::new(safe.x, top + 50, safe.w, 58),
        "",
        Color::SecondaryText,
        Font::Small24,
        22,
        2,
    )?;
    let code = label(
        parent,
        Rect::new(area.x, top + 114, area.w, 45),
        NO_CODE,
        Color::PrimaryText,
        Font::Demibold32,
        30,
        2,
    )?;
    let remaining = label(
        parent,
        Rect::new(area.x, top + 188, area.w, 30),
        "",
        Color::SecondaryText,
        Font::Small24,
        22,
        2,
    )?;
    let message = label(
        parent,
        Rect::new(safe.x, top + 229, safe.w, 30),
        "",
        Color::Error,
        Font::Small24,
        22,
        2,
    )?;
    let progress_area = Rect::new(area.x + 12, top + 169, area.w - 24, 6);
    let bar = unsafe {
        ProgressBar::new_with_options(
            parent,
            progress_area,
            Color::PrimaryText.resolve(),
            Color::Accent.resolve(),
            Default::default(),
        )
    }?;
    mount_footer_action(
        parent,
        viewport,
        DELETE_ICON,
        round_button::Status::Neutral,
        actions.on_delete,
    )?;
    Some((
        parent,
        DetailLabels {
            brand,
            account,
            code,
            remaining,
            message,
            progress: DetailProgress::Aeris(bar),
        },
    ))
}

pub(super) fn mount_delete(
    root: Obj,
    viewport: Viewport,
    actions: ScreenActions,
) -> Option<(Obj, Slider)> {
    let parent = mount_surface(root, viewport)?;
    let options = HeaderOptions {
        style: HeaderStyle::Left,
        on_right: Some(actions.on_cancel_delete),
        ..Default::default()
    };
    let header = unsafe { HeaderBar::new_for_viewport(parent, viewport, "", None, options) }?;
    let safe = viewport.content();
    let top = header.height();
    label(
        parent,
        Rect::new(safe.x, top + 12, safe.w, 34),
        "删除验证码？",
        Color::PrimaryText,
        Font::Medium24,
        24,
        2,
    )?;
    for (index, text) in ["仅删除手环副本", "AstroBox 保留", "下次同步可恢复"]
        .into_iter()
        .enumerate()
    {
        label(
            parent,
            Rect::new(safe.x, top + 54 + index as i32 * 28, safe.w, 28),
            text,
            Color::SecondaryText,
            Font::Small24,
            22,
            2,
        )?;
    }
    label(
        parent,
        Rect::new(safe.x, top + 141, safe.w, 30),
        "向上滑动删除",
        Color::Accent,
        Font::Medium24,
        22,
        2,
    )?;
    let track_top = top + 180;
    let slider_bounds = Rect::new(
        safe.x,
        track_top,
        safe.w,
        safe.bottom() - track_top - ROW_GAP,
    );
    let slider = unsafe {
        Slider::create(
            parent,
            slider_bounds,
            assets::STOP_FORE,
            |_, _| core::ptr::null_mut(),
            actions.on_delete_drag,
        )
    }?;
    Some((parent, slider))
}

pub(super) fn mount_about(
    parent: Obj,
    scroll: Obj,
    viewport: Viewport,
    on_back: Callback,
) -> Option<i32> {
    let safe = viewport.content();
    let sections = [
        ("BandTOTP", "本地验证码", 84),
        ("支持格式", "otpauth\nGoogle / Aegis\n2FAS", 147),
        ("本地保存", "密钥以明文\n保存在设备上\n不加密", 147),
        ("删除范围", "仅删手环副本\nAstroBox 保留", 119),
    ];
    let mut top = 0;
    for (title, body, height) in sections {
        unsafe {
            text_block::create(
                scroll,
                Rect::new(0, top, safe.w, height),
                title,
                body,
                Default::default(),
            )
        }?;
        top += height;
    }
    let header_bottom = mount_header(parent, viewport, "关于", Some(on_back))?;
    unsafe { page_indicator::footer_background_in(parent, viewport) };
    Some(header_bottom)
}

pub(super) fn mount_row(
    parent: Obj,
    width: i32,
    index: usize,
    entry: &Entry,
) -> Option<(Obj, Obj)> {
    let top = index as i32 * (CARD_HEIGHT + ROW_GAP);
    let card = unsafe { lv::card_in(parent, Rect::new(4, top, width, CARD_HEIGHT)) };
    if card.is_null() {
        return None;
    }
    let company = brand::lookup(entry.issuer.as_str());
    let issuer = super::display_issuer(entry, company.mark);
    let logo_inset = (LOGO_SIZE - LOGO_EDGE) / 2;
    let logo = company
        .logo_path
        .map_or(core::ptr::null_mut(), |path| unsafe {
            lv::image(card, path, CARD_INSET - logo_inset, 14 - logo_inset)
        });
    if logo.is_null() {
        let initial = issuer
            .chars()
            .next()
            .map_or(company.mark, |letter| &issuer[..letter.len_utf8()]);
        label(
            card,
            Rect::new(CARD_INSET, 17, LOGO_EDGE, 27),
            initial,
            Color::SecondaryText,
            Font::Medium24,
            22,
            2,
        )?;
    } else {
        let scale = (LOGO_EDGE * 256 + LOGO_SIZE / 2) / LOGO_SIZE;
        unsafe {
            lvx_image_set_scale(logo, scale, scale);
            lvx_object_clear_flag(logo, lv::CLICKABLE | lv::SCROLLABLE);
        }
    }
    let issuer_x = CARD_INSET + LOGO_EDGE + 8;
    label(
        card,
        Rect::new(issuer_x, 15, width - issuer_x - CARD_INSET, 28),
        issuer,
        Color::SecondaryText,
        Font::Small24,
        22,
        1,
    )?;
    let code = label(
        card,
        Rect::new(CARD_INSET, 54, width - 2 * CARD_INSET, 38),
        NO_CODE,
        Color::PrimaryText,
        Font::Medium28,
        28,
        1,
    )?;
    Some((card, code))
}

fn mount_header(
    parent: Obj,
    viewport: Viewport,
    title: &str,
    on_back: Option<Callback>,
) -> Option<i32> {
    let header_y = if let Some(on_back) = on_back {
        let back_options = round_button::Options {
            position: round_button::Position::Top,
            ..Default::default()
        };
        let slot = edge_slot(viewport);
        let bottom = back_options.bounds(slot)?.bottom();
        let cap = unsafe { lv::background(parent, slot.w, bottom, Color::Background.resolve(), 0) };
        if cap.is_null() {
            return None;
        }
        unsafe {
            lvx_object_clear_flag(cap, lv::CLICKABLE | lv::SCROLLABLE);
            round_button::create(
                parent,
                slot,
                round_button::Icon::Back,
                back_options,
                Some(on_back),
                0,
            )?;
        }
        bottom
    } else {
        0
    };
    let options = HeaderOptions {
        style: HeaderStyle::Navigation,
        ..Default::default()
    };
    let header = unsafe { HeaderBar::new_for_viewport(parent, viewport, title, None, options) }?;
    let shade = unsafe { lv::image(header.root(), assets::HEADER_BACKGROUND, 0, 0) };
    if shade.is_null() {
        return None;
    }
    lv::style(shade, IMAGE_RECOLOR, Color::Background.resolve());
    lv::style(shade, IMAGE_RECOLOR_OPA, 255);
    lv::style(shade, lv::TRANSFORM_PIVOT_X, 0);
    lv::style(shade, lv::TRANSFORM_PIVOT_Y, 0);
    let source_width = HEADER_WIDTH / 2;
    let scale_x = (viewport.bounds().w * 256 + source_width - 1) / source_width;
    let scale_y = (header.height() * 256 + HEADER_HEIGHT - 1) / HEADER_HEIGHT;
    unsafe {
        lvx_image_set_scale(shade, scale_x, scale_y);
        lvx_object_clear_flag(shade, lv::CLICKABLE | lv::SCROLLABLE);
        lvx_object_move_to_index(shade, 0);
        lvx_object_align(header.root(), 1, 0, header_y);
    }
    Some(header_y + header.height())
}

fn mount_footer_action(
    parent: Obj,
    viewport: Viewport,
    icon: &[u8],
    status: round_button::Status,
    on_action: Callback,
) -> Option<()> {
    use aeris_ui::theme::ButtonTheme;
    use round_button::Status::{Neutral, Primary};

    let options = round_button::Options {
        position: round_button::Position::Bottom,
        status,
        ..Default::default()
    };
    let bounds = options.bounds(edge_slot(viewport))?;
    let face: &[u8] = match (options.theme, options.status) {
        (ButtonTheme::Glass, Primary) => b"round-bottom-glass-accent-v2.bin\0",
        (ButtonTheme::Glass, Neutral) => b"round-bottom-glass-neutral-v2.bin\0",
        (ButtonTheme::Normal, Primary) => b"round-bottom-normal-accent-v2.bin\0",
        (ButtonTheme::Normal, Neutral) => b"round-bottom-normal-neutral-v2.bin\0",
    };
    let button = unsafe { font::clip(parent, bounds.w, bounds.h, 0) }?;
    unsafe {
        lvx_object_align(button, 1, bounds.x, bounds.y);
        let skin = lv::image(button, face, 0, 0);
        let glyph = lv::image(
            button,
            icon,
            (bounds.w - ACTION_ICON_SIZE) / 2,
            (bounds.h - ACTION_ICON_SIZE) / 2,
        );
        if skin.is_null() || glyph.is_null() {
            return None;
        }
        for child in [skin, glyph] {
            lvx_object_clear_flag(child, lv::CLICKABLE | lv::SCROLLABLE);
        }
        anim::attach(button, bounds.w / 2, bounds.h / 2, anim::Feedback::Scale);
    }
    lv::bind(button, on_action, 0);
    Some(())
}

fn label(
    parent: Obj,
    area: Rect,
    text: &str,
    color: Color,
    font: Font,
    size: i32,
    align: u32,
) -> Option<Obj> {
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
    unsafe { lvx_label_set_long_mode(label, 1) };
    set_label(label, text);
    Some(label)
}
