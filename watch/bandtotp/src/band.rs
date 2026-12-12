use aeris_ui::device::{self, assets, lv, lv::Obj, page};
use bandtotp_core::{
    sync::{SyncReceiver, TRANSACTION_TIMEOUT_MS},
    MAX_UNIX_MS, MIN_UNIX_MS,
};
use canopus_abi::{
    AppEntryV1, CanopusContext, CanopusTimeObj, ContextV1, ModuleDescriptorV1, StatusWriterV1,
    ABI_MAJOR, ABI_MINOR, CONNECT_BINARY, CONNECT_DATA_MAX, FLAG_APP_UNREGISTER_REBOOT_REQUIRED,
    FLAG_HAS_NATIVE_APP, FLAG_NATIVE_APP_STANDALONE, FLAG_REGISTERS_LAUNCHER_ENTRY,
    FLAG_REQUIRES_UI_DISPATCHER, SVC_CONNECT, SVC_FS, SVC_LAUNCHER, SVC_TIME,
};
use canopus_runtime::{connect, fs};
use canopus_target_private::{activity_finish, firmware_page_descriptor, lvx_event_get_user_data};
use core::{
    cell::RefCell,
    ffi::c_void,
    mem::size_of,
    ptr::{addr_of_mut, null, null_mut},
};

use crate::{
    screen::{self, Screen, ScreenActions},
    services::services_has,
    storage,
};

const TICK_MS: u32 = 250;
const APP_NAME: &core::ffi::CStr = c"BandAuth";
const LAUNCHER_ICON: &str = "launcher-icon-v2.bin";
const LAUNCHER_ICON_PATH: &core::ffi::CStr = c"/data/canopus/m.bandtotp/launcher-icon-v2.bin";

struct Clock {
    last: Option<u32>,
    millis: u64,
}

impl Clock {
    const fn new() -> Self {
        Self {
            last: None,
            millis: 0,
        }
    }

    fn observe(&mut self, ticks: u32) -> u64 {
        if let Some(last) = self.last.replace(ticks) {
            self.millis += u64::from(ticks.wrapping_sub(last));
        }
        self.millis
    }
}

struct State {
    context: *const ContextV1,
    page: *mut firmware_page_descriptor,
    screen: Option<Screen>,
    timer: i32,
    expiry_timer: i32,
    visible: bool,
    registered: bool,
    storage_error: bool,
    clock: Clock,
    receiver: SyncReceiver,
}

impl State {
    const fn new() -> Self {
        Self {
            context: null(),
            page: null_mut(),
            screen: None,
            timer: -1,
            expiry_timer: -1,
            visible: false,
            registered: false,
            storage_error: false,
            clock: Clock::new(),
            receiver: SyncReceiver::new(),
        }
    }

    fn render(&mut self, time: &CanopusTimeObj) {
        if !self.visible || self.context.is_null() {
            return;
        }
        let monotonic = self
            .clock
            .observe(unsafe { (time.monotonic_ms)(self.context) });
        let unix_ms = self.receiver.unix_ms(monotonic).or_else(|| {
            let realtime = unsafe { (time.realtime_ms)(self.context) };
            (MIN_UNIX_MS..MAX_UNIX_MS)
                .contains(&realtime)
                .then_some(realtime)
        });
        if let Some(screen) = &mut self.screen {
            screen.update(
                self.receiver.vault(),
                self.receiver.revision(),
                unix_ms,
                self.storage_error,
            );
        }
    }
}

struct UiOwner(RefCell<State>);

/// The Supervisor dispatches module callbacks, Connect delivery, and timers on
/// the same UI owner required by the native page callbacks.
unsafe impl Sync for UiOwner {}

static STATE: UiOwner = UiOwner(RefCell::new(State::new()));
static mut DESCRIPTOR: firmware_page_descriptor = unsafe { core::mem::zeroed() };

fn with_state<T>(action: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE
        .0
        .try_borrow_mut()
        .ok()
        .map(|mut state| action(&mut state))
}

fn time(ctx: *const ContextV1) -> Option<&'static CanopusTimeObj> {
    if !unsafe { services_has(ctx, SVC_TIME, 1) } {
        return None;
    }
    unsafe { (*ctx.cast::<CanopusContext>()).time.as_ref() }
}

extern "C" fn prepare(ctx: *const ContextV1) -> i32 {
    if time(ctx).is_none() || !unsafe { services_has(ctx, SVC_FS, 1) } {
        return -38;
    }
    0
}

extern "C" fn activate(ctx: *const ContextV1) -> i32 {
    let Some(time) = time(ctx) else { return -38 };
    let context = ctx.cast::<CanopusContext>();
    let sync_available = unsafe { services_has(ctx, SVC_CONNECT, 1) };
    with_state(|state| {
        if !state.context.is_null() {
            return -16;
        }
        let timer = unsafe { (time.timer_create)(ctx, TICK_MS, 1, tick, null_mut()) };
        if timer < 0 {
            return timer;
        }
        let expiry_timer = if sync_available {
            let expiry_timer = unsafe {
                (time.timer_create)(
                    ctx,
                    TRANSACTION_TIMEOUT_MS as u32,
                    0,
                    expire_sync,
                    null_mut(),
                )
            };
            if expiry_timer < 0 {
                unsafe { (time.timer_destroy)(ctx, timer) };
                return expiry_timer;
            }
            expiry_timer
        } else {
            -1
        };
        state.receiver.reset_session();
        state.storage_error = !state
            .receiver
            .load(|vault| storage::load(context, vault).is_ok());
        state.context = ctx;
        state.timer = timer;
        state.expiry_timer = expiry_timer;
        state.clock = Clock::new();
        if sync_available {
            if let Err(error) = connect::listen(context, receive, null_mut()) {
                state.context = null();
                state.timer = -1;
                state.expiry_timer = -1;
                unsafe {
                    (time.timer_destroy)(ctx, timer);
                    (time.timer_destroy)(ctx, expiry_timer);
                }
                return error;
            }
        }
        // The Supervisor can activate a module without calling prepare.
        unsafe { device::set_context(context) };
        screen::apply_theme();
        0
    })
    .unwrap_or(-16)
}

extern "C" fn query(writer: *mut StatusWriterV1) -> i32 {
    let Some(writer) = (unsafe { writer.as_mut() }) else {
        return -1;
    };
    if !unsafe { canopus_runtime::status_put_u32(writer, u32::from_le_bytes(*b"BATH")) } {
        return -1;
    }
    canopus_runtime::status_writer_publish(writer);
    0
}

#[no_mangle]
pub extern "C" fn canopus_mod_stop(ctx: *const ContextV1) -> i32 {
    let timers = with_state(|state| {
        if state.screen.is_some() {
            Screen::stop_animations();
        }
        state.context = null();
        state.visible = false;
        state.page = null_mut();
        state.screen = None;
        unsafe { device::set_context(null()) };
        state.receiver.reset_session();
        [
            core::mem::replace(&mut state.timer, -1),
            core::mem::replace(&mut state.expiry_timer, -1),
        ]
    })
    .unwrap_or([-1; 2]);
    if unsafe { services_has(ctx, SVC_CONNECT, 1) } {
        let _ = connect::unlisten(ctx.cast());
    }
    if let Some(time) = time(ctx) {
        for timer in timers.into_iter().filter(|timer| *timer >= 0) {
            unsafe { (time.timer_destroy)(ctx, timer) };
        }
    }
    0
}

unsafe extern "C" fn receive(
    ctx: *const ContextV1,
    kind: u32,
    data: *const c_void,
    len: u32,
    _user: *mut c_void,
) {
    if kind != CONNECT_BINARY || data.is_null() || len == 0 || len > CONNECT_DATA_MAX {
        return;
    }
    let Some(time) = time(ctx) else { return };
    let input = unsafe { core::slice::from_raw_parts(data.cast::<u8>(), len as usize) };
    let ack = with_state(|state| {
        if state.context != ctx {
            return None;
        }
        let monotonic = state.clock.observe(unsafe { (time.monotonic_ms)(ctx) });
        let revision = state.receiver.revision();
        let previous_activity = state.receiver.transaction_activity_ms();
        let reply = state.receiver.receive(input, monotonic, |vault| {
            storage::save(ctx.cast(), vault).is_ok()
        });
        let activity = state.receiver.transaction_activity_ms();
        if activity != previous_activity {
            if activity.is_some() {
                if unsafe { services_has(ctx, SVC_TIME, 2) } {
                    let _ = unsafe { (time.timer_set_background)(ctx, state.expiry_timer, 1) };
                }
                let _ = unsafe { (time.timer_start)(ctx, state.expiry_timer) };
            } else {
                let _ = unsafe { (time.timer_stop)(ctx, state.expiry_timer) };
            }
        }
        if state.receiver.revision() != revision {
            state.storage_error = false;
            state.render(time);
        }
        reply
    })
    .flatten();
    if let Some(ack) = ack {
        let _ = connect::send_binary(ctx.cast(), &ack);
    }
}

unsafe extern "C" fn expire_sync(ctx: *const ContextV1, timer: i32, _user: *mut c_void) {
    let Some(time) = time(ctx) else { return };
    let _ = with_state(|state| {
        if state.context == ctx && state.expiry_timer == timer {
            let monotonic = state.clock.observe(unsafe { (time.monotonic_ms)(ctx) });
            state.receiver.expire(monotonic);
        }
    });
}

unsafe extern "C" fn tick(ctx: *const ContextV1, timer: i32, _user: *mut c_void) {
    let Some(time) = time(ctx) else { return };
    let _ = with_state(|state| {
        if state.context == ctx && state.timer == timer {
            state.render(time);
        }
    });
}

extern "C" fn create(page: *mut firmware_page_descriptor, parent: Obj, _data: Obj) -> i32 {
    if page.is_null() || parent.is_null() {
        return -22;
    }
    with_state(|state| {
        let Some(time) = time(state.context) else {
            return show_startup_error(parent, "时间服务不可用\0".as_bytes());
        };
        if !state.registered || state.screen.is_some() {
            return -16;
        }
        if !assets::ensure() {
            return show_startup_error(parent, "界面资源初始化失败\0".as_bytes());
        }
        // BandAuth uses firmware labels. Aeris also falls back to one for the clock.
        let Some(screen) = Screen::mount(
            parent,
            ScreenActions {
                on_back: close,
                on_select: open_entry,
                on_about: open_about,
                on_build_info: open_build_info,
                on_delete: request_delete,
                on_delete_drag: delete_drag,
                on_cancel_delete: cancel_delete,
            },
        ) else {
            return show_startup_error(parent, "界面创建失败\0".as_bytes());
        };
        let result = unsafe { (time.timer_start)(state.context, state.timer) };
        if result != 0 {
            screen.remove();
            return show_startup_error(parent, "验证码定时器启动失败\0".as_bytes());
        }
        state.page = page;
        state.screen = Some(screen);
        state.visible = true;
        state.render(time);
        0
    })
    .unwrap_or(-16)
}

fn show_startup_error(parent: Obj, message: &[u8]) -> i32 {
    let viewport = device::display_profile().viewport;
    let root = unsafe { page::screen_in(parent, viewport) };
    if root.is_null() {
        return -5;
    }
    let safe = viewport.content();
    let label = unsafe {
        lv::label(
            root,
            message,
            safe.x + 8,
            safe.center_y() - 16,
            safe.w - 16,
            64,
            0xFFFFFF,
            lv::Font::Medium24,
        )
    };
    if label.is_null() {
        return -5;
    }
    0
}

extern "C" fn resume(page: *mut firmware_page_descriptor) -> i32 {
    with_state(|state| {
        if state.page != page || state.screen.is_none() || state.visible {
            return 0;
        }
        let Some(time) = time(state.context) else {
            return -38;
        };
        let result = unsafe { (time.timer_start)(state.context, state.timer) };
        if result == 0 {
            state.visible = true;
            state.render(time);
        }
        result
    })
    .unwrap_or(-16)
}

extern "C" fn pause(page: *mut firmware_page_descriptor) -> i32 {
    with_state(|state| {
        if state.page == page && state.visible {
            Screen::settle_animations();
            state.visible = false;
            if let Some(time) = time(state.context) {
                let _ = unsafe { (time.timer_stop)(state.context, state.timer) };
            }
        }
    });
    0
}

extern "C" fn destroy(page: *mut firmware_page_descriptor) -> i32 {
    pause(page);
    with_state(|state| {
        if state.page == page {
            Screen::stop_animations();
            state.screen = None;
            state.page = null_mut();
        }
    });
    0
}

extern "C" fn signal(_page: *mut firmware_page_descriptor, _event: u32, _payload: Obj) -> i32 {
    0
}

extern "C" fn close(_event: Obj) {
    let page = with_state(|state| {
        if state.screen.as_mut().is_some_and(Screen::back) {
            null_mut()
        } else {
            state.page
        }
    });
    if let Some(page) = page.filter(|page| !page.is_null()) {
        unsafe { activity_finish(page) };
    }
}

extern "C" fn open_entry(event: Obj) {
    let index = unsafe { lvx_event_get_user_data(event) };
    with_state(|state| {
        if let (Some(screen), Some(entry)) = (&mut state.screen, state.receiver.vault().get(index))
        {
            if screen.open_entry(index, entry) {
                if let Some(time) = time(state.context) {
                    state.render(time);
                }
            }
        }
    });
}

extern "C" fn open_about(_event: Obj) {
    let _ = with_state(|state| {
        if let Some(screen) = &mut state.screen {
            screen.open_about();
        }
    });
}

extern "C" fn open_build_info(_event: Obj) {
    let _ = with_state(|state| {
        if let Some(screen) = &mut state.screen {
            screen.open_build_info();
        }
    });
}

extern "C" fn request_delete(_event: Obj) {
    let _ = with_state(|state| {
        if let Some(screen) = &mut state.screen {
            screen.request_delete();
        }
    });
}

extern "C" fn cancel_delete(_event: Obj) {
    let _ = with_state(|state| {
        if let Some(screen) = &mut state.screen {
            screen.cancel_delete();
        }
    });
}

extern "C" fn delete_drag(event: Obj) {
    let _ = with_state(|state| {
        let confirmed = state
            .screen
            .as_mut()
            .is_some_and(|screen| screen.drag_delete(event));
        if !confirmed {
            return;
        }
        let Some(index) = state.screen.as_ref().and_then(Screen::delete_target) else {
            return;
        };
        let context = state.context.cast::<CanopusContext>();
        if state
            .receiver
            .remove_entry(index, |vault| storage::save(context, vault).is_ok())
        {
            state.storage_error = false;
            if let Some(screen) = &mut state.screen {
                let _ = screen.show_list();
            }
            if let Some(time) = time(state.context) {
                state.render(time);
            }
        } else if let Some(screen) = &mut state.screen {
            screen.delete_failed();
        }
    });
}

extern "C" fn publish(ctx: *const ContextV1, stage: u32) -> i32 {
    with_state(|state| match stage {
        1 if !state.registered => {
            if !unsafe { services_has(ctx, SVC_LAUNCHER, 1) } {
                return -38;
            }
            let Some(launcher) = (unsafe { (*ctx.cast::<CanopusContext>()).launcher.as_ref() })
            else {
                return -38;
            };
            let page = addr_of_mut!(DESCRIPTOR);
            unsafe {
                (*page).page_name = c"bandtotp_home".as_ptr().cast_mut().cast();
                (*page).on_signal = signal as *const () as Obj;
                (*page).on_create = create as *const () as Obj;
                (*page).on_resume = resume as *const () as Obj;
                (*page).on_pause = pause as *const () as Obj;
                (*page).on_ui_destroy = destroy as *const () as Obj;
            }
            let pages = [page.cast::<c_void>()];
            let icon = include_bytes!("../assets/bandtotp-mark-large.bin");
            if let Err(error) = fs::write_all(ctx.cast(), LAUNCHER_ICON, icon) {
                return error;
            }
            if !fs::stat(ctx.cast(), LAUNCHER_ICON).is_ok_and(|stat| stat.size == icon.len() as _) {
                return -5;
            }
            let entry = AppEntryV1 {
                struct_size: size_of::<AppEntryV1>() as u32,
                label: APP_NAME.as_ptr(),
                icon: LAUNCHER_ICON_PATH.as_ptr(),
                pages: pages.as_ptr(),
                page_count: pages.len() as u32,
            };
            let result = unsafe { (launcher.register_app)(ctx, &entry) };
            if result < 0 {
                return result;
            }
            state.registered = true;
            0
        }
        1 => 0,
        2 if state.registered => 0,
        _ => -22,
    })
    .unwrap_or(-16)
}

const fn pack<const N: usize>(source: &[u8]) -> [u8; N] {
    let mut output = [0; N];
    let mut index = 0;
    while index < source.len() && index < N {
        output[index] = source[index];
        index += 1;
    }
    output
}

#[no_mangle]
pub static canopus_module_descriptor: ModuleDescriptorV1 = ModuleDescriptorV1 {
    struct_size: size_of::<ModuleDescriptorV1>() as u32,
    abi_major: ABI_MAJOR,
    abi_minor: ABI_MINOR,
    flags: FLAG_HAS_NATIVE_APP
        | FLAG_NATIVE_APP_STANDALONE
        | FLAG_REGISTERS_LAUNCHER_ENTRY
        | FLAG_REQUIRES_UI_DISPATCHER
        | FLAG_APP_UNREGISTER_REBOOT_REQUIRED,
    module_id: pack(b"bandtotp"),
    module_version: pack(env!("CARGO_PKG_VERSION").as_bytes()),
    build_id: pack(concat!("bandauth-", env!("CARGO_PKG_VERSION")).as_bytes()),
    target_id: pack(canopus_target_private::SELECTED_TARGET_ID.as_bytes()),
    prepare: Some(prepare),
    activate: Some(activate),
    deactivate: Some(canopus_mod_stop),
    stop: Some(canopus_mod_stop),
    query: Some(query),
    publish_native_app: None,
    publish_native_app_stage: Some(publish),
};
