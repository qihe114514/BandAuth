#![cfg_attr(all(feature = "device", target_os = "none"), no_std)]
#![deny(unsafe_op_in_unsafe_fn)]

#[cfg(all(feature = "device", not(target_arch = "wasm32")))]
mod band;
#[cfg(any(test, all(feature = "device", not(target_arch = "wasm32"))))]
mod services;
#[cfg(all(feature = "device", not(target_arch = "wasm32")))]
mod storage;

#[cfg(any(
    test,
    all(feature = "device", not(target_arch = "wasm32")),
    all(feature = "devbox", target_os = "emscripten")
))]
mod brand;
#[cfg(any(
    all(feature = "device", not(target_arch = "wasm32")),
    all(feature = "devbox", target_os = "emscripten")
))]
mod screen;

#[cfg(all(feature = "devbox", target_os = "emscripten"))]
mod browser;
#[cfg(all(feature = "devbox", target_os = "emscripten"))]
aeris_ui::devbox_app!(browser::start, before_assets = screen::apply_theme);

#[cfg(all(feature = "device", target_os = "none"))]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
