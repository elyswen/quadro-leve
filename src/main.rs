#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(any(windows, test))]
mod core;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod win;
#[cfg(windows)]
fn main() -> eframe::Result {
    ui::run()
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Quadro Leve: a interface e os ajustes precisam do Windows.");
}
