use aeris_ui::{
    device::{
        self,
        cards::{self, CardOptions, JumpCardOptions, JumpIndicator},
        confirm_slider::Slider,
        header::{HeaderBar, HeaderOptions, HeaderStyle},
        lv::{self, Font, Obj},
        page,
    },
    geometry::Rect,
    theme::{ButtonTheme, Color, Rgb},
};
use bandtotp_core::{Entry, Vault};

#[cfg(target_arch = "wasm32")]
use aeris_ui::devbox::bindings::{
    lvx_label_set_long_mode, lvx_label_set_text, lvx_object_add_flag, lvx_object_align,
    lvx_object_delete, lvx_object_set_size, lvx_set_hidden,
};
#[cfg(not(target_arch = "wasm32"))]
use canopus_target_private::{
    lvx_label_set_long_mode, lvx_label_set_text, lvx_object_add_flag, lvx_object_align,
    lvx_object_delete, lvx_object_set_size, lvx_set_hidden,
};

use crate::brand;

const ROW_HEIGHT: i32 = 98;
const ROW_GAP: i32 = 8;
const PANEL_MUTED: u32 = 0x18241F;
const BAR_TRACK: u32 = 0x29352F;
const TICK_COLOR: u32 = 0x00E3A4;
const WHITE: u32 = 0xF3FFF9;
const MUTED: u32 = 0xA8B8B1;
const DELETE: u32 = 0xB83C4A;
const NULL: Obj = core::ptr::null_mut();
type Callback = extern "C" fn(Obj);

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

pub struct Screen {
    root: Obj,
    list: Obj,
    detail: Obj,
    about: Obj,
    delete_overlay: Obj,
    list_header: HeaderBar,
    detail_header: Option<HeaderBar>,
    about_header: Option<HeaderBar>,
    notice: Obj,
    detail_brand: Obj,
    detail_account: Obj,
    detail_code: Obj,
    detail_remaining: Obj,
    detail_message: Obj,
    detail_track: Obj,
    detail_progress: Obj,
    slider: Slider,
    revision: u32,
    detail_index: Option<usize>,
    view: View,
    on_select: Callback,
    detail_progress_width: i32,
    last_seconds: u16,
    painted: bool,
}

impl Screen {
    pub fn mount(parent: Obj, actions: ScreenActions) -> Option<Self> {
        let profile = device::display_profile();
        let viewport = profile.viewport;
        let safe = viewport.content();
        let root = unsafe { page::screen_in(parent, viewport) };
        if root.is_null() {
            return None;
        }
        let Some(list_header) = (unsafe {
            HeaderBar::new_for_viewport(
                root,
                viewport,
                "",
                None,
                HeaderOptions {
                    style: HeaderStyle::Navigation,
                    large_title: false,
                    on_left: Some(actions.on_back),
                    on_right: None,
                },
            )
        }) else {
            return None;
        };
        let wide = safe.w >= 240;
        let list_top = safe
            .y
            .max(list_header.height())
            .max(list_header.content_top());
        let button_y = if wide {
            safe.y + (list_header.height() - 48).max(0) / 2
        } else {
            list_top + 4
        };
        let list_rows_top = list_top + if wide { 8 } else { 56 };
        let home_title = unsafe {
            lv::label(
                root,
                b"\0",
                safe.x + 10,
                button_y + if wide { 5 } else { 8 },
                safe.w - if wide { 82 } else { 66 },
                38,
                Color::PrimaryText.resolve(),
                Font::Medium24,
            )
        };
        set_label(home_title, "卡片");
        text_button(
            root,
            safe.right() - 54,
            button_y + 4,
            if wide { 44 } else { 40 },
            "i",
            PANEL_MUTED,
            actions.on_about,
        );

        let detail = unsafe {
            lv::background(
                root,
                viewport.bounds().w,
                viewport.bounds().h,
                Color::Background.resolve(),
                0,
            )
        };
        if detail.is_null() {
            return None;
        }
        unsafe {
            lvx_object_align(detail, 1, 0, 0);
            lvx_set_hidden(detail, 1);
        }
        let Some(detail_header) = (unsafe {
            HeaderBar::new_for_viewport(
                root,
                viewport,
                "",
                None,
                HeaderOptions {
                    style: HeaderStyle::Right,
                    large_title: false,
                    on_left: Some(actions.on_back),
                    on_right: None,
                },
            )
        }) else {
            return None;
        };
        unsafe { lvx_set_hidden(detail_header.root(), 1) };
        let detail_header_top = safe
            .y
            .max(detail_header.height())
            .max(detail_header.content_top());
        let detail_top = detail_header_top + if wide { 0 } else { 52 };
        text_button(
            root,
            safe.right() - 54,
            if wide {
                button_y + 4
            } else {
                detail_header_top + 4
            },
            if wide { 44 } else { 40 },
            "删",
            DELETE,
            actions.on_delete,
        );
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

        let delete_overlay =
            unsafe { lv::background(detail, safe.w, safe.h, Color::Background.resolve(), 18) };
        if delete_overlay.is_null() {
            return None;
        }
        unsafe {
            lvx_object_align(delete_overlay, 1, safe.x, safe.y);
            lv::style(delete_overlay, lv::BG_OPA, 242);
            lvx_set_hidden(delete_overlay, 1);
        }
        let confirm_title = unsafe {
            lv::label(
                delete_overlay,
                b"\0",
                12,
                (safe.h / 2 - 116).max(8),
                safe.w - 24,
                36,
                WHITE,
                Font::Medium24,
            )
        };
        set_label(confirm_title, "确认删除此验证码？");
        let confirm_note = unsafe {
            lv::label(
                delete_overlay,
                b"\0",
                12,
                (safe.h / 2 - 74).max(44),
                safe.w - 24,
                56,
                MUTED,
                Font::Small24,
            )
        };
        set_label(confirm_note, "仅删除手环副本");
        let confirm_note_detail = unsafe {
            lv::label(
                delete_overlay,
                b"\0",
                12,
                (safe.h / 2 - 48).max(70),
                safe.w - 24,
                34,
                MUTED,
                Font::Small24,
            )
        };
        set_label(confirm_note_detail, "AstroBox 保留；下次同步可能恢复");
        text_button(
            delete_overlay,
            (safe.w - 72) / 2,
            safe.h - 168,
            72,
            "取消",
            PANEL_MUTED,
            actions.on_cancel_delete,
        );
        let slider_area = Rect::new(0, safe.h - 88, safe.w, 88);
        let slider = unsafe {
            Slider::create(
                delete_overlay,
                slider_area,
                aeris_ui::device::assets::STOP_FORE,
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

        let Some(about_header) = (unsafe {
            HeaderBar::new_for_viewport(
                root,
                viewport,
                "关于",
                None,
                HeaderOptions {
                    style: HeaderStyle::Right,
                    large_title: false,
                    on_left: Some(actions.on_back),
                    on_right: None,
                },
            )
        }) else {
            return None;
        };
        unsafe { lvx_set_hidden(about_header.root(), 1) };
        let about_top = safe
            .y
            .max(about_header.height())
            .max(about_header.content_top());
        let about = unsafe {
            page::scroll_in(
                root,
                Rect::new(
                    safe.x,
                    about_top,
                    safe.w,
                    (safe.bottom() - about_top).max(ROW_HEIGHT),
                ),
            )
        };
        if about.is_null() {
            return None;
        }
        unsafe { lvx_set_hidden(about, 1) };
        lv::style(about, 17, 18);
        for (index, (title, subtitle)) in [
            ("BandTOTP", "本地 TOTP 验证码"),
            ("支持格式", "otpauth · Google · Aegis · 2FAS"),
            ("本地保存", "密钥以明文保存在设备，不加密"),
            ("删除范围", "仅删手环副本；AstroBox 保留"),
        ]
        .into_iter()
        .enumerate()
        {
            let card = unsafe {
                cards::jump_card_in(
                    about,
                    Rect::new(
                        4,
                        index as i32 * (ROW_HEIGHT + ROW_GAP),
                        safe.w - 8,
                        ROW_HEIGHT,
                    ),
                    title,
                    subtitle,
                    JumpCardOptions {
                        card: CardOptions {
                            show_subtitle: true,
                            dimmed: false,
                        },
                        indicator: JumpIndicator::None,
                    },
                )
                .0
            };
            if card.is_null() {
                return None;
            }
        }
        let notice = unsafe {
            lv::label(
                root,
                b"\0",
                safe.x + 12,
                list_top + 22,
                safe.w - 24,
                72,
                MUTED,
                Font::Small24,
            )
        };
        let list = unsafe {
            page::scroll_in(
                root,
                Rect::new(
                    safe.x,
                    list_rows_top,
                    safe.w,
                    (safe.bottom() - list_rows_top).max(ROW_HEIGHT),
                ),
            )
        };
        if [
            home_title,
            notice,
            list,
            detail_brand,
            detail_account,
            detail_code,
            detail_remaining,
            detail_message,
            detail_track,
            detail_progress,
        ]
        .iter()
        .any(|object| object.is_null())
        {
            return None;
        }
        lv::style(list, 17, 18);
        Some(Self {
            root,
            list,
            detail,
            about,
            delete_overlay,
            list_header,
            detail_header: Some(detail_header),
            about_header: Some(about_header),
            notice,
            detail_brand,
            detail_account,
            detail_code,
            detail_remaining,
            detail_message,
            detail_track,
            detail_progress,
            slider,
            revision: u32::MAX,
            detail_index: None,
            view: View::List,
            on_select: actions.on_select,
            detail_progress_width: progress_width.max(1),
            last_seconds: u16::MAX,
            painted: false,
        })
    }

    pub fn update(
        &mut self,
        vault: &Vault,
        revision: u32,
        unix_ms: Option<u64>,
        storage_error: bool,
    ) {
        if self.revision != revision {
            if self.view == View::Detail {
                let _ = self.show_list();
            }
            self.rebuild(vault, revision);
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
        if self.view != View::Detail {
            return;
        }
        let Some(index) = self.detail_index else {
            return;
        };
        let Some(entry) = vault.get(index) else {
            return;
        };
        if let Some(now_ms) = unix_ms {
            paint_code(
                entry,
                now_ms,
                self.detail_code,
                self.detail_remaining,
                self.detail_track,
                self.detail_progress,
                &mut self.last_seconds,
                &mut self.painted,
                self.detail_progress_width,
            );
        } else {
            set_label(self.detail_code, "-- -- --");
            set_label(self.detail_remaining, "等待 AstroBox 时间同步");
        }
    }

    pub fn open_entry(&mut self, index: usize, entry: &Entry) -> bool {
        self.view = View::Detail;
        self.detail_index = Some(index);
        self.last_seconds = u16::MAX;
        self.painted = false;
        let company = brand::lookup(entry.issuer.as_str());
        set_label(self.detail_brand, display_issuer(entry, company.mark));
        set_label(self.detail_account, entry.account.as_str());
        set_label(self.detail_code, "-- -- --");
        set_label(self.detail_remaining, "");
        set_label(self.detail_message, "");
        unsafe {
            lvx_set_hidden(self.list, 1);
            lvx_set_hidden(self.notice, 1);
            lvx_set_hidden(self.detail, 0);
            lvx_set_hidden(self.about, 1);
            lvx_set_hidden(self.list_header.root(), 1);
            if let Some(header) = &self.detail_header {
                lvx_set_hidden(header.root(), 0);
            }
            if let Some(header) = &self.about_header {
                lvx_set_hidden(header.root(), 1);
            }
        }
        true
    }

    pub fn open_about(&mut self) {
        self.view = View::About;
        self.detail_index = None;
        unsafe {
            lvx_set_hidden(self.list, 1);
            lvx_set_hidden(self.notice, 1);
            lvx_set_hidden(self.detail, 1);
            lvx_set_hidden(self.about, 0);
            lvx_set_hidden(self.list_header.root(), 1);
            if let Some(header) = &self.detail_header {
                lvx_set_hidden(header.root(), 1);
            }
            if let Some(header) = &self.about_header {
                lvx_set_hidden(header.root(), 0);
            }
        }
    }

    pub fn show_list(&mut self) -> bool {
        if self.view == View::List {
            return false;
        }
        self.view = View::List;
        self.detail_index = None;
        self.cancel_delete();
        unsafe {
            lvx_set_hidden(self.detail, 1);
            lvx_set_hidden(self.about, 1);
            lvx_set_hidden(self.list, 0);
            lvx_set_hidden(self.list_header.root(), 0);
            if let Some(header) = &self.detail_header {
                lvx_set_hidden(header.root(), 1);
            }
            if let Some(header) = &self.about_header {
                lvx_set_hidden(header.root(), 1);
            }
        }
        true
    }

    pub fn request_delete(&self) {
        if self.view == View::Detail {
            unsafe { lvx_set_hidden(self.delete_overlay, 0) };
        }
    }

    pub fn drag_delete(&mut self, event: Obj) -> bool {
        self.slider.drag(event)
    }

    pub fn cancel_delete(&mut self) {
        unsafe { lvx_set_hidden(self.delete_overlay, 1) };
        self.slider.reset();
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
        unsafe { lvx_object_delete(self.root) };
    }

    fn rebuild(&mut self, vault: &Vault, revision: u32) {
        unsafe { lvx_object_delete(self.list) };
        let profile = device::display_profile();
        let safe = profile.viewport.content();
        let top = safe
            .y
            .max(self.list_header.height())
            .max(self.list_header.content_top());
        let wide = safe.w >= 240;
        let row_y = top + if wide { 8 } else { 56 };
        let visible_height = (safe.bottom() - row_y).max(ROW_HEIGHT);
        self.list =
            unsafe { page::scroll_in(self.root, Rect::new(safe.x, row_y, safe.w, visible_height)) };
        if self.list.is_null() {
            return;
        }
        lv::style(self.list, 17, 18);
        let width = safe.w - 8;
        if width <= 98 {
            self.revision = revision;
            return;
        }
        for (index, entry) in vault.iter().enumerate() {
            let y = index as i32 * (ROW_HEIGHT + ROW_GAP);
            let card = unsafe {
                cards::jump_card_in(
                    self.list,
                    Rect::new(4, y, width, ROW_HEIGHT),
                    "",
                    "",
                    JumpCardOptions {
                        card: CardOptions {
                            show_subtitle: false,
                            dimmed: false,
                        },
                        indicator: if wide {
                            JumpIndicator::Chevron
                        } else {
                            JumpIndicator::None
                        },
                    },
                )
                .0
            };
            if card.is_null() {
                break;
            }
            let company = brand::lookup(entry.issuer.as_str());
            if let Some(path) = company.logo_path {
                let logo = unsafe { lv::image(card, path, 12, 34) };
                if !logo.is_null() {
                    lv::bind(logo, self.on_select, index);
                } else {
                    self.brand_mark(card, company.mark, company.color, 12, 34, 30);
                }
            } else {
                self.brand_mark(card, company.mark, company.color, 12, 34, 30);
            }
            let title_x = if wide { 52 } else { 48 };
            let title_width = width - if wide { 128 } else { 64 };
            let title = unsafe {
                lv::label(
                    card,
                    b"\0",
                    title_x,
                    32,
                    title_width,
                    34,
                    WHITE,
                    Font::Medium24,
                )
            };
            set_label(title, display_issuer(entry, company.mark));
            unsafe { lvx_label_set_long_mode(title, 1) };
            lv::bind(card, self.on_select, index);
        }
        self.revision = revision;
    }

    fn brand_mark(&self, parent: Obj, mark: &str, color: u32, x: i32, y: i32, size: i32) {
        let circle = unsafe {
            lv::background(
                parent,
                size,
                size,
                if color == 0 { PANEL_MUTED } else { color },
                (size / 2) as u32,
            )
        };
        if !circle.is_null() {
            unsafe { lvx_object_align(circle, 1, x, y) };
            let label =
                unsafe { lv::label(circle, b"\0", 0, 2, size, size - 4, WHITE, Font::Small24) };
            set_label(label, mark);
        }
    }
}

pub fn apply_theme() {
    let colors = [
        Rgb::parse(b"#000000"),
        Rgb::parse(b"#F3FFF9"),
        Rgb::parse(b"#A8B8B1"),
        Rgb::parse(b"#00E3A4"),
    ];
    aeris_ui::theme::apply(ButtonTheme::Glass, colors);
}

fn text_button(parent: Obj, x: i32, y: i32, size: i32, text: &str, color: u32, callback: Callback) {
    let button = unsafe { lv::background(parent, size, size, color, (size / 2) as u32) };
    if button.is_null() {
        return;
    }
    unsafe { lvx_object_align(button, 1, x, y) };
    unsafe { lvx_object_add_flag(button, lv::CLICKABLE) };
    let label = unsafe { lv::label(button, b"\0", 0, 0, size, size, WHITE, Font::Medium24) };
    set_label(label, text);
    lv::bind(button, callback, 0);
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
    unix_ms: u64,
    code_label: Obj,
    countdown_label: Obj,
    track: Obj,
    progress: Obj,
    last_seconds: &mut u16,
    painted: &mut bool,
    progress_width: i32,
) {
    let period = u64::from(entry.period.max(1));
    let now = unix_ms / 1_000;
    let remaining = period - now % period;
    if !*painted || u16::try_from(remaining).ok() != Some(*last_seconds) {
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
        if !countdown_label.is_null() {
            unsafe { lvx_label_set_text(countdown_label, seconds.as_ptr()) };
        }
        if !track.is_null() && !progress.is_null() {
            let width =
                ((progress_width as u64 * (period - remaining) + period - 1) / period) as i32;
            unsafe { lvx_object_set_size(progress, width.max(1), 5) };
        }
        *last_seconds = remaining as u16;
        *painted = true;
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
