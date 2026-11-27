use aeris_ui::{
    device::{
        self, assets,
        confirm_slider::Slider,
        header::{self, HeaderBar, HeaderOptions, HeaderStyle},
        lv::{self, Font, Obj},
        page, page_indicator,
    },
    geometry::{DisplayProfile, Rect, Viewport},
    header::{HEADER_HEIGHT, HEADER_WIDTH},
    page_indicator::FooterLayout,
    theme::{ButtonTheme, Color, Rgb},
};
use bandtotp_core::{Entry, Vault, MAX_ENTRIES};

mod band11;

#[cfg(target_arch = "wasm32")]
use aeris_ui::devbox::bindings::{
    gallery_prefers_reduced_motion, lvx_image_set_scale, lvx_label_set_long_mode,
    lvx_label_set_text, lvx_object_align, lvx_object_clear_flag, lvx_object_delete,
    lvx_object_move_to_index, lvx_object_set_size, lvx_set_hidden, lvx_timer_create,
    lvx_timer_delete,
};
#[cfg(not(target_arch = "wasm32"))]
use canopus_target_private::{
    lvx_image_set_scale, lvx_label_set_long_mode, lvx_label_set_text, lvx_object_align,
    lvx_object_clear_flag, lvx_object_delete, lvx_object_move_to_index, lvx_object_set_size,
    lvx_set_hidden, lvx_timer_create, lvx_timer_delete,
};

use crate::brand;

const ROW_HEIGHT: i32 = 98;
const ROW_GAP: i32 = 8;
const LIST_BOTTOM_PADDING: u32 = 18;
const LOGO_SIZE: i32 = 52;
const REDMI_HEADER_HEIGHT: i32 = 108;
const REDMI_TITLE_Y: i32 = 64;
const REDMI_TITLE_SHIFT: i32 = 44;
const HEADER_MOTION_MS: u32 = 300;
const HEADER_MOTION_FRAME_MS: u32 = 16;
const PAD_TOP: u32 = 16;
const PAD_BOTTOM: u32 = 17;
const BAR_TRACK: u32 = 0x29352F;
const TICK_COLOR: u32 = 0x00E3A4;
const WHITE: u32 = 0xFFFFFF;
const MUTED: u32 = 0xAAAAAA;
const TEXT_ALIGN: u32 = 94;
const NO_CODE: &str = "—";
const NULL: Obj = core::ptr::null_mut();
type Callback = extern "C" fn(Obj);

pub(crate) const INFO_ICON: &[u8] = b"info.bin\0";
pub(crate) const DELETE_ICON: &[u8] = b"trash-2.bin\0";

#[derive(Clone, Copy)]
pub struct ScreenActions {
    pub on_back: Callback,
    pub on_select: Callback,
    pub on_about: Callback,
    pub on_delete: Callback,
    pub on_delete_drag: Callback,
    pub on_cancel_delete: Callback,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    List,
    Detail,
    About,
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
    detail: Obj,
    about: Obj,
    about_header: Obj,
    about_title: Obj,
    delete_overlay: Obj,
    delete_open: bool,
    list_area: Rect,
    list_inset: i32,
    list_bottom_padding: u32,
    band11: bool,
    row_codes: [RowCode; MAX_ENTRIES],
    notice: Obj,
    detail_brand: Obj,
    detail_account: Obj,
    detail_code: Obj,
    detail_remaining: Obj,
    detail_message: Obj,
    detail_progress: DetailProgress,
    slider: Slider,
    revision: u32,
    detail_index: Option<usize>,
    view: View,
    on_select: Callback,
    detail_second: Option<u64>,
}

struct DetailLabels {
    brand: Obj,
    account: Obj,
    code: Obj,
    remaining: Obj,
    message: Obj,
    progress: DetailProgress,
}

enum DetailProgress {
    Legacy { fill: Obj, width: i32 },
    Aeris(device::progress_bar::ProgressBar),
}

impl DetailProgress {
    fn set(&mut self, elapsed: u64, period: u64) {
        match self {
            Self::Legacy { fill, width } => {
                let pixels = (u64::from(*width as u32) * elapsed).div_ceil(period) as i32;
                unsafe { lvx_object_set_size(*fill, pixels.max(1), 5) };
            }
            Self::Aeris(bar) => {
                let steps = u64::from(aeris_ui::progress_ring::STEPS);
                bar.set((steps * elapsed / period) as u32);
            }
        }
    }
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
        let about = mount_surface(main, viewport)?;
        let band11 = viewport == DisplayProfile::BAND_11.viewport;
        let navigation = NavigationLayout::new(viewport);
        let scroll_area = Rect::new(safe.x, 0, safe.w, safe.bottom());
        let list_area = viewport.vertical_content();
        let safe_bottom_inset = (list_area.bottom() - safe.bottom()) as u32;
        let footer_inset = FooterLayout::new(viewport).content_inset as u32;
        let list_bottom_padding = (safe_bottom_inset + LIST_BOTTOM_PADDING).max(footer_inset);
        let list_inset = ROW_GAP
            + if band11 {
                band11::mount_home_header(home, viewport, actions)?
            } else {
                navigation.bottom
            };
        let (detail, labels, delete_overlay, slider) = if band11 {
            let (detail, labels) = band11::mount_detail(root, viewport, actions)?;
            let (delete_overlay, slider) = band11::mount_delete(root, viewport, actions)?;
            (detail, labels, delete_overlay, slider)
        } else {
            let (detail, labels) = Self::mount_legacy_detail(root, viewport, actions)?;
            let (delete_overlay, slider) = Self::mount_legacy_delete(root, viewport, actions)?;
            (detail, labels, delete_overlay, slider)
        };

        let about_scroll = if band11 {
            mount_list(about, list_area, list_inset, list_bottom_padding)
        } else {
            mount_list(about, scroll_area, list_inset, LIST_BOTTOM_PADDING)
        };
        if about_scroll.is_null() {
            return None;
        }
        if band11 {
            band11::mount_about(about, about_scroll, viewport, actions.on_back)?;
        } else {
            mount_about(about_scroll, safe.w - 8)?;
        }
        let notice = unsafe {
            lv::label(
                home,
                b"\0",
                safe.x + 12,
                list_inset + 14,
                safe.w - 24,
                72,
                MUTED,
                Font::Small24,
            )
        };
        if notice.is_null() {
            return None;
        }
        let (about_header, about_title) = if band11 {
            (NULL, NULL)
        } else if viewport == DisplayProfile::REDMI_WATCH.viewport {
            mount_redmi_navigation(home, viewport, "卡片", INFO_ICON, false, actions.on_about)?;
            mount_redmi_navigation(
                about,
                viewport,
                "关于",
                assets::ICON_BACK,
                true,
                actions.on_back,
            )?
        } else {
            mount_navigation(main, navigation, actions)?;
            (NULL, NULL)
        };
        unsafe { page_indicator::footer_background_in(home, viewport) };
        let screen = Self {
            root,
            main,
            home,
            list: NULL,
            detail,
            about,
            about_header,
            about_title,
            delete_overlay,
            delete_open: false,
            list_area,
            list_inset,
            list_bottom_padding,
            band11,
            row_codes: [RowCode::EMPTY; MAX_ENTRIES],
            notice,
            detail_brand: labels.brand,
            detail_account: labels.account,
            detail_code: labels.code,
            detail_remaining: labels.remaining,
            detail_message: labels.message,
            detail_progress: labels.progress,
            slider,
            revision: u32::MAX,
            detail_index: None,
            view: View::List,
            on_select: actions.on_select,
            detail_second: None,
        };
        screen.show_current_page();
        Some(screen)
    }

    fn mount_legacy_detail(
        root: Obj,
        viewport: Viewport,
        actions: ScreenActions,
    ) -> Option<(Obj, DetailLabels)> {
        let safe = viewport.content();
        let (detail, detail_top) = mount_page(
            root,
            viewport,
            "详情",
            actions.on_back,
            true,
            Some((DELETE_ICON, actions.on_delete)),
        )?;
        let inset = if safe.w < 240 { 8 } else { 16 };
        let detail_width = safe.w - inset * 2;
        let detail_brand = unsafe {
            lv::label(
                detail,
                b"\0",
                safe.x + inset,
                detail_top + 5,
                detail_width,
                38,
                Color::Accent.resolve(),
                Font::Medium24,
            )
        };
        let detail_account = unsafe {
            lv::label(
                detail,
                b"\0",
                safe.x + inset,
                detail_top + 47,
                detail_width,
                32,
                MUTED,
                Font::Small24,
            )
        };
        let code_font = if safe.w < 240 {
            Font::Medium28
        } else {
            Font::Demibold32
        };
        let detail_code = unsafe {
            lv::label(
                detail,
                b"\0",
                safe.x + inset,
                detail_top + 108,
                detail_width,
                58,
                WHITE,
                code_font,
            )
        };
        let detail_remaining = unsafe {
            lv::label(
                detail,
                b"\0",
                safe.x + inset,
                detail_top + 178,
                detail_width,
                32,
                Color::Accent.resolve(),
                Font::Medium24,
            )
        };
        let detail_message = unsafe {
            lv::label(
                detail,
                b"\0",
                safe.x + inset,
                detail_top + 214,
                detail_width,
                34,
                MUTED,
                Font::Small24,
            )
        };
        let progress_width = detail_width - 24;
        let detail_track = unsafe { lv::background(detail, progress_width, 5, BAR_TRACK, 3) };
        if !detail_track.is_null() {
            unsafe { lvx_object_align(detail_track, 1, safe.x + inset + 12, detail_top + 260) };
        }
        let detail_progress = if !detail_track.is_null() {
            unsafe { lv::background(detail_track, 1, 5, TICK_COLOR, 3) }
        } else {
            NULL
        };
        if [
            detail_brand,
            detail_account,
            detail_code,
            detail_remaining,
            detail_message,
            detail_progress,
        ]
        .iter()
        .any(|object| object.is_null())
        {
            return None;
        }
        Some((
            detail,
            DetailLabels {
                brand: detail_brand,
                account: detail_account,
                code: detail_code,
                remaining: detail_remaining,
                message: detail_message,
                progress: DetailProgress::Legacy {
                    fill: detail_progress,
                    width: progress_width.max(1),
                },
            },
        ))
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
        let confirm_title = unsafe {
            lv::label(
                delete_overlay,
                b"\0",
                safe.x + 12,
                delete_top + 40,
                safe.w - 24,
                64,
                WHITE,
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
                MUTED,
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
                MUTED,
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
                        WHITE,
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
        if let Some(now) = second.filter(|_| second != self.detail_second) {
            paint_code(
                entry,
                now,
                self.detail_code,
                self.detail_remaining,
                &mut self.detail_progress,
            );
        } else if second.is_none() {
            set_label(self.detail_code, NO_CODE);
            set_label(self.detail_remaining, "等待时间同步");
            self.detail_progress.set(0, 1);
        }
        self.detail_second = second;
    }

    pub fn open_entry(&mut self, index: usize, entry: &Entry) -> bool {
        self.view = View::Detail;
        self.detail_index = Some(index);
        self.detail_second = None;
        let company = brand::lookup(entry.issuer.as_str());
        set_label(self.detail_brand, display_issuer(entry, company.mark));
        set_label(self.detail_account, entry.account.as_str());
        set_label(self.detail_code, NO_CODE);
        set_label(self.detail_remaining, "");
        set_label(self.detail_message, "");
        self.show_current_page();
        true
    }

    pub fn open_about(&mut self) {
        self.view = View::About;
        self.detail_index = None;
        self.show_current_page();
        if self.band11 {
            return;
        }
        if self.about_header.is_null() {
            show_navigation(true);
        } else {
            animate_redmi_header(self.about_header, self.about_title, REDMI_TITLE_SHIFT);
        }
    }

    pub fn back(&mut self) -> bool {
        if self.delete_open {
            self.cancel_delete();
            true
        } else {
            self.show_list()
        }
    }

    pub fn show_list(&mut self) -> bool {
        if self.view == View::List {
            return false;
        }
        let leaving_about = self.view == View::About;
        self.view = View::List;
        self.detail_index = None;
        self.cancel_delete();
        if leaving_about && !self.band11 {
            if self.about_header.is_null() {
                show_navigation(false);
            } else {
                reset_redmi_header(self.about_header, self.about_title);
            }
        }
        true
    }

    pub fn request_delete(&mut self) {
        if self.view == View::Detail {
            self.delete_open = true;
            self.show_current_page();
        }
    }

    pub fn drag_delete(&mut self, event: Obj) -> bool {
        self.delete_open && self.slider.drag(event)
    }

    pub fn cancel_delete(&mut self) {
        self.delete_open = false;
        self.slider.reset();
        self.show_current_page();
    }

    pub fn delete_target(&self) -> Option<usize> {
        self.detail_index
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn delete_failed(&mut self) {
        self.cancel_delete();
        set_label(self.detail_message, "本地删除失败，请重试");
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
        header::stop_secondary();
        stop_redmi_header_motion();
        unsafe { device::anim::stop() };
    }

    fn show_current_page(&self) {
        let current = match self.view {
            View::List | View::About => self.main,
            View::Detail if self.delete_open => self.delete_overlay,
            View::Detail => self.detail,
        };
        for page in [self.main, self.detail, self.delete_overlay] {
            unsafe { lvx_set_hidden(page, u32::from(page != current)) };
        }
        unsafe {
            lvx_set_hidden(self.home, u32::from(self.view != View::List));
            lvx_set_hidden(self.about, u32::from(self.view != View::About));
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
        let below_footer = if self.band11 { 0 } else { -2 };
        unsafe { lvx_object_move_to_index(list, below_footer) };
        let width = self.list_area.w - 8;
        let compact = width < 240;
        let (logo_x, text_gap, end_inset) = if compact { (4, 4, 4) } else { (20, 16, 12) };
        let text_x = logo_x + LOGO_SIZE + text_gap;
        let text_width = width - text_x - end_inset;
        for (index, entry) in vault.iter().enumerate() {
            if self.band11 {
                let Some((card, code)) = band11::mount_row(list, width, index, entry) else {
                    unsafe { lvx_object_delete(list) };
                    return false;
                };
                self.row_codes[index].label = code;
                lv::bind(card, self.on_select, index);
                continue;
            }
            let y = index as i32 * (ROW_HEIGHT + ROW_GAP);
            let card = unsafe { lv::card_in(list, Rect::new(4, y, width, ROW_HEIGHT)) };
            if card.is_null() {
                unsafe { lvx_object_delete(list) };
                return false;
            }
            let company = brand::lookup(entry.issuer.as_str());
            let issuer = display_issuer(entry, company.mark);
            mount_logo(card, company, issuer, logo_x);
            let title_font = if compact {
                Font::Medium28
            } else {
                Font::Demibold32
            };
            let title = row_label(
                card,
                Rect::new(text_x, 15, text_width, 38),
                issuer,
                WHITE,
                title_font,
            );
            let code = row_label(
                card,
                Rect::new(text_x, 55, text_width, 34),
                NO_CODE,
                MUTED,
                Font::Small24,
            );
            if title.is_null() || code.is_null() {
                unsafe { lvx_object_delete(list) };
                return false;
            }
            if compact {
                lv::text_px(code, text_width, 34, 1, Font::Small24, 22);
                lv::style(card, lv::BG_OPA, 34);
            }
            self.row_codes[index].label = code;
            lv::bind(card, self.on_select, index);
        }
        self.list = list;
        self.revision = revision;
        true
    }
}

pub fn apply_theme() {
    let colors = [
        Rgb::parse(b"#000000"),
        Rgb::parse(b"#FFFFFF"),
        Rgb::parse(b"#AAAAAA"),
        Rgb::parse(b"#00E3A4"),
    ];
    aeris_ui::theme::apply(ButtonTheme::Glass, colors);
}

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

fn mount_navigation(parent: Obj, layout: NavigationLayout, actions: ScreenActions) -> Option<()> {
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
            ["卡片\0".as_bytes(), "关于\0".as_bytes()],
            actions.on_back,
            INFO_ICON,
            actions.on_about,
        );
    }
    Some(())
}

fn mount_redmi_navigation(
    parent: Obj,
    viewport: Viewport,
    title: &str,
    action_icon: &[u8],
    action_left: bool,
    on_action: Callback,
) -> Option<(Obj, Obj)> {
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
    set_label(title_label, title);
    lv::style(title_label, TEXT_ALIGN, 2);
    mount_icon_button(
        parent,
        action_icon,
        if action_left {
            safe.x + 6
        } else {
            safe.right() - 74
        },
        safe.y + 6,
        false,
        on_action,
    )?;
    if header.height() != REDMI_HEADER_HEIGHT {
        return None;
    }
    Some((header.root(), title_label))
}

#[derive(Clone, Copy)]
struct HeaderMotion {
    header: Obj,
    title: Obj,
    from: i32,
    to: i32,
    started_at: u32,
    timer: Obj,
}

const EMPTY_HEADER_MOTION: HeaderMotion = HeaderMotion {
    header: NULL,
    title: NULL,
    from: 0,
    to: 0,
    started_at: 0,
    timer: NULL,
};

static mut REDMI_HEADER_MOTION: HeaderMotion = EMPTY_HEADER_MOTION;

fn animate_redmi_header(header: Obj, title: Obj, target: i32) {
    #[cfg(target_arch = "wasm32")]
    if unsafe { gallery_prefers_reduced_motion() } {
        apply_redmi_header_offset(header, title, target);
        return;
    }

    let now = device::anim::now_ms();
    let motion = unsafe { &mut *core::ptr::addr_of_mut!(REDMI_HEADER_MOTION) };
    let current = if motion.timer.is_null() {
        motion.to
    } else {
        sample_header_motion(motion, now)
    };
    if !motion.timer.is_null() {
        unsafe { lvx_timer_delete(motion.timer) };
    }
    motion.header = header;
    motion.title = title;
    motion.from = current;
    motion.to = target;
    motion.started_at = now;
    apply_redmi_header_offset(header, title, current);
    motion.timer =
        unsafe { lvx_timer_create(tick_redmi_header_motion, HEADER_MOTION_FRAME_MS, NULL) };
    if motion.timer.is_null() {
        apply_redmi_header_offset(header, title, target);
    }
}

fn reset_redmi_header(header: Obj, title: Obj) {
    let motion = unsafe { &mut *core::ptr::addr_of_mut!(REDMI_HEADER_MOTION) };
    if !motion.timer.is_null() {
        unsafe { lvx_timer_delete(motion.timer) };
    }
    *motion = EMPTY_HEADER_MOTION;
    apply_redmi_header_offset(header, title, 0);
}

fn stop_redmi_header_motion() {
    let motion = unsafe { &mut *core::ptr::addr_of_mut!(REDMI_HEADER_MOTION) };
    if !motion.timer.is_null() {
        unsafe { lvx_timer_delete(motion.timer) };
    }
    *motion = EMPTY_HEADER_MOTION;
}

extern "C" fn tick_redmi_header_motion(_timer: Obj) {
    let motion = unsafe { &mut *core::ptr::addr_of_mut!(REDMI_HEADER_MOTION) };
    if motion.timer.is_null() {
        return;
    }
    let now = device::anim::now_ms();
    let elapsed = now.wrapping_sub(motion.started_at);
    if elapsed >= HEADER_MOTION_MS {
        apply_redmi_header_offset(motion.header, motion.title, motion.to);
        unsafe { lvx_timer_delete(motion.timer) };
        motion.timer = NULL;
    } else {
        let progress = elapsed as i32 * 1000 / HEADER_MOTION_MS as i32;
        let eased = 1000 - (1000 - progress) * (1000 - progress) / 1000;
        let offset = motion.from + (motion.to - motion.from) * eased / 1000;
        apply_redmi_header_offset(motion.header, motion.title, offset);
    }
}

fn sample_header_motion(motion: &HeaderMotion, now: u32) -> i32 {
    let elapsed = now.wrapping_sub(motion.started_at).min(HEADER_MOTION_MS);
    let progress = elapsed as i32 * 1000 / HEADER_MOTION_MS as i32;
    let eased = 1000 - (1000 - progress) * (1000 - progress) / 1000;
    motion.from + (motion.to - motion.from) * eased / 1000
}

fn apply_redmi_header_offset(header: Obj, title: Obj, offset: i32) {
    lv::style(header, lv::TRANSLATE_X, offset as u32);
    lv::style(title, lv::TRANSLATE_X, offset as u32);
}

fn show_navigation(about: bool) {
    if device::display_profile().viewport != DisplayProfile::REDMI_WATCH.viewport {
        header::show_secondary(about);
    }
    #[cfg(target_arch = "wasm32")]
    if unsafe { gallery_prefers_reduced_motion() } {
        header::settle_secondary();
    }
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
    let options = HeaderOptions {
        style: if viewport == DisplayProfile::REDMI_WATCH.viewport {
            HeaderStyle::CenterSimple
        } else {
            HeaderStyle::Navigation
        },
        on_left: Some(on_back),
        ..Default::default()
    };
    let header = unsafe {
        if viewport == DisplayProfile::REDMI_WATCH.viewport {
            HeaderBar::new_for_viewport(surface, viewport, "", None, options)
        } else if action.is_some() {
            HeaderBar::new_in(
                surface,
                Rect::new(safe.x, safe.y, safe.w - 78, safe.h),
                title,
                None,
                options,
            )
        } else {
            HeaderBar::new_for_viewport(surface, viewport, title, None, options)
        }
    }?;
    if viewport == DisplayProfile::REDMI_WATCH.viewport {
        let bounds = viewport.bounds();
        let title_width = safe.w - 148;
        let title_label = unsafe {
            lv::label(
                surface,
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
        set_label(title_label, title);
        lv::style(title_label, TEXT_ALIGN, 2);
    }
    if viewport == DisplayProfile::REDMI_WATCH.viewport && capsule_back {
        mount_icon_button(
            surface,
            assets::ICON_BACK,
            safe.x + 6,
            safe.y + 6,
            false,
            on_back,
        )?;
    }
    if let Some((glyph, callback)) = action {
        mount_icon_button(
            surface,
            glyph,
            safe.right() - 74,
            safe.y + 6,
            false,
            callback,
        )?;
    }
    Some((surface, safe.y.max(header.height())))
}

fn mount_icon_button(
    parent: Obj,
    glyph: &[u8],
    x: i32,
    y: i32,
    compact: bool,
    callback: Callback,
) -> Option<()> {
    let button = unsafe { lv::header_button(parent, assets::BUTTON_BLACK, glyph, x, y) };
    if button.root.is_null() || button.icon.is_null() {
        return None;
    }
    if compact {
        let scale = (48 * 256 + 34) / 68;
        unsafe {
            lvx_image_set_scale(button.root, scale, scale);
            lvx_image_set_scale(button.icon, scale, scale);
        }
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

fn mount_about(parent: Obj, width: i32) -> Option<()> {
    let compact = width < 240;
    let height = 116;
    let inset = if compact { 10 } else { 24 };
    let text_width = width - inset * 2;
    for (index, (title, wide_text, compact_text)) in [
        ("BandTOTP", "本地 TOTP 验证码", "本地验证码"),
        (
            "支持格式",
            "otpauth · Google · Aegis · 2FAS",
            "otpauth / 2FAS\nGoogle / Aegis",
        ),
        (
            "本地保存",
            "密钥以明文保存在设备，不加密",
            "设备上的密钥\n以明文保存",
        ),
        (
            "删除范围",
            "仅删手环副本；AstroBox 保留",
            "仅删手环副本\nAstroBox 保留",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let card = unsafe {
            lv::card_in(
                parent,
                Rect::new(4, index as i32 * (height + ROW_GAP), width, height),
            )
        };
        if card.is_null() {
            return None;
        }
        unsafe { lvx_object_clear_flag(card, lv::CLICKABLE) };
        let heading = row_label(
            card,
            Rect::new(inset, 14, text_width, 30),
            title,
            WHITE,
            Font::Medium24,
        );
        let font = Font::Small24;
        let description_height = height - 50;
        let description = unsafe {
            lv::label(
                card,
                b"\0",
                inset,
                45,
                text_width,
                description_height,
                MUTED,
                font,
            )
        };
        if heading.is_null() || description.is_null() {
            return None;
        }
        set_label(description, if compact { compact_text } else { wide_text });
        lv::style(description, TEXT_ALIGN, 1);
        lv::text_px(description, text_width, description_height, 1, font, 22);
    }
    Some(())
}

fn row_label(parent: Obj, area: Rect, text: &str, color: u32, font: Font) -> Obj {
    let label = unsafe { lv::label(parent, b"\0", area.x, area.y, area.w, area.h, color, font) };
    set_label(label, text);
    if !label.is_null() {
        lv::style(label, TEXT_ALIGN, 1);
        unsafe { lvx_label_set_long_mode(label, 1) };
    }
    label
}

fn mount_logo(card: Obj, brand: brand::Brand, issuer: &str, x: i32) {
    let logo = brand.logo_path.map_or(NULL, |path| unsafe {
        lv::image(card, path, x, (ROW_HEIGHT - LOGO_SIZE) / 2)
    });
    if logo.is_null() {
        let initial = issuer
            .chars()
            .next()
            .map_or(brand.mark, |letter| &issuer[..letter.len_utf8()]);
        let label = unsafe {
            lv::label(
                card,
                b"\0",
                x,
                (ROW_HEIGHT - 30) / 2,
                LOGO_SIZE,
                34,
                WHITE,
                Font::Medium24,
            )
        };
        set_label(label, initial);
    } else {
        unsafe { lvx_object_clear_flag(logo, lv::CLICKABLE | lv::SCROLLABLE) };
    }
}

fn display_issuer<'a>(entry: &'a Entry, mark: &'a str) -> &'a str {
    if entry.issuer.is_empty() {
        mark
    } else {
        entry.issuer.as_str()
    }
}

fn paint_code(
    entry: &Entry,
    now: u64,
    code_label: Obj,
    countdown_label: Obj,
    progress: &mut DetailProgress,
) {
    let period = u64::from(entry.period.max(1));
    let remaining = period - now % period;
    if let Ok(code) = entry.code(now) {
        set_label(code_label, code.as_str());
    } else {
        set_label(code_label, "密钥格式错误");
    }
    let mut seconds = [0; 20];
    let text = if remaining >= 60 {
        "下一码 "
    } else {
        "新码 "
    };
    let mut cursor = copy_to(&mut seconds, text.as_bytes());
    cursor += write_decimal(&mut seconds[cursor..], remaining as u32);
    seconds[cursor] = 0;
    unsafe { lvx_label_set_text(countdown_label, seconds.as_ptr()) };
    progress.set(period - remaining, period);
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

fn copy_to(output: &mut [u8], input: &[u8]) -> usize {
    let length = output.len().min(input.len());
    output[..length].copy_from_slice(&input[..length]);
    length
}

fn write_decimal(output: &mut [u8], mut value: u32) -> usize {
    let mut reversed = [0; 10];
    let mut length = 0;
    loop {
        reversed[length] = b'0' + (value % 10) as u8;
        length += 1;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    if output.len() < length {
        return 0;
    }
    for index in 0..length {
        output[index] = reversed[length - index - 1];
    }
    length
}
