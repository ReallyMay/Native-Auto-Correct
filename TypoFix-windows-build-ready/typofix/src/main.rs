#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

mod engine;
mod profile;
mod emoji;
mod layout;
#[cfg(windows)]
mod focus;
#[cfg(windows)]
mod win;

fn main() {
    #[cfg(windows)]
    if let Err(e) = win::run() {
        win::fatal(&e.to_string());
    }
    #[cfg(not(windows))]
    eprintln!("Native Auto Correct runs on Windows only.");
}
