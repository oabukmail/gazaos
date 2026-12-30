//! Gaza AI Settings — 100% Native GTK4 / Libadwaita System Preferences App (NOT a webpage).

use std::os::raw::{c_char, c_int};
use std::process::ExitCode;

// Ensure Rust FFI symbols from gaza_ai::ffi are linked into the final binary.
extern crate gaza_ai;

extern "C" {
    fn gaza_run_settings_window(argc: c_int, argv: *mut *mut c_char) -> c_int;
}

fn main() -> ExitCode {
    let status = unsafe { gaza_run_settings_window(0, std::ptr::null_mut()) };
    if status == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(status as u8)
    }
}
