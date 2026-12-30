//! Gaza AI Floating HUD (`Super+Space`) — 100% Native GTK4 / Libadwaita Command Bar & Speech-to-Speech Orb.

use std::os::raw::{c_char, c_int};
use std::process::ExitCode;

extern crate gaza_ai;

extern "C" {
    fn gaza_run_hud_window(argc: c_int, argv: *mut *mut c_char) -> c_int;
}

fn main() -> ExitCode {
    let status = unsafe { gaza_run_hud_window(0, std::ptr::null_mut()) };
    if status == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(status as u8)
    }
}
