// No console window next to the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `treecraft mcp`, `call` and `tools` work without a window.
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if let Some(code) = treecraft::cli::run(&args) {
        std::process::exit(code);
    }
    if let Err(message) = treecraft::ui::run() {
        eprintln!("TreeCraft: {message}");
        std::process::exit(1);
    }
}
