//! GazaOS Welcome — 100% Native GTK4 / Libadwaita Desktop Application (NOT a webpage).

use std::env;
use std::os::raw::{c_char, c_int};
use std::process::ExitCode;

use gaza_ai::ffi::gaza_get_welcome_autostart;

extern "C" {
    fn gaza_run_welcome_window(argc: c_int, argv: *mut *mut c_char) -> c_int;
}

fn main() -> ExitCode {
    let is_autostart = env::args().any(|a| a == "--autostart");
    if is_autostart && gaza_get_welcome_autostart() == 0 {
        return ExitCode::SUCCESS;
    }

    // Pass argc=0 so custom flags like --autostart are not rejected by GApplication.
    let status = unsafe { gaza_run_welcome_window(0, std::ptr::null_mut()) };
    if status == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(status as u8)
    }
}
