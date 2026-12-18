#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
include!("main.rs");
#[cfg(not(windows))]
fn main() {
    eprintln!("Use ./run.sh to launch the Windows UI from WSL.");
}
