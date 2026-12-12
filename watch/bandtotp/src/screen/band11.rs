use aeris_ui::device::{anim, font, progress_ring::Ring, round_button};

use super::{
    assets, lv, lvx_image_set_scale, lvx_label_set_long_mode, lvx_object_align,
    lvx_object_clear_flag, lvx_object_delete, lvx_object_move_to_index, mount_detail_ring,
    mount_surface, set_label,
    Callback, Color, DetailLabels, Font, HeaderBar, HeaderOptions, HeaderStyle, Obj, Rect,
    ScreenActions, Slider, Viewport, DELETE_ICON, DETAIL_RING_SIZE, HEADER_HEIGHT, HEADER_WIDTH,
    INFO_ICON, NO_CODE, ROW_GAP, TEXT_ALIGN,
};

const EDGE_MARGIN: i32 = 4;
const ACTION_ICON_SIZE: i32 = 40;
const CODE_RING_SIZE: i32 = DETAIL_RING_SIZE / 2;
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

pub(super) fn mount_home_header(parent: Obj, viewport: Viewport) -> Option<i32> {
    mount_header(parent, viewport, "验证码")
}

pub(super) fn mount_list_about(
    parent: Obj,
    width: i32,
    top: i32,
    on_about: Callback,
) -> Option<()> {
    let slot = Rect::new(0, top, width, 78);
    mount_footer_action(
        parent,
        slot,
        INFO_ICON,
        round_button::Status::Primary,
        on_about,
    )
}

pub(super) fn mount_detail(
    root: Obj,
    viewport: Viewport,
    actions: ScreenActions,
) -> Option<(Obj, DetailLabels, Ring)> {
    let parent = mount_surface(root, viewport)?;
    lv::style(parent, lv::BG_OPA, 0);
    let top = mount_header(parent, viewport, "详情")?;
    let bounds = viewport.bounds();
    let ring_x = bounds.center_x() - CODE_RING_SIZE / 2;
    let ring_y = top + 78;
    let safe = viewport.content();
    let brand = label(
        parent,
        Rect::new(safe.x, top + 6, safe.w, 32),
        "",
        Color::Accent,
        Font::Medium24,
        24,
        2,
    )?;
    let account = label(
        parent,
        Rect::new(safe.x, top + 38, safe.w, 28),
        "",
        Color::SecondaryText,
        Font::Small24,
        22,
        2,
    )?;
    let ring_layer = unsafe { font::clip(parent, DETAIL_RING_SIZE, DETAIL_RING_SIZE, 0) }?;
    unsafe {
        lvx_object_align(ring_layer, 1, ring_x, ring_y);
        lvx_object_clear_flag(ring_layer, lv::CLICKABLE | lv::SCROLLABLE);
    }
    lv::style(ring_layer, lv::TRANSFORM_PIVOT_X, 0);
    lv::style(ring_layer, lv::TRANSFORM_PIVOT_Y, 0);
    lv::style(ring_layer, lv::TRANSFORM_SCALE_X, 128);
    lv::style(ring_layer, lv::TRANSFORM_SCALE_Y, 128);
    let ring = mount_detail_ring(ring_layer, 0, 0)?;
    let code = label(
        parent,
        Rect::new(
            ring_x + 8,
            ring_y + (CODE_RING_SIZE - 40) / 2,
            CODE_RING_SIZE - 16,
            40,
        ),
        NO_CODE,
        Color::PrimaryText,
        Font::Demibold32,
        28,
        2,
    )?;
    mount_footer_action(
        parent,
        edge_slot(viewport),
        DELETE_ICON,
        round_button::Status::Neutral,
        actions.on_delete,
    )?;
    let message = label(
        parent,
        Rect::new(safe.x, ring_y + CODE_RING_SIZE + 8, safe.w, 34),
        "",
        Color::Error,
        Font::Small24,
        22,
        2,
    )?;
    Some((
        parent,
        DetailLabels {
            brand,
            account,
            code,
            message,
        },
        ring,
    ))
}

pub(super) fn mount_delete(
    root: Obj,
    viewport: Viewport,
    actions: ScreenActions,
) -> Option<(Obj, Slider)> {
    let parent = mount_surface(root, viewport)?;
    lv::style(parent, lv::BG_OPA, 0);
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

fn mount_header(parent: Obj, viewport: Viewport, title: &str) -> Option<i32> {
    let options = HeaderOptions {
        style: HeaderStyle::Navigation,
        ..Default::default()
    };
    let header = unsafe { HeaderBar::new_for_viewport(parent, viewport, title, None, options) }?;
    let shade = unsafe { lv::image(header.root(), assets::HEADER_BACKGROUND, 0, 0) };
    if shade.is_null() {
        return Some(header.height());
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
    }
    Some(header.height())
}

fn mount_footer_action(
    parent: Obj,
    slot: Rect,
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
    let bounds = options.bounds(slot)?;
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
            lvx_object_delete(button);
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
