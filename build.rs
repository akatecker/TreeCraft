//! Icon and version for the Windows program; nothing to do elsewhere.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set("ProductName", "TreeCraft")
        .set("FileDescription", "TreeCraft")
        .set("CompanyName", "akatecker")
        .set("LegalCopyright", "© 2026 akatecker, GPL-3.0-or-later")
        .compile()
        .expect("the icon can be put into the program");
}
