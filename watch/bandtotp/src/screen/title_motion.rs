use aeris_ui::{
    device,
    header::{HeaderLayout, HeaderProps, HeaderVariant},
    Apx, TextSize,
};
use core::ptr::addr_of_mut;

#[cfg(target_arch = "wasm32")]
use aeris_ui::devbox::bindings::{
    gallery_prefers_reduced_motion, lvx_timer_create, lvx_timer_delete,
};
#[cfg(not(target_arch = "wasm32"))]
use canopus_target_private::{lvx_timer_create, lvx_timer_delete};

use super::{lv, set_label, Color, DisplayProfile, Font, Obj, Rect, Viewport, NULL, TEXT_ALIGN};

const DURATION_MS: u32 = 200;
const FRAME_MS: u32 = 16;
const TRAVEL: i32 = 10;

pub(super) fn mount(parent: Obj, viewport: Viewport, height: i32, text: &str) -> Option<Obj> {
    let safe = viewport.content();
    let bounds = viewport.bounds();
    let (area, align, size) = if viewport == DisplayProfile::BAND_11.viewport {
        (
            Rect::new(safe.x, 34, safe.w, viewport.apx(Apx::from_halves(11))),
            2,
            Apx::from_halves(9),
        )
    } else if viewport == DisplayProfile::REDMI_WATCH.viewport {
        (Rect::new(96, 58, bounds.w - 126, 32), 3, Apx::new(4))
    } else {
        let layout =
            HeaderLayout::measure_in(HeaderProps::new("", text, HeaderVariant::Right), safe.w)?;
        (layout.title?.horizontal_inset(10)?, 3, TextSize::Body.apx())
    };
    let layer = unsafe { device::font::clip(parent, bounds.w, height, 0) }?;
    let label = unsafe {
        lv::label(
            layer,
            b"\0",
            area.x,
            area.y,
            area.w,
            area.h,
            Color::Accent.resolve(),
            Font::Small24,
        )
    };
    if label.is_null() {
        return None;
    }
    lv::text_apx_in(label, viewport, area.w, area.h, align, Font::Small24, size);
    lv::style(label, TEXT_ALIGN, align);
    set_label(label, text);
    Some(layer)
}

struct Motion {
    layer: Obj,
    timer: Obj,
    started_at: u32,
}

static mut MOTION: Option<Motion> = None;

fn reduced_motion() -> bool {
    #[cfg(target_arch = "wasm32")]
    return unsafe { gallery_prefers_reduced_motion() };
    #[cfg(not(target_arch = "wasm32"))]
    false
}

pub(super) fn enter(layer: Obj) {
    finish();
    if layer.is_null() || reduced_motion() {
        return;
    }
    let timer = unsafe { lvx_timer_create(tick, FRAME_MS, NULL) };
    if !timer.is_null() {
        let started_at = device::anim::now_ms();
        lv::style(layer, lv::TRANSLATE_Y, TRAVEL as u32);
        unsafe {
            *addr_of_mut!(MOTION) = Some(Motion {
                layer,
                timer,
                started_at,
            })
        };
    }
}

pub(super) fn finish() {
    if let Some(motion) = unsafe { (&mut *addr_of_mut!(MOTION)).take() } {
        unsafe { lvx_timer_delete(motion.timer) };
        lv::style(motion.layer, lv::TRANSLATE_Y, 0);
    }
}

extern "C" fn tick(_timer: Obj) {
    let Some(motion) = (unsafe { (&*addr_of_mut!(MOTION)).as_ref() }) else {
        return;
    };
    let elapsed = device::anim::now_ms().wrapping_sub(motion.started_at);
    if elapsed >= DURATION_MS {
        finish();
    } else {
        let remaining = (DURATION_MS - elapsed) as i32;
        let duration = DURATION_MS as i32;
        let offset = TRAVEL * remaining * remaining / (duration * duration);
        lv::style(motion.layer, lv::TRANSLATE_Y, offset as u32);
    }
}
