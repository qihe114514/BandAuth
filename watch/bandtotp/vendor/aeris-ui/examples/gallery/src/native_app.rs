//! 展厅固件页面注册与生命周期。

use core::{
    ffi::c_void,
    ptr::{addr_of, addr_of_mut, null_mut},
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};

use aeris_ui::device::{self, assets, lv::Obj, router::SystemRoutes};
use canopus_abi::{AppEntryV1, ContextV1};
use canopus_runtime::launcher;
use canopus_target_private::{activity_finish, activity_navigate, firmware_page_descriptor};

use crate::{
    app_assets, confirmation_demo,
    navigation::{Pages, HOME, INPUTS, INPUTS_MODE},
    APP_NAME,
};

const NAMES: [&[u8]; 2] = [b"aeris_gallery\0", b"aeris_gallery_inputs\0"];
static APP_ID: AtomicU32 = AtomicU32::new(0);
static READY: AtomicBool = AtomicBool::new(false);
static mut PAGES: [firmware_page_descriptor; NAMES.len()] = unsafe { core::mem::zeroed() };
static mut LIVE: [*mut firmware_page_descriptor; NAMES.len()] = [null_mut(); NAMES.len()];
static mut ROUTERS: [Pages; NAMES.len()] = [const { Pages::new() }; NAMES.len()];
static mut FOREGROUND: *mut firmware_page_descriptor = null_mut();

pub fn app_id() -> u32 {
    APP_ID.load(Ordering::Acquire)
}

pub unsafe fn install_stage(ctx: *const ContextV1, stage: u32) -> Result<(), i32> {
    match stage {
        1 if app_id() == 0 => {
            let pages = core::ptr::addr_of_mut!(PAGES).cast::<firmware_page_descriptor>();
            let entries: [Obj; NAMES.len()] = core::array::from_fn(|index| unsafe {
                let page = pages.add(index);
                (*page).page_name = NAMES[index].as_ptr() as Obj;
                (*page).page_id = index as u16;
                (*page).on_signal = signal as *const () as Obj;
                (*page).on_create = create as *const () as Obj;
                (*page).on_resume = resume as *const () as Obj;
                (*page).on_pause = pause as *const () as Obj;
                (*page).on_ui_destroy = destroy as *const () as Obj;
                #[cfg(feature = "target-xiaomi-band-10-pro-3-101-043")]
                device::router::firmware_back::install(page, system_back);
                page.cast()
            });
            let icon = if app_assets::ensure_icon() {
                app_assets::APPICON.as_ptr().cast()
            } else {
                core::ptr::null()
            };
            let entry = AppEntryV1 {
                struct_size: core::mem::size_of::<AppEntryV1>() as u32,
                label: APP_NAME.as_ptr(),
                icon,
                pages: entries.as_ptr(),
                page_count: entries.len() as u32,
            };
            let id = unsafe { launcher::register_app(ctx.cast(), &entry) }?;
            APP_ID.store(u32::from(id), Ordering::Release);
            Ok(())
        }
        1 => Ok(()),
        2 if app_id() != 0 => {
            READY.store(true, Ordering::Release);
            Ok(())
        }
        2 => Err(-1),
        _ => Err(-22),
    }
}

pub extern "C" fn open_inputs(_event: Obj) {
    if let Some(router) = unsafe { foreground_router() } {
        let _ = router.push(INPUTS, INPUTS_MODE);
    }
}

pub extern "C" fn back(_event: Obj) {
    if let Some(router) = unsafe { foreground_router() } {
        let _ = router.pop();
    }
}

fn router(index: usize) -> *mut Pages {
    unsafe { addr_of_mut!(ROUTERS).cast::<Pages>().add(index) }
}

unsafe fn foreground_router() -> Option<&'static mut Pages> {
    let index = id(unsafe { FOREGROUND });
    (index < NAMES.len()).then(|| unsafe { &mut *router(index) })
}

unsafe fn push_system(_: Obj, route: u16) -> i32 {
    if !READY.load(Ordering::Acquire) || usize::from(route) >= NAMES.len() {
        return -1;
    }
    unsafe { activity_navigate((app_id() << 16) | u32::from(route), 0, 0, 0) }
}

unsafe fn pop_system(context: Obj) -> i32 {
    let index = context as usize;
    let page = unsafe { (*addr_of!(LIVE))[index] };
    if page.is_null() {
        return -1;
    }
    unsafe { activity_finish(page) }
}

#[cfg(feature = "target-xiaomi-band-10-pro-3-101-043")]
extern "C" fn system_back(page: *mut firmware_page_descriptor, payload: *const u8) -> i32 {
    if page != unsafe { FOREGROUND }
        || !unsafe { device::router::firmware_back::completed(payload) }
    {
        return 0;
    }
    unsafe { foreground_router() }.map_or(0, |router| i32::from(router.system_back()))
}

fn id(page: *mut firmware_page_descriptor) -> usize {
    if page.is_null() {
        usize::MAX
    } else {
        usize::from(unsafe { (*page).page_id })
    }
}

extern "C" fn signal(
    _page: *mut firmware_page_descriptor,
    _event: u32,
    _payload: *mut c_void,
) -> i32 {
    0
}

extern "C" fn create(page: *mut firmware_page_descriptor, root: Obj, _data: Obj) -> i32 {
    let index = id(page);
    if root.is_null() || index >= NAMES.len() || !assets::ensure() {
        return -1;
    }
    assets::ensure_fonts();
    let route = match index as u16 {
        id if id == HOME.id && assets::ensure_files(confirmation_demo::ASSETS) => HOME,
        id if id == INPUTS.id => INPUTS,
        _ => return -1,
    };
    let system = SystemRoutes {
        context: index as Obj,
        push: push_system,
        pop: pop_system,
    };
    if unsafe {
        Pages::mount(
            router(index),
            root,
            device::display_profile().viewport,
            route,
            Some(system),
        )
    }
    .is_err()
    {
        return -1;
    }
    unsafe {
        (*addr_of_mut!(LIVE))[index] = page;
        FOREGROUND = page;
    }
    0
}

extern "C" fn resume(page: *mut firmware_page_descriptor) -> i32 {
    let index = id(page);
    if index >= NAMES.len() {
        return -1;
    }
    unsafe {
        (*addr_of_mut!(LIVE))[index] = page;
        FOREGROUND = page;
        (&mut *router(index)).resume();
    }
    0
}

extern "C" fn pause(page: *mut firmware_page_descriptor) -> i32 {
    let index = id(page);
    if index >= NAMES.len() {
        return -1;
    }
    unsafe {
        if FOREGROUND == page {
            FOREGROUND = null_mut();
        }
        (&mut *router(index)).pause();
    }
    0
}

extern "C" fn destroy(page: *mut firmware_page_descriptor) -> i32 {
    let index = id(page);
    if index >= NAMES.len() {
        return -1;
    }
    unsafe {
        if FOREGROUND == page {
            FOREGROUND = null_mut();
        }
        (*addr_of_mut!(LIVE))[index] = null_mut();
        (&mut *router(index)).destroy();
    }
    0
}
