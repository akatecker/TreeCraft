// No console window next to the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(message) = treecraft::ui::run() {
        eprintln!("TreeCraft: {message}");
        std::process::exit(1);
    }
}
