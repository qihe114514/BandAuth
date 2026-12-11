use aeris_ui::{
    card::REDMI_CARD_MIN_HEIGHT,
    device::{
        self, assets,
        confirm_slider::Slider,
        dialog,
        header::{self, HeaderBar, HeaderOptions, HeaderStyle},
        lv::{self, Font, Obj},
        page, page_indicator,
        progress_ring::Ring,
    },
    geometry::{DisplayProfile, Rect, Viewport},
    header::{HEADER_HEIGHT, HEADER_WIDTH},
    page_indicator::FooterLayout,
    progress_ring::STEPS,
    theme::Color,
};
use bandtotp_core::{Algorithm, Entry, Vault, MAX_ENTRIES};

mod band11;
mod edge;
mod info;

#[cfg(target_arch = "wasm32")]
use aeris_ui::devbox::bindings::{
    lvx_image_set_scale, lvx_label_set_long_mode, lvx_label_set_text, lvx_object_align,
    lvx_object_clear_flag, lvx_object_delete, lvx_object_move_to_index, lvx_object_scroll_to_y,
    lvx_object_set_size, lvx_set_hidden,
};
#[cfg(not(target_arch = "wasm32"))]
use canopus_target_private::{
    lvx_image_set_scale, lvx_label_set_long_mode, lvx_label_set_text, lvx_object_align,
    lvx_object_clear_flag, lvx_object_delete, lvx_object_move_to_index, lvx_object_scroll_to_y,
    lvx_object_set_size, lvx_set_hidden,
};

use crate::brand;

const ROW_HEIGHT: i32 = 106;
const COMPACT_ROW_HEIGHT: i32 = 104;
const ROW_GAP: i32 = 8;
const ROW_INSET: i32 = 16;
const COMPACT_ICON_SIZE: i32 = 40;
const COMPACT_ROW_INSET: i32 = 12;
const DETAIL_RING_SIZE: i32 = 324;
const PRO_CODE_WIDTH: i32 = 272;
const PRO_CODE_HEIGHT: i32 = 58;
const PRO_CODE_SIZE: i32 = 49;
const ROW_CODE_END_INSET: i32 = 10;
const ROW_BACKGROUND: u32 = 0x242424;
const ROW_TITLE: u32 = 0xB8B8B8;
const ROW_CODE: u32 = 0xFFFFFF;
const LIST_BOTTOM_PADDING: u32 = 18;
const LOGO_SIZE: i32 = 52;
const REDMI_HEADER_HEIGHT: i32 = 108;
const REDMI_TITLE_Y: i32 = 64;
const PAD_TOP: u32 = 16;
const PAD_BOTTOM: u32 = 17;
const BG_COLOR: u32 = 28;
const TEXT_ALIGN: u32 = 94;
const NO_CODE: &str = "—";
const NULL: Obj = core::ptr::null_mut();
type Callback = extern "C" fn(Obj);

pub(crate) const INFO_ICON: &[u8] = b"info.bin\0";
pub(crate) const DELETE_ICON: &[u8] = b"trash-2.bin\0";
pub(crate) const APP_MARK: &[u8] = b"bandtotp-mark.bin\0";
pub(crate) const LARGE_APP_MARK: &[u8] = b"bandtotp-mark-large.bin\0";
pub(crate) const ABOUT_GLOW: &[u8] = b"about-glow.bin\0";

#[derive(Clone, Copy)]
pub struct ScreenActions {
    pub on_back: Callback,
    pub on_select: Callback,
    pub on_about: Callback,
    pub on_build_info: Callback,
    pub on_delete: Callback,
    pub on_delete_drag: Callback,
    pub on_cancel_delete: Callback,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    List,
    Detail,
    About,
    BuildInfo,
}

#[derive(Clone, Copy)]
struct RowCode {
    label: Obj,
    counter: Option<u64>,
}

impl RowCode {
    const EMPTY: Self = Self {
        label: NULL,
        counter: None,
    };

    fn update(&mut self, entry: &Entry, now: Option<u64>) {
        let counter = now.map(|second| second / u64::from(entry.period.max(1)));
        if counter == self.counter || self.label.is_null() {
            return;
        }
        let code = now.and_then(|second| entry.code(second).ok());
        set_label(
            self.label,
            code.as_ref().map_or(NO_CODE, |code| code.as_str()),
        );
        self.counter = counter;
    }
}

pub struct Screen {
    root: Obj,
    main: Obj,
    home: Obj,
    list: Obj,
    overlay: dialog::Layers,
    detail: Option<(Obj, DetailLabels, Ring)>,
    delete: Option<(Obj, Slider)>,
    about: Obj,
    shared_header: Option<(Obj, Obj)>,
    about_scroll: Obj,
    about_button_ready: bool,
    build_info: Obj,
    delete_open: bool,
    list_area: Rect,
    list_inset: i32,
    list_bottom_padding: u32,
    row_height: i32,
    band11: bool,
    row_codes: [RowCode; MAX_ENTRIES],
    notice: Obj,
    pro_code_size: Option<i32>,
    delete_failed: bool,
    progress: Option<edge::Progress>,
    revision: u32,
    detail_index: Option<usize>,
    view: View,
    actions: ScreenActions,
    detail_second: Option<u64>,
}

struct DetailLabels {
    brand: Obj,
    account: Obj,
    code: Obj,
    message: Obj,
}

fn progress_steps(period: u16, unix_ms: Option<u64>) -> u32 {
    let period_ms = u64::from(period.max(1)) * 1_000;
    unix_ms.map_or(0, |now| {
        (now % period_ms * u64::from(STEPS) / period_ms) as u32
    })
}

impl Screen {
    pub fn mount(parent: Obj, actions: ScreenActions) -> Option<Self> {
        let profile = device::display_profile();
        let viewport = profile.viewport;
        let root = unsafe { page::screen_in(parent, viewport) };
        if root.is_null() {
            return None;
        }
        let screen = Self::mount_pages(root, viewport, actions);
        if screen.is_none() {
            unsafe { lvx_object_delete(root) };
        }
        screen
    }

    fn mount_pages(root: Obj, viewport: Viewport, actions: ScreenActions) -> Option<Self> {
        let safe = viewport.content();
        let main = mount_surface(root, viewport)?;
        let home = mount_surface(main, viewport)?;
        let band11 = viewport == DisplayProfile::BAND_11.viewport;
        let navigation = NavigationLayout::new(viewport);
        let list_area = viewport.vertical_content();
        let safe_bottom_inset = (list_area.bottom() - safe.bottom()) as u32;
        let list_bottom_padding = safe_bottom_inset + LIST_BOTTOM_PADDING;
        let header_bottom = if band11 {
            band11::mount_home_header(home, viewport)?
        } else {
            navigation.bottom
        };
        let list_inset = header_bottom + ROW_GAP;
        let overlay = unsafe { dialog::layers_for_viewport(root, viewport) }?;
        let notice = unsafe {
            lv::label(
                home,
                b"\0",
                safe.x + 12,
                list_inset + 14,
                safe.w - 24,
                72,
                Color::SecondaryText.resolve(),
                Font::Small24,
            )
        };
        if notice.is_null() {
            return None;
        }
        let mut shared_header = None;
        if !band11 {
            if viewport == DisplayProfile::REDMI_WATCH.viewport {
                mount_redmi_navigation(home, viewport, actions.on_about)?;
            } else {
                let header = mount_navigation(root, navigation, actions)?;
                // Aeris builds three backdrop images before the interactive header controls.
                let glow = info::mount_glow(header, viewport, 3).unwrap_or(NULL);
                shared_header = Some((header, glow));
            }
        }
        let progress = edge::Progress::mount(home, viewport);
        let screen = Self {
            root,
            main,
            home,
            list: NULL,
            overlay,
            detail: None,
            delete: None,
            about: NULL,
            shared_header,
            about_scroll: NULL,
            about_button_ready: !band11,
            build_info: NULL,
            delete_open: false,
            list_area,
            list_inset,
            list_bottom_padding,
            row_height: if band11 {
                COMPACT_ROW_HEIGHT
            } else if viewport == DisplayProfile::REDMI_WATCH.viewport {
                REDMI_CARD_MIN_HEIGHT
            } else {
                ROW_HEIGHT
            },
            band11,
            row_codes: [RowCode::EMPTY; MAX_ENTRIES],
            notice,
            pro_code_size: (viewport == Viewport::BAND_10_PRO).then_some(PRO_CODE_SIZE),
            delete_failed: false,
            progress,
            revision: u32::MAX,
            detail_index: None,
            view: View::List,
            actions,
            detail_second: None,
        };
        screen.show_current_page();
        Some(screen)
    }

    fn mount_ring_detail(
        root: Obj,
        viewport: Viewport,
        actions: ScreenActions,
    ) -> Option<(Obj, DetailLabels, Ring)> {
        let safe = viewport.content();
        let (detail, _) = mount_page(
            root,
            viewport,
            "详情",
            actions.on_back,
            true,
            Some((DELETE_ICON, actions.on_delete)),
        )?;
        lv::style(detail, lv::BG_OPA, 0);
        let bounds = viewport.bounds();
        let ring_x = bounds.center_x() - DETAIL_RING_SIZE / 2;
        let center_y = bounds.center_y();
        let ring_y = center_y - DETAIL_RING_SIZE / 2;
        let ring = mount_detail_ring(detail, ring_x, ring_y)?;
        let pro = viewport == Viewport::BAND_10_PRO;
        let text_width = safe.w.min(254);
        let label_in = |width, offset, height, color: Color, font, size| {
            row_label(
                detail,
                Rect::new(
                    bounds.center_x() - width / 2,
                    center_y + offset,
                    width,
                    height,
                ),
                "",
                color.resolve(),
                font,
                size,
                2,
            )
        };
        let label = |offset, height, color: Color, font, size| {
            label_in(text_width, offset, height, color, font, size)
        };
        let labels = if pro {
            DetailLabels {
                brand: label(-68, 35, Color::Accent, Font::Medium24, 26)?,
                account: label(38, 32, Color::SecondaryText, Font::Small24, 22)?,
                code: label_in(
                    PRO_CODE_WIDTH,
                    -21,
                    PRO_CODE_HEIGHT,
                    Color::PrimaryText,
                    Font::Demibold32,
                    PRO_CODE_SIZE,
                )?,
                message: label(73, 32, Color::SecondaryText, Font::Small24, 22)?,
            }
        } else {
            DetailLabels {
                brand: label(-89, 35, Color::Accent, Font::Medium24, 26)?,
                account: label(-51, 32, Color::SecondaryText, Font::Small24, 22)?,
                code: label(-19, 52, Color::PrimaryText, Font::Demibold32, 42)?,
                message: label(42, 32, Color::SecondaryText, Font::Small24, 22)?,
            }
        };
        Some((detail, labels, ring))
    }

    fn mount_legacy_delete(
        root: Obj,
        viewport: Viewport,
        actions: ScreenActions,
    ) -> Option<(Obj, Slider)> {
        let safe = viewport.content();
        let (delete_overlay, delete_top) = mount_page(
            root,
            viewport,
            "删除",
            actions.on_cancel_delete,
            false,
            Some((assets::ICON_X, actions.on_cancel_delete)),
        )?;
        lv::style(delete_overlay, lv::BG_OPA, 0);
        let confirm_title = unsafe {
            lv::label(
                delete_overlay,
                b"\0",
                safe.x + 12,
                delete_top + 40,
                safe.w - 24,
                64,
                Color::PrimaryText.resolve(),
                Font::Medium24,
            )
        };
        set_label(confirm_title, "确认删除此验证码？");
        let confirm_note = unsafe {
            lv::label(
                delete_overlay,
                b"\0",
                safe.x + 12,
                delete_top + 112,
                safe.w - 24,
                56,
                Color::SecondaryText.resolve(),
                Font::Small24,
            )
        };
        set_label(confirm_note, "仅删除手环副本");
        let note_detail_area = Rect::new(safe.x + 12, delete_top + 148, safe.w - 24, 64);
        let confirm_note_detail = unsafe {
            lv::label(
                delete_overlay,
                b"\0",
                note_detail_area.x,
                note_detail_area.y,
                note_detail_area.w,
                note_detail_area.h,
                Color::SecondaryText.resolve(),
                Font::Small24,
            )
        };
        set_label(
            confirm_note_detail,
            if safe.w < 240 {
                "AstroBox 保留\n同步可能恢复"
            } else {
                "AstroBox 保留；下次同步可能恢复"
            },
        );
        let slider_area = Rect::new(safe.x, safe.bottom() - 104, safe.w, 88);
        let slider = unsafe {
            Slider::create(
                delete_overlay,
                slider_area,
                assets::STOP_FORE,
                |parent, area| {
                    let label = lv::label(
                        parent,
                        b"\0",
                        area.x,
                        area.y,
                        area.w,
                        area.h,
                        Color::PrimaryText.resolve(),
                        Font::Small24,
                    );
                    set_label(label, "滑动删除");
                    label
                },
                actions.on_delete_drag,
            )
        }?;

        Some((delete_overlay, slider))
    }

    pub fn update(
        &mut self,
        vault: &Vault,
        revision: u32,
        unix_ms: Option<u64>,
        storage_error: bool,
    ) {
        if self.revision != revision {
            let _ = self.show_list();
            if !self.rebuild(vault, revision) {
                set_label(self.notice, "无法显示卡片，正在重试");
                unsafe { lvx_set_hidden(self.notice, 0) };
                return;
            }
        }
        let message = if storage_error {
            "本地密钥读取失败"
        } else if vault.is_empty() {
            "从 AstroBox 导入后同步到手环"
        } else {
            ""
        };
        set_label(self.notice, message);
        unsafe { lvx_set_hidden(self.notice, u32::from(!vault.is_empty() && !storage_error)) };
        if self.view == View::List {
            if !self.about_button_ready {
                let row_pitch = self.row_height + ROW_GAP;
                self.about_button_ready = band11::mount_list_about(
                    self.list,
                    self.list_area.w,
                    vault.len().max(1) as i32 * row_pitch,
                    self.actions.on_about,
                )
                .is_some();
            }
            if let Some(progress) = &mut self.progress {
                let steps = vault.first().map_or(0, |entry| progress_steps(entry.period, unix_ms));
                progress.set(steps);
            }
            for (row, entry) in self.row_codes.iter_mut().zip(vault.iter()) {
                row.update(entry, unix_ms.map(|millis| millis / 1_000));
            }
        }
        if self.view != View::Detail {
            return;
        }
        let Some(index) = self.detail_index else {
            return;
        };
        let Some(entry) = vault.get(index) else {
            return;
        };
        let second = unix_ms.map(|millis| millis / 1_000);
        if second != self.detail_second {
            self.paint_detail(entry, second);
        }
        if let Some((_, _, ring)) = &mut self.detail {
            ring.set(progress_steps(entry.period, unix_ms));
        }
        self.detail_second = second;
    }

    pub fn open_entry(&mut self, index: usize, entry: &Entry) -> bool {
        if self.detail.is_none() {
            let viewport = device::display_profile().viewport;
            self.detail = mount_subpage(self.overlay.content, viewport, |parent| {
                if self.band11 {
                    band11::mount_detail(parent, viewport, self.actions)
                } else {
                    Self::mount_ring_detail(parent, viewport, self.actions)
                }
                .map(|(_, labels, ring)| (labels, ring))
            })
            .map(|(surface, (labels, ring))| (surface, labels, ring));
        }
        let Some((_, labels, ring)) = &mut self.detail else {
            return false;
        };
        self.view = View::Detail;
        self.detail_index = Some(index);
        self.detail_second = None;
        self.delete_failed = false;
        let company = brand::lookup(entry.issuer.as_str());
        set_label(labels.brand, display_issuer(entry, company.mark));
        set_label(labels.account, entry.account.as_str());
        ring.set(0);
        self.paint_detail(entry, None);
        self.show_current_page();
        true
    }

    fn paint_detail(&mut self, entry: &Entry, second: Option<u64>) {
        let Some((_, labels, _)) = &self.detail else {
            return;
        };
        let code = second.map(|now| entry.code(now));
        let (value, status) = match code.as_ref() {
            Some(Ok(code)) => (code.as_str(), ""),
            Some(Err(_)) => (NO_CODE, "密钥格式错误"),
            None => (NO_CODE, "等待时间同步"),
        };
        let mut display = value;
        if let Some(current_size) = &mut self.pro_code_size {
            let size = if entry.algorithm == Algorithm::Steam || value == NO_CODE {
                38
            } else {
                PRO_CODE_SIZE
            };
            if size != *current_size {
                lv::text_px(
                    labels.code,
                    PRO_CODE_WIDTH,
                    PRO_CODE_HEIGHT,
                    2,
                    Font::Demibold32,
                    size,
                );
                *current_size = size;
            }
            if value == NO_CODE {
                display = "-";
            }
        }
        set_label(labels.code, display);
        set_label(
            labels.message,
            if self.delete_failed {
                "本地删除失败，请重试"
            } else {
                status
            },
        );
    }

    pub fn open_about(&mut self) {
        if self.about.is_null() {
            let viewport = device::display_profile().viewport;
            let Some((surface, scroll)) = mount_subpage(self.root, viewport, |parent| {
                info::mount_about(parent, viewport, self.actions.on_back, self.actions.on_build_info)
                    .map(|(_, scroll)| scroll)
            }) else {
                return;
            };
            // Keep the shared title bar and overlay above the About page.
            unsafe { lvx_object_move_to_index(surface, 1) };
            self.about = surface;
            self.about_scroll = scroll;
        }
        let from_home = self.view == View::List;
        self.view = View::About;
        self.detail_index = None;
        if from_home && self.shared_header.is_some() {
            show_header(true);
        }
        self.show_current_page();
        if from_home && !self.about_scroll.is_null() {
            unsafe { lvx_object_scroll_to_y(self.about_scroll, 0, 0) };
        }
    }

    pub fn open_build_info(&mut self) {
        if self.view != View::About {
            return;
        }
        if self.build_info.is_null() {
            let viewport = device::display_profile().viewport;
            let Some((surface, _)) = mount_subpage(self.root, viewport, |parent| {
                info::mount_build_info(parent, viewport, self.actions.on_back)
            }) else {
                return;
            };
            self.build_info = surface;
        }
        self.view = View::BuildInfo;
        self.show_current_page();
    }

    pub fn back(&mut self) -> bool {
        if self.delete_open {
            self.cancel_delete();
            true
        } else if self.view == View::BuildInfo {
            self.open_about();
            true
        } else {
            self.show_list()
        }
    }

    pub fn show_list(&mut self) -> bool {
        if self.view == View::List {
            return false;
        }
        if self.shared_header.is_some() && matches!(self.view, View::About | View::BuildInfo) {
            show_header(false);
        }
        self.view = View::List;
        self.detail_index = None;
        self.cancel_delete();
        true
    }

    pub fn request_delete(&mut self) {
        if self.view != View::Detail {
            return;
        }
        if self.delete.is_none() {
            let viewport = device::display_profile().viewport;
            self.delete = mount_subpage(self.overlay.content, viewport, |parent| {
                if self.band11 {
                    band11::mount_delete(parent, viewport, self.actions)
                } else {
                    Self::mount_legacy_delete(parent, viewport, self.actions)
                }
                .map(|(_, slider)| slider)
            });
        }
        if self.delete.is_some() {
            self.delete_open = true;
            self.show_current_page();
        }
    }

    pub fn drag_delete(&mut self, event: Obj) -> bool {
        self.delete_open && self.delete.as_mut().is_some_and(|(_, slider)| slider.drag(event))
    }

    pub fn cancel_delete(&mut self) {
        self.delete_open = false;
        if let Some((_, slider)) = &mut self.delete {
            slider.reset();
        }
        self.show_current_page();
    }

    pub fn delete_target(&self) -> Option<usize> {
        self.detail_index
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn delete_failed(&mut self) {
        self.cancel_delete();
        self.delete_failed = true;
        if let Some((_, labels, _)) = &self.detail {
            set_label(labels.message, "本地删除失败，请重试");
        }
    }

    pub fn remove(&self) {
        Self::stop_animations();
        unsafe { lvx_object_delete(self.root) };
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn settle_animations() {
        header::settle_secondary();
        unsafe { device::anim::settle() };
    }

    pub fn stop_animations() {
        dialog::stop();
        header::stop_secondary();
        unsafe { device::anim::stop() };
    }

    fn show_current_page(&self) {
        if let Some((header, glow)) = self.shared_header {
            unsafe {
                lvx_set_hidden(
                    header,
                    u32::from(!matches!(
                        self.view,
                        View::List | View::Detail | View::About
                    )),
                );
                if !glow.is_null() {
                    lvx_set_hidden(glow, u32::from(self.view != View::About));
                }
            }
        }
        let current = match self.view {
            View::List | View::Detail => self.main,
            View::About => self.about,
            View::BuildInfo => self.build_info,
        };
        for page in [self.main, self.about, self.build_info] {
            if !page.is_null() {
                unsafe { lvx_set_hidden(page, u32::from(page != current)) };
            }
        }
        if self.view == View::Detail {
            if let Some((surface, _, _)) = &self.detail {
                unsafe { lvx_set_hidden(*surface, u32::from(self.delete_open)) };
            }
            if let Some((surface, _)) = &self.delete {
                unsafe { lvx_set_hidden(*surface, u32::from(!self.delete_open)) };
            }
            if !dialog::is_active(self.overlay) {
                dialog::open_fade(self.root, self.overlay);
            }
        } else {
            dialog::hide(self.overlay);
        }
    }

    fn rebuild(&mut self, vault: &Vault, revision: u32) -> bool {
        if !self.list.is_null() {
            unsafe {
                device::anim::settle();
                lvx_object_delete(self.list);
            }
            self.list = NULL;
        }
        self.row_codes = [RowCode::EMPTY; MAX_ENTRIES];
        let list = mount_list(
            self.home,
            self.list_area,
            self.list_inset,
            self.list_bottom_padding,
        );
        if list.is_null() {
            return false;
        }
        unsafe { lvx_object_move_to_index(list, 0) };
        let width = self.list_area.w - 8;
        let row_pitch = self.row_height + ROW_GAP;
        for (index, entry) in vault.iter().enumerate() {
            let area = Rect::new(4, index as i32 * row_pitch, width, self.row_height);
            let Some((card, code)) = mount_row(list, area, entry) else {
                unsafe { lvx_object_delete(list) };
                return false;
            };
            self.row_codes[index].label = code;
            lv::bind(card, self.actions.on_select, index);
        }
        self.about_button_ready = !self.band11;
        self.list = list;
        self.revision = revision;
        true
    }
}

include!(concat!(env!("OUT_DIR"), "/aeris_theme.rs"));

struct NavigationLayout {
    x: i32,
    y: i32,
    bottom: i32,
}

impl NavigationLayout {
    fn new(viewport: Viewport) -> Self {
        let safe = viewport.content();
        Self {
            x: safe.x,
            y: safe.y,
            bottom: if viewport == DisplayProfile::REDMI_WATCH.viewport {
                REDMI_HEADER_HEIGHT
            } else {
                safe.y + HEADER_HEIGHT
            },
        }
    }
}

fn mount_surface(root: Obj, viewport: Viewport) -> Option<Obj> {
    let surface = unsafe { page::screen_in(root, viewport) };
    (!surface.is_null()).then_some(surface)
}

// Own partially built widgets so failed mounts can be retried on the next tap.
fn mount_subpage<T>(
    parent: Obj,
    viewport: Viewport,
    mount: impl FnOnce(Obj) -> Option<T>,
) -> Option<(Obj, T)> {
    let surface = mount_surface(parent, viewport)?;
    lv::style(surface, lv::BG_OPA, 0);
    let result = mount(surface);
    if result.is_none() {
        unsafe { lvx_object_delete(surface) };
    }
    result.map(|value| (surface, value))
}

fn mount_detail_ring(parent: Obj, x: i32, y: i32) -> Option<Ring> {
    let track = unsafe { lv::image(parent, assets::TIMER_DETAIL_TRACK, x, y) };
    if track.is_null() {
        return None;
    }
    lv::style(track, lv::OPA, 160);
    unsafe { Ring::detail(parent, x, y) }
}

fn show_header(about: bool) {
    header::show_secondary(about);
    #[cfg(target_arch = "wasm32")]
    if unsafe { aeris_ui::devbox::bindings::gallery_prefers_reduced_motion() } {
        header::settle_secondary();
    }
}

fn mount_navigation(parent: Obj, layout: NavigationLayout, actions: ScreenActions) -> Option<Obj> {
    if layout.y > 0 {
        let cap = unsafe {
            lv::background(
                parent,
                device::display_profile().viewport.bounds().w,
                layout.y,
                0,
                0,
            )
        };
        if cap.is_null() {
            return None;
        }
        unsafe { lvx_object_clear_flag(cap, lv::CLICKABLE | lv::SCROLLABLE) };
    }
    let bar = unsafe { device::font::clip(parent, HEADER_WIDTH, HEADER_HEIGHT, 0) }?;
    unsafe { lvx_object_align(bar, 1, layout.x, layout.y) };
    unsafe {
        header::build_secondary(
            bar,
            ["验证码\0".as_bytes(), "关于\0".as_bytes()],
            actions.on_back,
            INFO_ICON,
            actions.on_about,
        );
    }
    Some(bar)
}

fn mount_redmi_navigation(parent: Obj, viewport: Viewport, on_action: Callback) -> Option<()> {
    let safe = viewport.content();
    let bounds = viewport.bounds();
    let options = HeaderOptions {
        style: HeaderStyle::CenterSimple,
        ..Default::default()
    };
    let header = unsafe { HeaderBar::new_for_viewport(parent, viewport, "", None, options) }?;
    let title_width = safe.w - 148;
    let title_label = unsafe {
        lv::label(
            parent,
            b"\0",
            (bounds.w - title_width) / 2,
            REDMI_TITLE_Y,
            title_width,
            32,
            Color::Accent.resolve(),
            Font::Medium24,
        )
    };
    if title_label.is_null() {
        return None;
    }
    set_label(title_label, "验证码");
    lv::style(title_label, TEXT_ALIGN, 2);
    mount_icon_button(parent, INFO_ICON, safe.right() - 74, safe.y + 6, on_action)?;
    if header.height() != REDMI_HEADER_HEIGHT {
        return None;
    }
    Some(())
}

fn mount_page(
    root: Obj,
    viewport: Viewport,
    title: &str,
    on_back: Callback,
    capsule_back: bool,
    action: Option<(&[u8], Callback)>,
) -> Option<(Obj, i32)> {
    let surface = mount_surface(root, viewport)?;
    let safe = viewport.content();
    let redmi = viewport == DisplayProfile::REDMI_WATCH.viewport;
    let options = HeaderOptions {
        style: HeaderStyle::CenterSimple,
        ..Default::default()
    };
    let header = unsafe { HeaderBar::new_for_viewport(surface, viewport, "", None, options) }?;
    let title_y = if redmi { REDMI_TITLE_Y } else { safe.y + 39 };
    let title_width = if safe.w < 240 {
        safe.w - 92
    } else {
        safe.w - 148
    };
    let title_x = viewport.bounds().center_x() - title_width / 2;
    row_label(
        surface,
        Rect::new(title_x, title_y, title_width, 32),
        title,
        aeris_ui::theme::accent_text(),
        Font::Small24,
        25,
        2,
    )?;
    if capsule_back {
        mount_icon_button(surface, assets::ICON_BACK, safe.x + 6, safe.y + 6, on_back)?;
    }
    if let Some((glyph, callback)) = action {
        mount_icon_button(surface, glyph, safe.right() - 74, safe.y + 6, callback)?;
    }
    Some((surface, safe.y.max(header.height())))
}

fn mount_icon_button(parent: Obj, glyph: &[u8], x: i32, y: i32, callback: Callback) -> Option<()> {
    let button = unsafe { lv::header_button(parent, assets::BUTTON_BLACK, glyph, x, y) };
    if button.root.is_null() || button.icon.is_null() {
        return None;
    }
    lv::bind(button.root, callback, 0);
    Some(())
}

fn mount_list(parent: Obj, area: Rect, top: i32, bottom_padding: u32) -> Obj {
    let list = unsafe { page::scroll_in(parent, area) };
    lv::style(list, PAD_TOP, top as u32);
    lv::style(list, PAD_BOTTOM, bottom_padding);
    list
}

fn mount_row(parent: Obj, area: Rect, entry: &Entry) -> Option<(Obj, Obj)> {
    let card = unsafe { lv::card_in(parent, area) };
    if card.is_null() {
        return None;
    }
    lv::style(card, BG_COLOR, ROW_BACKGROUND);
    lv::style(card, lv::BG_OPA, 255);

    let company = brand::lookup(entry.issuer.as_str());
    let issuer = display_issuer(entry, company.mark);
    let (logo, text_x, title_y, code_y, end_inset, code_font, code_size) =
        if area.h == COMPACT_ROW_HEIGHT {
            let long_code = entry.digits > 6;
            (
                Rect::new(
                    COMPACT_ROW_INSET,
                    (area.h - COMPACT_ICON_SIZE) / 2,
                    COMPACT_ICON_SIZE,
                    COMPACT_ICON_SIZE,
                ),
                COMPACT_ROW_INSET + COMPACT_ICON_SIZE + 4,
                19,
                if long_code { 51 } else { 47 },
                COMPACT_ROW_INSET,
                if long_code {
                    Font::Medium24
                } else {
                    Font::Demibold32
                },
                if long_code { 22 } else { 28 },
            )
        } else {
            let top = (area.h - ROW_HEIGHT) / 2;
            (
                Rect::new(ROW_INSET, (area.h - LOGO_SIZE) / 2, LOGO_SIZE, LOGO_SIZE),
                ROW_INSET + LOGO_SIZE + 16,
                top + 16,
                top + 48,
                ROW_CODE_END_INSET,
                Font::Demibold32,
                28,
            )
        };
    row_label(
        card,
        Rect::new(text_x, title_y, area.w - text_x - ROW_INSET, 32),
        issuer,
        ROW_TITLE,
        Font::Medium24,
        22,
        1,
    )?;
    let code = row_label(
        card,
        Rect::new(text_x, code_y, area.w - text_x - end_inset, 42),
        NO_CODE,
        ROW_CODE,
        code_font,
        code_size,
        1,
    )?;
    mount_logo(card, company, issuer, logo)?;
    Some((card, code))
}

fn row_label(
    parent: Obj,
    area: Rect,
    text: &str,
    color: u32,
    font: Font,
    size: i32,
    align: u32,
) -> Option<Obj> {
    let label = unsafe { lv::label(parent, b"\0", area.x, area.y, area.w, area.h, color, font) };
    if label.is_null() {
        return None;
    }
    lv::text_px(label, area.w, area.h, align, font, size);
    lv::style(label, TEXT_ALIGN, align);
    unsafe { lvx_label_set_long_mode(label, 1) };
    set_label(label, text);
    Some(label)
}

fn mount_logo(card: Obj, brand: brand::Brand, issuer: &str, area: Rect) -> Option<()> {
    let inset = (LOGO_SIZE - area.w) / 2;
    let logo = brand.logo_path.map_or(NULL, |path| unsafe {
        lv::image(card, path, area.x - inset, area.y - inset)
    });
    if logo.is_null() {
        let initial = issuer
            .chars()
            .next()
            .map_or(brand.mark, |letter| &issuer[..letter.len_utf8()]);
        row_label(
            card,
            Rect::new(area.x, area.y + (area.h - 36) / 2, area.w, 36),
            initial,
            ROW_TITLE,
            Font::Medium28,
            28,
            2,
        )?;
    } else {
        let scale = (area.w * 256 + LOGO_SIZE / 2) / LOGO_SIZE;
        unsafe {
            lvx_image_set_scale(logo, scale, scale);
            lvx_object_clear_flag(logo, lv::CLICKABLE | lv::SCROLLABLE);
        }
    }
    Some(())
}

fn display_issuer<'a>(entry: &'a Entry, mark: &'a str) -> &'a str {
    if entry.issuer.is_empty() {
        mark
    } else {
        entry.issuer.as_str()
    }
}

fn set_label(label: Obj, value: &str) {
    if label.is_null() {
        return;
    }
    let mut bytes = [0; 256];
    let length = value.len().min(bytes.len() - 1);
    let boundary = value.floor_char_boundary(length);
    bytes[..boundary].copy_from_slice(&value.as_bytes()[..boundary]);
    unsafe { lvx_label_set_text(label, bytes.as_ptr()) };
}
