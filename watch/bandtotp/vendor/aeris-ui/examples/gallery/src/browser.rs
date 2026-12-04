use core::ptr::{addr_of_mut, null_mut};

use aeris_ui::device::{self, assets, lv::Obj, router::SystemRoutes};
use canopus_target_private::lvx_set_hidden;

use crate::{
    confirmation_demo,
    navigation::{Pages, HOME, INPUTS, INPUTS_MODE},
};

static mut HOME_PAGE: Pages = Pages::new();
static mut INPUTS_PAGE: Pages = Pages::new();
static mut HOST: Obj = null_mut();

pub fn start(host: Obj) -> bool {
    if !assets::ensure_files(confirmation_demo::ASSETS) {
        return false;
    }
    unsafe {
        HOST = host;
        Pages::mount(
            addr_of_mut!(HOME_PAGE),
            host,
            device::display_profile().viewport,
            HOME,
            Some(system_routes()),
        )
        .is_ok()
    }
}

pub extern "C" fn open_inputs(_: Obj) {
    unsafe {
        let _ = (&mut *addr_of_mut!(HOME_PAGE)).push(INPUTS, INPUTS_MODE);
    }
}

pub extern "C" fn back(_: Obj) {
    unsafe {
        let system_page = &mut *addr_of_mut!(INPUTS_PAGE);
        let active = if system_page.root().is_null() {
            &mut *addr_of_mut!(HOME_PAGE)
        } else {
            system_page
        };
        let _ = active.pop();
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn aeris_devbox_back() {
    back(null_mut());
}

fn system_routes() -> SystemRoutes {
    SystemRoutes {
        context: null_mut(),
        push: show_inputs,
        pop: show_home,
    }
}

// DevBox preserves its simulated page stack. Firmware drives the system
// transition when this example is built for a watch.
unsafe fn show_inputs(_: Obj, route: u16) -> i32 {
    if route != INPUTS.id {
        return -1;
    }
    unsafe {
        if Pages::mount(
            addr_of_mut!(INPUTS_PAGE),
            HOST,
            device::display_profile().viewport,
            INPUTS,
            Some(system_routes()),
        )
        .is_err()
        {
            return -1;
        }
        let home = &mut *addr_of_mut!(HOME_PAGE);
        home.pause();
        lvx_set_hidden(home.root(), 1);
    }
    0
}

unsafe fn show_home(_: Obj) -> i32 {
    unsafe {
        let inputs = &mut *addr_of_mut!(INPUTS_PAGE);
        if inputs.root().is_null() {
            return -1;
        }
        inputs.destroy();
        let home = &mut *addr_of_mut!(HOME_PAGE);
        lvx_set_hidden(home.root(), 0);
        home.resume();
    }
    0
}
