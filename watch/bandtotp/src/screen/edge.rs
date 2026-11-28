use super::{
    assets, device, lv, lvx_image_set_scale, lvx_object_align, lvx_object_clear_flag,
    lvx_object_set_size, lvx_set_hidden, Color, DisplayProfile, Obj, Rect, Viewport, HEADER_WIDTH,
    STEPS,
};
use aeris_ui::page_indicator::INDICATOR_HEIGHT;

const BOTTOM_GAP: i32 = 6;
const SHADE_HEIGHT: i32 = 40;
const SHADE_OPACITY: u32 = 160;
const IMAGE_RECOLOR: u32 = 69;
const IMAGE_RECOLOR_OPA: u32 = 70;
const BAND_10_PRO_SIZE: (i32, i32) = bitmap_size(include_bytes!("../../assets/edge-10pro.bin"));
const BAND_11_SIZE: (i32, i32) = bitmap_size(include_bytes!("../../assets/edge-11.bin"));
const REDMI_WATCH_SIZE: (i32, i32) = bitmap_size(include_bytes!("../../assets/edge-rw6.bin"));

const fn bitmap_size(header: &[u8]) -> (i32, i32) {
    (
        u16::from_le_bytes([header[4], header[5]]) as i32,
        u16::from_le_bytes([header[6], header[7]]) as i32,
    )
}

#[derive(Clone, Copy)]
struct Art {
    path: &'static [u8],
    area: Rect,
}

impl Art {
    fn for_viewport(viewport: Viewport) -> Self {
        let (path, (width, height)): (&[u8], _) = if viewport == DisplayProfile::BAND_11.viewport {
            (b"edge-11.bin\0", BAND_11_SIZE)
        } else if viewport == DisplayProfile::REDMI_WATCH.viewport {
            (b"edge-rw6.bin\0", REDMI_WATCH_SIZE)
        } else {
            (b"edge-10pro.bin\0", BAND_10_PRO_SIZE)
        };
        let screen = viewport.bounds();
        Self {
            path,
            area: Rect::new(
                screen.center_x() - width / 2,
                screen.bottom() - BOTTOM_GAP - height,
                width,
                height,
            ),
        }
    }
}

pub(super) struct Progress {
    clip: Obj,
    area: Rect,
    shown: i32,
}

impl Progress {
    pub fn mount(parent: Obj, viewport: Viewport) -> Option<Self> {
        mount_shade(parent, viewport);
        let art = Art::for_viewport(viewport);
        let area = art.area;
        unsafe {
            let root = device::font::clip(parent, area.w, area.h, 0)?;
            lvx_object_align(root, 1, area.x, area.y);
            let clip = device::font::clip(root, area.w, area.h, 0)?;
            let track = lv::image(root, art.path, 0, 0);
            let fill = lv::image(clip, art.path, 0, 0);
            if track.is_null() || fill.is_null() {
                return None;
            }
            super::lvx_object_move_to_index(track, 0);
            for image in [track, fill] {
                lvx_object_clear_flag(image, lv::CLICKABLE | lv::SCROLLABLE);
            }
            lv::style(track, lv::OPA, 52);
            lvx_set_hidden(clip, 1);
            Some(Self {
                clip,
                area,
                shown: 0,
            })
        }
    }

    pub fn set(&mut self, steps: u32) {
        let width = self.area.w * steps.min(STEPS) as i32 / STEPS as i32;
        if width != self.shown {
            unsafe {
                if width > 0 {
                    lvx_object_set_size(self.clip, width, self.area.h);
                }
                if width == 0 || self.shown == 0 {
                    lvx_set_hidden(self.clip, u32::from(width == 0));
                }
            }
            self.shown = width;
        }
    }
}

fn mount_shade(parent: Obj, viewport: Viewport) {
    let bounds = viewport.bounds();
    unsafe {
        let shade = lv::image(
            parent,
            assets::FOOTER_BACKGROUND,
            0,
            bounds.bottom() - SHADE_HEIGHT,
        );
        if shade.is_null() {
            return;
        }
        lvx_object_clear_flag(shade, lv::CLICKABLE | lv::SCROLLABLE);
        lv::style(shade, IMAGE_RECOLOR, Color::Background.resolve());
        lv::style(shade, IMAGE_RECOLOR_OPA, 255);
        lv::style(shade, lv::OPA, SHADE_OPACITY);
        lv::style(shade, lv::TRANSFORM_PIVOT_X, 0);
        lv::style(shade, lv::TRANSFORM_PIVOT_Y, 0);
        lvx_image_set_scale(
            shade,
            (bounds.w * 256 + HEADER_WIDTH - 1) / HEADER_WIDTH,
            (SHADE_HEIGHT * 256 + INDICATOR_HEIGHT - 1) / INDICATOR_HEIGHT,
        );
    }
}
