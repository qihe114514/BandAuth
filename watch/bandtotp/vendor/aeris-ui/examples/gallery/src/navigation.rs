use aeris_ui::device::{
    dialog,
    router::{Route, RouteMode, Router, SwipeBack},
};

use crate::{gallery, inputs};

pub type Pages = Router<4>;

pub const INPUTS_MODE: RouteMode = RouteMode::Custom(SwipeBack::Interactive);

pub const HOME: Route = Route {
    id: 0,
    mount: gallery::create,
    pause: |_| {
        dialog::hide_confirm();
        gallery::pause();
    },
    resume: |_| {},
    destroy: |_| {
        dialog::stop();
        gallery::destroy();
    },
};

pub const INPUTS: Route = Route {
    id: 1,
    mount: inputs::create,
    pause: |_| inputs::pause(),
    resume: |_| {},
    destroy: |_| inputs::destroy(),
};
