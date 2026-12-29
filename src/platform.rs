//! The few things that differ between macOS and Windows.

use std::path::{Path, PathBuf};

/// Font files of the system: (regular, monospace, semibold, bold). A variable font (SF on
/// macOS) serves all weights; static fonts name their own files.
pub fn font_candidates() -> (Vec<PathBuf>, Vec<PathBuf>, Vec<PathBuf>, Vec<PathBuf>) {
    #[cfg(target_os = "macos")]
    {
        (vec!["/System/Library/Fonts/SFNS.ttf".into(), "/System/Library/Fonts/Helvetica.ttc".into()], vec!["/System/Library/Fonts/SFNSMono.ttf".into(), "/System/Library/Fonts/Menlo.ttc".into()], vec![], vec![])
    }
    #[cfg(windows)]
    {
        let fonts = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
        (vec![fonts.join("segoeui.ttf")], vec![fonts.join("CascadiaMono.ttf"), fonts.join("consola.ttf")], vec![fonts.join("seguisb.ttf")], vec![fonts.join("segoeuib.ttf")])
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        (vec![], vec![], vec![], vec![])
    }
}

/// Fonts asked for characters the regular font does not have: names in Hebrew, Arabic,
/// Chinese, Japanese, … letters, and symbols. Those that are missing are left out.
pub fn fallback_fonts() -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        ["SFHebrew.ttf", "SFArabic.ttf", "Supplemental/Arial Unicode.ttf", "Apple Symbols.ttf"].iter().map(|f| Path::new("/System/Library/Fonts").join(f)).collect()
    }
    #[cfg(windows)]
    {
        let fonts = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
        ["seguisym.ttf", "msyh.ttc", "YuGothR.ttc", "malgun.ttf"].iter().map(|f| fonts.join(f)).collect()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        vec![]
    }
}

/// Opens a file or folder with the program the system uses for it.
pub fn open_path(path: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut c = std::process::Command::new("open");
        c.arg(path);
        c
    };
    #[cfg(windows)]
    let mut command = {
        let mut c = std::process::Command::new("explorer");
        c.arg(path);
        c
    };
    #[cfg(not(any(target_os = "macos", windows)))]
    let mut command = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path);
        c
    };
    command.spawn().map(|_| ())
}

/// Name of the system's file manager, for button texts.
pub const FILE_MANAGER: &str = if cfg!(target_os = "macos") { "Finder" } else { "Explorer" };
