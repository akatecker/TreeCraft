//! Real family files for the tests. They are read where they are, never copied into the
//! project, and nothing of them is printed. Which ones is said outside the repository: one
//! path per line in `private/gedcom.txt` (ignored by git), or in `TREECRAFT_REAL_GED`,
//! separated by `:`. Without either these tests check nothing.

use std::path::PathBuf;

pub fn real_files() -> Vec<PathBuf> {
    let list = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/private/gedcom.txt")).unwrap_or_default();
    let more = std::env::var("TREECRAFT_REAL_GED").unwrap_or_default();
    let files: Vec<PathBuf> = list.lines().chain(more.split(':')).map(str::trim).filter(|p| !p.is_empty()).map(PathBuf::from).filter(|p| p.exists()).collect();
    if files.is_empty() {
        eprintln!("skipped: no real files are named");
    }
    files
}
