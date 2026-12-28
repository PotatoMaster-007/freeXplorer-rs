//! The small program the window starts with `pkexec` to have one disk opened for it, see
//! `fx_platform::helper`. It is not meant to be run by hand, and does nothing on other systems.
#![forbid(unsafe_code)]

use std::process::ExitCode;

#[cfg(target_os = "linux")]
fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    fx_platform::helper::serve(&args)
}

#[cfg(not(target_os = "linux"))]
fn run() -> Result<(), String> {
    Err("this program is only used on Linux".into())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("freexplorer-rs-helper: {why}");
            ExitCode::FAILURE
        }
    }
}
