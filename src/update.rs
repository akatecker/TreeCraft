//! New versions of the program from the releases on GitHub.
//!
//! The question to GitHub holds nothing but the name of the program and its version. A new
//! version is loaded and put in the place of the old one only when the user says so. It is
//! taken only over HTTPS and only if its SHA-256 is the one GitHub names for the file.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::i18n::{t, tf};

/// Answers with the newest release.
pub const SERVER: &str = "https://api.github.com/repos/akatecker/TreeCraft/releases/latest";
/// The same for people.
pub const PAGE: &str = "https://github.com/akatecker/TreeCraft/releases/latest";
/// Where the files of a release are.
const FILES: &str = "https://github.com/akatecker/TreeCraft/releases/download/";
/// How the name of the file for this system ends.
const PACKAGE: &str = if cfg!(target_os = "macos") { "-macOS.zip" } else { "-Windows-x64.zip" };
const MAX_SIZE: u64 = 300 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// What is new, as text.
    pub notes: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

fn numbers(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.trim().trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let out = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(out)
}

/// Whether the first version is newer. Test versions (`1.0.0-beta`) never are.
pub fn newer(version: &str, than: &str) -> bool {
    numbers(version).zip(numbers(than)).is_some_and(|(a, b)| a > b)
}

fn local(url: &str) -> bool {
    ["http://127.0.0.1:", "http://localhost:"].iter().any(|l| url.starts_with(l))
}

/// Reads the answer of the server. `None` if it names no newer version.
fn read(json: &str, server: &str, current: &str) -> Result<Option<Release>, String> {
    let answer: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let text = |v: &serde_json::Value, key: &str| v[key].as_str().unwrap_or_default().to_string();
    let version = text(&answer, "tag_name").trim_start_matches('v').to_string();
    if numbers(&version).is_none() {
        return Err("tag_name".into());
    }
    if !newer(&version, current) {
        return Ok(None);
    }
    // The page for this system may still be on its way.
    let Some(file) = answer["assets"].as_array().into_iter().flatten().find(|a| text(a, "name").ends_with(PACKAGE)) else { return Ok(None) };
    let (url, digest) = (text(file, "browser_download_url"), text(file, "digest"));
    if !(url.starts_with(FILES) || local(server) && local(&url)) {
        return Err(format!("browser_download_url: {url}"));
    }
    let sha256 = digest.strip_prefix("sha256:").filter(|d| d.len() == 64).ok_or("digest")?.to_ascii_lowercase();
    // The lines of the change log are wrapped; here the window does that.
    let notes = text(&answer, "body").replace("\r\n", "\n").replace("**", "").replace('`', "").replace("\n  ", " ").trim().to_string();
    Ok(Some(Release { version, notes, url, sha256, size: file["size"].as_u64().unwrap_or(0) }))
}

fn agent(server: &str, seconds: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(seconds)))
        .https_only(!local(server))
        .user_agent(concat!("TreeCraft/", env!("CARGO_PKG_VERSION")))
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build())
        .build()
        .into()
}

/// Asks for the newest version. `None` if this is the newest one.
pub fn check(server: &str) -> Result<Option<Release>, String> {
    let failed = |e: String| tf!("Die Suche nach einer neuen Version hat nicht geklappt: {e}");
    let mut response = agent(server, 20).get(server).call().map_err(|e| failed(e.to_string()))?;
    let json = response.body_mut().with_config().limit(4 * 1024 * 1024).read_to_string().map_err(|e| failed(e.to_string()))?;
    read(&json, server, env!("CARGO_PKG_VERSION")).map_err(failed)
}

/// Loads the package into this file. `loaded` counts the bytes.
fn download(release: &Release, file: &Path, loaded: &AtomicU64) -> Result<(), String> {
    use sha2::Digest;
    use std::io::Write;
    let failed = |e: String| tf!("Die neue Version konnte nicht geladen werden: {e}");
    let response = agent(&release.url, 1800).get(&release.url).call().map_err(|e| failed(e.to_string()))?;
    let mut body = response.into_body().into_reader().take(MAX_SIZE);
    let mut out = std::fs::File::create(file).map_err(|e| failed(e.to_string()))?;
    let (mut sum, mut buffer) = (sha2::Sha256::new(), vec![0; 64 * 1024]);
    loop {
        let n = body.read(&mut buffer).map_err(|e| failed(e.to_string()))?;
        if n == 0 {
            break;
        }
        sum.update(&buffer[..n]);
        out.write_all(&buffer[..n]).map_err(|e| failed(e.to_string()))?;
        loaded.fetch_add(n as u64, Ordering::Relaxed);
    }
    let sum: String = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if sum != release.sha256 {
        return Err(failed(t!("Die Datei ist nicht so angekommen, wie sie veröffentlicht wurde.").into()));
    }
    Ok(())
}

/// The finished program this one was started from: the `.app` on macOS, the `.exe` on
/// Windows. `None` for a program built by hand; that one is left alone.
pub fn installed() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    if cfg!(target_os = "macos") {
        program.ancestors().nth(3).filter(|p| p.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf)
    } else if cfg!(windows) {
        program.parent()?.join("Lizenzen").is_dir().then_some(program)
    } else {
        None
    }
}

/// Loads the new version and puts it in the place of `program`. The old one stays if
/// anything goes wrong.
pub fn install(release: &Release, program: &Path, loaded: &AtomicU64) -> Result<(), String> {
    // macOS starts a program from the downloads folder out of a place nobody can write to.
    if program.components().any(|c| c.as_os_str() == "AppTranslocation") {
        return Err(t!("Verschiebe TreeCraft zuerst in den Ordner „Programme“ und starte es von dort. Dann klappt das Update.").into());
    }
    let folder = program.parent().ok_or("folder")?;
    // Beside the program, so that the new one only has to be renamed.
    let work = folder.join(format!(".treecraft-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir(&work).map_err(|e| tf!("In den Ordner {} lässt sich nichts schreiben: {e}", folder.display()))?;
    let result = (|| {
        let package = work.join("package.zip");
        download(release, &package, loaded)?;
        let unpacked = work.join("new");
        std::fs::create_dir(&unpacked).map_err(|e| e.to_string())?;
        unpack(&package, &unpacked)?;
        replace(&unpacked, program, &work)
    })();
    let _ = std::fs::remove_dir_all(&work);
    result.map_err(|e: String| tf!("Das Update hat nicht geklappt, TreeCraft bleibt, wie es ist. {e}"))
}

fn run(command: &mut std::process::Command) -> Result<(), String> {
    #[cfg(windows)]
    {
        // No black window for a moment.
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().map_err(|e| format!("{}: {e}", command.get_program().to_string_lossy()))?;
    if output.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&output.stderr).trim().to_string()) }
}

#[cfg(target_os = "macos")]
fn unpack(package: &Path, to: &Path) -> Result<(), String> {
    run(std::process::Command::new("/usr/bin/ditto").arg("-x").arg("-k").arg(package).arg(to))
}

/// Windows has had `tar` since version 10; it reads ZIP files too.
#[cfg(not(target_os = "macos"))]
fn unpack(package: &Path, to: &Path) -> Result<(), String> {
    let tar = std::env::var_os("SystemRoot").map_or_else(|| "tar".into(), |w| PathBuf::from(w).join("System32").join("tar.exe"));
    run(std::process::Command::new(tar).arg("-xf").arg(package).arg("-C").arg(to))
}

/// Exchanges two files or folders; the old one comes back if the new one cannot be moved.
fn exchange(new: &Path, place: &Path, old: &Path) -> Result<(), String> {
    std::fs::rename(place, old).map_err(|e| e.to_string())?;
    std::fs::rename(new, place).map_err(|e| {
        let _ = std::fs::rename(old, place);
        e.to_string()
    })
}

#[cfg(target_os = "macos")]
fn replace(unpacked: &Path, program: &Path, work: &Path) -> Result<(), String> {
    let new = unpacked.join("TreeCraft.app");
    run(std::process::Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict"]).arg(&new))?;
    exchange(&new, program, &work.join("old.app"))
}

#[cfg(not(target_os = "macos"))]
fn replace(unpacked: &Path, program: &Path, _work: &Path) -> Result<(), String> {
    let folder = std::fs::read_dir(unpacked).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).find(|p| p.is_dir()).ok_or("ZIP")?;
    let new = folder.join("TreeCraft.exe");
    if !new.is_file() {
        return Err("TreeCraft.exe".into());
    }
    // A program that runs cannot be deleted, but renamed. It goes at the next start.
    let old = (0..100).map(|n| program.with_extension(format!("{n}.alt"))).find(|p| !p.exists() || std::fs::remove_file(p).is_ok()).ok_or("alt")?;
    exchange(&new, program, &old)?;
    // The papers beside it; the program does without them.
    let place = program.parent().unwrap_or(program);
    copy_all(&folder, place);
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn copy_all(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).into_iter().flatten().flatten() {
        let (path, target) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() {
            let _ = std::fs::create_dir_all(&target);
            copy_all(&path, &target);
        } else {
            let _ = std::fs::copy(&path, &target);
        }
    }
}

/// Removes what an earlier update could not remove because it was running.
pub fn clean_up(program: &Path) {
    if cfg!(target_os = "macos") {
        return;
    }
    for n in 0..100 {
        let old = program.with_extension(format!("{n}.alt"));
        if !old.exists() {
            break;
        }
        let _ = std::fs::remove_file(old);
    }
}

/// Starts the program that is in this place now.
pub fn start(program: &Path) -> std::io::Result<()> {
    let mut command = if cfg!(target_os = "macos") {
        let mut open = std::process::Command::new("/usr/bin/open");
        open.arg("-n").arg(program);
        open
    } else {
        std::process::Command::new(program)
    };
    command.spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    #[test]
    fn versions_are_compared_by_number() {
        assert!(newer("0.10.0", "0.9.9") && newer("v1.0.0", "0.99.0") && newer("0.6.1", "0.6.0"));
        assert!(!newer("0.6.0", "0.6.0") && !newer("0.5.9", "0.6.0"));
        for odd in ["", "x", "1", "1.0", "1.0.0.0", "1.0.0-beta", "9999999999999999999999.0.0"] {
            assert!(!newer(odd, "0.0.1"), "{odd}");
        }
    }

    fn answer(version: &str, url: &str, sha256: &str) -> String {
        serde_json::json!({"tag_name": version, "body": "- **Neu:** dies\r\n  und das\n- `mehr`", "assets": [
            {"name": "Quelle.zip", "browser_download_url": "https://example.org/x", "digest": "sha256:00"},
            {"name": format!("TreeCraft-9.0.0{PACKAGE}"), "size": 7, "browser_download_url": url, "digest": format!("sha256:{sha256}")},
        ]}).to_string()
    }

    #[test]
    fn the_answer_of_github_is_read() {
        let (url, sum) = (format!("{FILES}v9.0.0/x.zip"), "AB".repeat(32));
        let release = read(&answer("v9.0.0", &url, &sum), SERVER, "0.6.0").unwrap().unwrap();
        assert_eq!((release.version.as_str(), release.size, release.sha256.as_str()), ("9.0.0", 7, "ab".repeat(32).as_str()));
        assert_eq!(release.notes, "- Neu: dies und das\n- mehr");
        assert_eq!(read(&answer("v0.6.0", &url, &sum), SERVER, "0.6.0"), Ok(None));
        assert_eq!(read(r#"{"tag_name": "v9.0.0", "assets": []}"#, SERVER, "0.6.0"), Ok(None), "nothing for this system");
        // Never from somewhere else, never without the sum.
        for bad in ["http://github.com/akatecker/TreeCraft/releases/download/x", "https://example.org/x.zip", "http://127.0.0.1:1/x"] {
            assert!(read(&answer("v9.0.0", bad, &sum), SERVER, "0.6.0").is_err(), "{bad}");
        }
        assert!(read(&answer("v9.0.0", &url, "ab"), SERVER, "0.6.0").is_err());
        assert!(read("{}", SERVER, "0.6.0").is_err() && read("<html>", SERVER, "0.6.0").is_err());
    }

    /// Answers every question with these bytes.
    fn serve(bytes: Vec<u8>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/x", listener.local_addr().unwrap());
        std::thread::spawn(move || for stream in listener.incoming().flatten() {
            let mut lines = BufReader::new(&stream).lines();
            while lines.next().is_some_and(|l| l.is_ok_and(|l| !l.is_empty())) {}
            let _ = write!(&stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", bytes.len()).and_then(|()| (&stream).write_all(&bytes));
        });
        address
    }

    fn sum(bytes: &[u8]) -> String {
        use sha2::Digest;
        sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
    }

    fn release(bytes: Vec<u8>) -> Release {
        Release { version: "9.0.0".into(), notes: String::new(), sha256: sum(&bytes), size: bytes.len() as u64, url: serve(bytes) }
    }

    /// A program that says `text`, the way it is packed for this system; the path of the
    /// program, and of the file in it that holds the text.
    fn program(folder: &Path, text: &str) -> (PathBuf, PathBuf) {
        if cfg!(target_os = "macos") {
            let app = folder.join("TreeCraft.app");
            let binary = app.join("Contents/MacOS/TreeCraft");
            std::fs::create_dir_all(binary.parent().unwrap()).unwrap();
            std::fs::copy("/usr/bin/true", &binary).unwrap();
            std::fs::write(app.join("Contents/Info.plist"), "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>CFBundleExecutable</key><string>TreeCraft</string><key>CFBundleIdentifier</key><string>test</string></dict></plist>").unwrap();
            let words = app.join("Contents/Resources/text");
            std::fs::create_dir_all(words.parent().unwrap()).unwrap();
            std::fs::write(&words, text).unwrap();
            run(std::process::Command::new("/usr/bin/codesign").args(["--force", "--sign", "-"]).arg(&app)).unwrap();
            (app, words)
        } else {
            std::fs::create_dir_all(folder).unwrap();
            let exe = folder.join("TreeCraft.exe");
            std::fs::write(&exe, text).unwrap();
            (exe.clone(), exe)
        }
    }

    #[cfg(any(target_os = "macos", windows))]
    fn pack(dir: &Path, text: &str) -> Vec<u8> {
        let (folder, zip) = (dir.join("TreeCraft-9.0.0"), dir.join("p.zip"));
        let (app, _) = program(&folder, text);
        if cfg!(target_os = "macos") {
            run(std::process::Command::new("/usr/bin/ditto").args(["-c", "-k", "--keepParent"]).arg(&app).arg(&zip)).unwrap();
        } else {
            let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join("tar.exe");
            run(std::process::Command::new(tar).arg("-acf").arg(&zip).arg("-C").arg(dir).arg("TreeCraft-9.0.0")).unwrap();
        }
        std::fs::read(zip).unwrap()
    }

    #[test]
    #[cfg(any(target_os = "macos", windows))]
    fn the_new_version_takes_the_place_of_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let package = pack(&dir.path().join("made"), "new");
        let place = dir.path().join("Programme mit Lücke");
        let (app, words) = program(&place, "old");
        let loaded = AtomicU64::new(0);
        let release = release(package.clone());
        install(&release, &app, &loaded).unwrap();
        assert_eq!(std::fs::read_to_string(&words).unwrap(), "new");
        assert_eq!(loaded.load(Ordering::Relaxed), package.len() as u64);
        clean_up(&app);
        assert_eq!(std::fs::read_dir(&place).unwrap().count(), 1, "nothing is left over");
    }

    #[test]
    #[cfg(any(target_os = "macos", windows))]
    fn the_old_version_stays_if_something_is_wrong() {
        let dir = tempfile::tempdir().unwrap();
        let (app, words) = program(&dir.path().join("p"), "old");
        let good = release(pack(&dir.path().join("made"), "new"));
        let cases = [
            ("another file", Release { sha256: "0".repeat(64), ..good.clone() }),
            ("no ZIP", release(b"<html>".to_vec())),
            ("nobody there", Release { url: "http://127.0.0.1:1/x".into(), ..good }),
        ];
        for (what, release) in cases {
            assert!(install(&release, &app, &AtomicU64::new(0)).is_err(), "{what}");
            assert_eq!(std::fs::read_to_string(&words).unwrap(), "old", "{what}");
            assert_eq!(std::fs::read_dir(app.parent().unwrap()).unwrap().count(), 1, "{what}");
        }
    }

    #[test]
    fn the_server_is_asked() {
        let address = serve(answer("v9.0.0", "http://127.0.0.1:9/x.zip", &"ab".repeat(32)).into_bytes());
        assert_eq!(check(&address).unwrap().unwrap().version, "9.0.0");
        assert!(check("http://127.0.0.1:1/x").is_err());
        assert!(agent(SERVER, 5).get("http://127.0.0.1:1/x").call().unwrap_err().to_string().to_lowercase().contains("https"), "only HTTPS");
        assert_eq!(installed(), None, "a program built by hand is left alone");
    }
}
