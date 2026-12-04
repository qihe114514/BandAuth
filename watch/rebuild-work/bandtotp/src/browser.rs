use aeris_ui::devbox::bindings::{gallery_asset, lvx_event_get_user_data, lvx_timer_create, Obj};
use bandtotp_core::{Algorithm, Entry, Vault};
use core::{cell::RefCell, ffi::c_void, ptr::null_mut};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{
    brand,
    screen::{Screen, ScreenActions, ABOUT_GLOW, APP_MARK, DELETE_ICON, INFO_ICON, LARGE_APP_MARK},
};

const TICK_MS: u32 = 250;

struct Preview {
    screen: Screen,
    vault: Vault,
    revision: u32,
}

thread_local! {
    static PREVIEW: RefCell<Option<Preview>> = const { RefCell::new(None) };
}

unsafe extern "C" {
    fn malloc(size: usize) -> *mut c_void;
    fn free(pointer: *mut c_void);
}

pub fn start(root: Obj) -> bool {
    if root.is_null() || PREVIEW.with(|preview| preview.borrow().is_some()) {
        return false;
    }
    if !brand::for_each_devbox_logo(register_bitmap)
        || !register_bitmap(b"edge-11.bin", include_bytes!("../assets/edge-11.bin"))
        || !register_bitmap(
            b"edge-10pro.bin",
            include_bytes!("../assets/edge-10pro.bin"),
        )
        || !register_bitmap(b"edge-rw6.bin", include_bytes!("../assets/edge-rw6.bin"))
        || !register_bitmap(
            b"home-footer-fade.bin",
            include_bytes!("../assets/home-footer-fade.bin"),
        )
        || !register_bitmap(
            &APP_MARK[..APP_MARK.len() - 1],
            include_bytes!("../assets/bandtotp-mark.bin"),
        )
        || !register_bitmap(
            &LARGE_APP_MARK[..LARGE_APP_MARK.len() - 1],
            include_bytes!("../assets/bandtotp-mark-large.bin"),
        )
        || !register_bitmap(
            &ABOUT_GLOW[..ABOUT_GLOW.len() - 1],
            include_bytes!("../assets/about-glow.bin"),
        )
        || !register_bitmap(
            b"about-scroll-fades.bin",
            include_bytes!("../assets/about-scroll-fades.bin"),
        )
        || !register_bitmap(
            &INFO_ICON[..INFO_ICON.len() - 1],
            include_bytes!("../assets/info.bin"),
        )
        || !register_bitmap(
            &DELETE_ICON[..DELETE_ICON.len() - 1],
            include_bytes!("../assets/trash-2.bin"),
        )
    {
        return false;
    }
    let Some(vault) = demo_vault() else {
        return false;
    };
    let Some(mut screen) = Screen::mount(
        root,
        ScreenActions {
            on_back,
            on_select,
            on_about,
            on_build_info,
            on_delete,
            on_delete_drag,
            on_cancel_delete,
        },
    ) else {
        return false;
    };
    screen.update(&vault, 1, unix_ms(), false);
    if unsafe { lvx_timer_create(tick, TICK_MS, null_mut()) }.is_null() {
        screen.remove();
        return false;
    }
    PREVIEW.with(|preview| {
        *preview.borrow_mut() = Some(Preview {
            screen,
            vault,
            revision: 1,
        });
    });
    true
}

fn register_bitmap(name: &'static [u8], bitmap: &'static [u8]) -> bool {
    let data = unsafe { malloc(bitmap.len()).cast::<u8>() };
    if data.is_null() {
        return false;
    }
    unsafe { data.copy_from_nonoverlapping(bitmap.as_ptr(), bitmap.len()) };
    let registered = unsafe { gallery_asset(name.as_ptr(), name.len(), data, bitmap.len()) };
    if !registered {
        unsafe { free(data.cast()) };
    }
    registered
}

extern "C" fn tick(_timer: Obj) {
    PREVIEW.with(|preview| {
        if let Some(preview) = preview.borrow_mut().as_mut() {
            preview
                .screen
                .update(&preview.vault, preview.revision, unix_ms(), false);
        }
    });
}

extern "C" fn on_select(event: Obj) {
    let index = unsafe { lvx_event_get_user_data(event) };
    PREVIEW.with(|preview| {
        if let Some(preview) = preview.borrow_mut().as_mut() {
            if let Some(entry) = preview.vault.get(index) {
                preview.screen.open_entry(index, entry);
                preview
                    .screen
                    .update(&preview.vault, preview.revision, unix_ms(), false);
            }
        }
    });
}

extern "C" fn on_about(_event: Obj) {
    PREVIEW.with(|preview| {
        if let Some(preview) = preview.borrow_mut().as_mut() {
            preview.screen.open_about();
        }
    });
}

extern "C" fn on_build_info(_event: Obj) {
    PREVIEW.with(|preview| {
        if let Some(preview) = preview.borrow_mut().as_mut() {
            preview.screen.open_build_info();
        }
    });
}

extern "C" fn on_delete(_event: Obj) {
    PREVIEW.with(|preview| {
        if let Some(preview) = preview.borrow_mut().as_mut() {
            preview.screen.request_delete();
        }
    });
}

extern "C" fn on_cancel_delete(_event: Obj) {
    PREVIEW.with(|preview| {
        if let Some(preview) = preview.borrow_mut().as_mut() {
            preview.screen.cancel_delete();
        }
    });
}

extern "C" fn on_delete_drag(event: Obj) {
    PREVIEW.with(|preview| {
        let mut preview = preview.borrow_mut();
        let Some(preview) = preview.as_mut() else {
            return;
        };
        if !preview.screen.drag_delete(event) {
            return;
        }
        if let Some(index) = preview.screen.delete_target() {
            let _ = preview.vault.remove(index);
            preview.revision = preview.revision.wrapping_add(1);
            let _ = preview.screen.show_list();
            preview
                .screen
                .update(&preview.vault, preview.revision, unix_ms(), false);
        }
    });
}

extern "C" fn on_back(_event: Obj) {
    PREVIEW.with(|preview| {
        if let Some(preview) = preview.borrow_mut().as_mut() {
            preview.screen.back();
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn aeris_devbox_back() {
    on_back(null_mut());
}

fn unix_ms() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis()
        .try_into()
        .ok()
}

fn demo_vault() -> Option<Vault> {
    let mut vault = Vault::new();
    for (issuer, account, secret, algorithm, digits) in [
        (
            "GitHub",
            "demo@example.com",
            b"12345678901234567890".as_slice(),
            Algorithm::Sha1,
            6,
        ),
        (
            "雨云",
            "demo@outlook.com",
            b"12345678901234567890123456789012".as_slice(),
            Algorithm::Sha256,
            6,
        ),
        (
            "Google",
            "demo@gmail.com",
            b"12345678901234567890123456789012".as_slice(),
            Algorithm::Sha256,
            8,
        ),
        (
            "Steam",
            "demo-user",
            b"12345678901234567890".as_slice(),
            Algorithm::Steam,
            5,
        ),
    ] {
        vault
            .push(demo_entry(issuer, account, secret, algorithm, digits)?)
            .ok()?;
    }
    Some(vault)
}

fn demo_entry(
    issuer: &str,
    account: &str,
    secret: &[u8],
    algorithm: Algorithm,
    digits: u8,
) -> Option<Entry> {
    use heapless::{String, Vec};

    let mut entry = Entry {
        issuer: String::new(),
        account: String::new(),
        secret: Vec::new(),
        algorithm,
        digits,
        period: 30,
    };
    entry.issuer.push_str(issuer).ok()?;
    entry.account.push_str(account).ok()?;
    entry.secret.extend_from_slice(secret).ok()?;
    Some(entry)
}
