use core::ptr::{addr_of_mut, null_mut};

use aeris_ui::{
    device::{
        display_profile,
        header::RouteTitle,
        lv::Obj,
        page::{self, ButtonOptions},
        router::{Route, RouteError, RouteLayers, RouteMode, Router, SwipeBack, SystemRoutes},
    },
    geometry::Rect,
};

aeris_ui::devbox_app!(start);

type Pages = Router<3>;
type Event = extern "C" fn(Obj);
static mut HOME: Pages = Pages::new();
static mut SYSTEM: Pages = Pages::new();
static mut HOST: Obj = null_mut();
const CUSTOM: RouteMode = RouteMode::Custom(SwipeBack::Interactive);

const fn route(id: u16, mount: unsafe fn(RouteLayers) -> Result<Option<RouteTitle>, i32>) -> Route {
    Route {
        id,
        mount,
        pause: |_| {},
        resume: |_| {},
        destroy: |_| {},
    }
}

const ROOT: Route = route(0, home);
const LOCAL: Route = route(1, local);
const HOSTED: Route = route(2, hosted);
const CHILD: Route = route(3, child);
const FAILED: Route = route(4, failed);
const REPLACEMENT: Route = route(5, replacement);

fn start(parent: Obj) -> bool {
    unsafe {
        HOST = parent;
        mount(addr_of_mut!(HOME), ROOT).is_ok()
    }
}

unsafe fn mount(router: *mut Pages, route: Route) -> Result<(), RouteError> {
    let system = SystemRoutes {
        context: null_mut(),
        push: enter_system,
        pop: exit_system,
    };
    unsafe {
        Pages::mount(
            router,
            HOST,
            display_profile().viewport,
            route,
            Some(system),
        )
    }
}

unsafe fn enter_system(_: Obj, id: u16) -> i32 {
    if id != HOSTED.id {
        return -23;
    }
    unsafe {
        if mount(addr_of_mut!(SYSTEM), HOSTED).is_err() {
            return -1;
        }
        let previous = &mut *addr_of_mut!(HOME);
        previous.pause();
        aeris_ui::lvx_set_hidden(previous.root(), 1);
    }
    0
}

unsafe fn exit_system(_: Obj) -> i32 {
    unsafe {
        (&mut *addr_of_mut!(SYSTEM)).destroy();
        let previous = &mut *addr_of_mut!(HOME);
        aeris_ui::lvx_set_hidden(previous.root(), 0);
        previous.resume();
    }
    0
}

fn buttons(layers: RouteLayers, items: &[(&str, Event)]) {
    let width = display_profile().viewport.bounds().w;
    for (index, (label, event)) in items.iter().copied().enumerate() {
        unsafe {
            page::button_with_options(
                layers.body,
                Rect::new(12, 70 + index as i32 * 90, width - 24, 76),
                label,
                event,
                0,
                ButtonOptions::default(),
            );
        }
    }
}

unsafe fn home(layers: RouteLayers) -> Result<Option<RouteTitle>, i32> {
    buttons(
        layers,
        &[
            ("Fail mount", fail_mount),
            ("Fail system", fail_system),
            ("Open local", open_local),
            ("Destroy during push", destroy_mid_push),
        ],
    );
    Ok(None)
}

unsafe fn local(layers: RouteLayers) -> Result<Option<RouteTitle>, i32> {
    buttons(
        layers,
        &[("Open system", open_system), ("Back from local", pop_home)],
    );
    Ok(None)
}

unsafe fn hosted(layers: RouteLayers) -> Result<Option<RouteTitle>, i32> {
    buttons(
        layers,
        &[
            ("Open nested", open_nested),
            ("Back from system", pop_system),
        ],
    );
    Ok(None)
}

unsafe fn child(layers: RouteLayers) -> Result<Option<RouteTitle>, i32> {
    buttons(layers, &[("Back from nested", pop_system)]);
    Ok(None)
}

unsafe fn failed(layers: RouteLayers) -> Result<Option<RouteTitle>, i32> {
    buttons(layers, &[("Uncommitted", noop)]);
    Err(-17)
}

unsafe fn replacement(layers: RouteLayers) -> Result<Option<RouteTitle>, i32> {
    buttons(layers, &[("Remounted", noop)]);
    Ok(None)
}

extern "C" fn fail_mount(_: Obj) {
    unsafe { (&mut *addr_of_mut!(HOME)).push(FAILED, CUSTOM).unwrap() };
}

extern "C" fn fail_system(_: Obj) {
    let root = unsafe { &mut *addr_of_mut!(HOME) };
    assert_eq!(root.take_error(), Some(RouteError::Mount(-17)));
    root.push(FAILED, RouteMode::System).unwrap();
}

extern "C" fn open_local(_: Obj) {
    let root = unsafe { &mut *addr_of_mut!(HOME) };
    assert_eq!(root.take_error(), Some(RouteError::System(-23)));
    root.push(LOCAL, CUSTOM).unwrap();
}

extern "C" fn open_system(_: Obj) {
    unsafe {
        (&mut *addr_of_mut!(HOME))
            .push(HOSTED, RouteMode::System)
            .unwrap()
    };
}

extern "C" fn open_nested(_: Obj) {
    unsafe { (&mut *addr_of_mut!(SYSTEM)).push(CHILD, CUSTOM).unwrap() };
}

extern "C" fn pop_home(_: Obj) {
    unsafe {
        let _ = (&mut *addr_of_mut!(HOME)).pop();
    }
}

extern "C" fn pop_system(_: Obj) {
    unsafe {
        let _ = (&mut *addr_of_mut!(SYSTEM)).pop();
    }
}

extern "C" fn destroy_mid_push(_: Obj) {
    unsafe {
        (&mut *addr_of_mut!(HOME)).push(LOCAL, CUSTOM).unwrap();
        assert!(!aeris_ui::lvx_timer_create(remount, 70, null_mut()).is_null());
    }
}

extern "C" fn remount(timer: Obj) {
    unsafe {
        aeris_ui::lvx_timer_delete(timer);
        (&mut *addr_of_mut!(HOME)).destroy();
        mount(addr_of_mut!(HOME), REPLACEMENT).unwrap();
    }
}

extern "C" fn noop(_: Obj) {}
