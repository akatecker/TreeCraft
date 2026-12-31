//! What an AI program needs to work with TreeCraft: the command of the MCP server, ready to be
//! pasted. Only Claude Code can be set up from here, by its own command and when the user
//! says so; TreeCraft itself writes nothing into the settings of other programs.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use crate::i18n::{t, tf};

/// The guide for working with an AI.
pub const GUIDE: &str = "https://github.com/akatecker/TreeCraft/blob/main/docs/Ahnenforschung-mit-KI.md";

/// The command that starts the MCP server.
#[derive(Clone, PartialEq, Debug)]
pub struct Command {
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl Command {
    /// `tree` limits the AI to one tree; `data` is the folder of the database if it is not
    /// the usual one.
    pub fn new(program: PathBuf, read_only: bool, tree: Option<&str>, data: Option<&Path>) -> Command {
        let mut args = vec!["mcp".to_string()];
        if read_only {
            args.push("--read-only".into());
        }
        if let Some(tree) = tree {
            args.extend(["--tree".into(), tree.into()]);
        }
        if let Some(data) = data {
            args.extend(["--data".into(), data.display().to_string()]);
        }
        Command { program, args }
    }

    /// The program for a field that takes nothing else.
    pub fn program_text(&self) -> String {
        self.program.display().to_string()
    }

    /// The arguments in one line.
    pub fn args_text(&self) -> String {
        self.args.iter().map(|a| quoted(a, cfg!(windows))).collect::<Vec<_>>().join(" ")
    }

    /// The line for the terminal that makes TreeCraft known to Claude Code in all folders.
    /// (PowerShell keeps a bare "--" to itself; in quotes it is passed on.)
    pub fn claude_code(&self) -> String {
        format!("claude mcp add --scope user treecraft {} {} {}", if cfg!(windows) { "\"--\"" } else { "--" }, quoted(&self.program_text(), cfg!(windows)), self.args_text())
    }

    /// Makes TreeCraft known to Claude Code in all folders, with its own command `claude`. An
    /// entry of that name is replaced.
    pub fn set_up(&self, claude: &Path) -> Result<(), String> {
        let mut add: Vec<String> = ["mcp", "add", "--scope", "user", "treecraft", "--"].map(String::from).to_vec();
        add.push(self.program_text());
        add.extend(self.args.iter().cloned());
        let Err(why) = run(claude, &add) else { return Ok(()) };
        // It refuses a name it knows already. If there is nothing to remove, that was not it.
        let remove = ["mcp", "remove", "--scope", "user", "treecraft"].map(String::from);
        if run(claude, &remove).is_err() {
            return Err(why);
        }
        run(claude, &add)
    }

    /// The entry for the settings file of Claude Desktop, which many programs understand.
    pub fn json(&self) -> String {
        format!("{:#}", serde_json::json!({ "mcpServers": { "treecraft": { "command": self.program_text(), "args": self.args } } }))
    }
}

/// How long Claude Code may take for one command.
const PATIENCE: Duration = Duration::from_secs(30);

fn run(claude: &Path, args: &[String]) -> Result<(), String> {
    let refused = |why: &str| tf!("Claude Code hat das nicht angenommen: {}", why.trim());
    let mut command = std::process::Command::new(claude);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // Started from the Finder a program knows few folders; a `claude` from npm needs its `node`.
    let known = std::env::var_os("PATH").unwrap_or_default();
    let folders = claude.parent().map(Path::to_path_buf).into_iter().chain(std::env::split_paths(&known)).chain(["/opt/homebrew/bin".into(), "/usr/local/bin".into()]);
    if let Ok(path) = std::env::join_paths(folders) {
        command.env("PATH", path);
    }
    if let Some(home) = home() {
        command.current_dir(home);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(|e| refused(&e.to_string()))?;
    let start = Instant::now();
    while child.try_wait().map_err(|e| refused(&e.to_string()))?.is_none() {
        if start.elapsed() > PATIENCE {
            let _ = child.kill();
            let _ = child.wait();
            return Err(t!("Claude Code antwortet nicht.").into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let out = child.wait_with_output().map_err(|e| refused(&e.to_string()))?;
    if out.status.success() {
        return Ok(());
    }
    let said = if out.stderr.iter().all(u8::is_ascii_whitespace) { out.stdout } else { out.stderr };
    Err(refused(&String::from_utf8_lossy(&said).chars().take(400).collect::<String>()))
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).filter(|p| p.is_dir())
}

/// The program of Claude Code: in the folders of the system or where its installers put it.
pub fn find_claude() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    claude_in(std::env::split_paths(&path).collect(), home().as_deref())
}

fn claude_in(mut folders: Vec<PathBuf>, home: Option<&Path>) -> Option<PathBuf> {
    if let Some(home) = home {
        folders.extend([".local/bin", ".claude/local", "AppData/Roaming/npm", ".npm-global/bin", ".volta/bin", ".bun/bin"].map(|f| home.join(f)));
        // One folder for each version of node, the newest last.
        let mut nodes: Vec<PathBuf> = std::fs::read_dir(home.join(".nvm/versions/node")).into_iter().flatten().flatten().map(|e| e.path().join("bin")).collect();
        nodes.sort();
        folders.extend(nodes.into_iter().rev());
    }
    if cfg!(unix) {
        folders.extend(["/opt/homebrew/bin".into(), "/usr/local/bin".into()]);
    }
    let names: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };
    folders.iter().filter(|f| f.is_absolute()).flat_map(|f| names.iter().map(move |n| f.join(n))).find(|p| p.is_file())
}

/// A word for the command line, in quotes if it needs them.
fn quoted(word: &str, windows: bool) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./:=+,@".contains(c) || (windows && c == '\\');
    if !word.is_empty() && word.chars().all(plain) {
        word.to_string()
    } else if windows {
        format!("\"{}\"", word.replace('"', "\\\""))
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

/// macOS starts a program that was loaded from the internet and not yet moved from a place
/// that is gone after the next start; its path is of no use to others.
pub fn is_temporary(program: &Path) -> bool {
    program.components().any(|c| c.as_os_str() == "AppTranslocation")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_can_be_pasted() {
        let command = Command::new("/Applications/TreeCraft.app/Contents/MacOS/TreeCraft".into(), false, None, None);
        assert_eq!(command.claude_code().replace("\"--\"", "--"), "claude mcp add --scope user treecraft -- /Applications/TreeCraft.app/Contents/MacOS/TreeCraft mcp");
        let command = Command::new("/x/TreeCraft".into(), true, Some("Forschung"), Some(Path::new("/daten")));
        assert_eq!(command.args, ["mcp", "--read-only", "--tree", "Forschung", "--data", "/daten"]);
        let json: serde_json::Value = serde_json::from_str(&command.json()).unwrap();
        assert_eq!(json["mcpServers"]["treecraft"]["command"], "/x/TreeCraft");
        assert_eq!(json["mcpServers"]["treecraft"]["args"][3], "Forschung");
    }

    #[test]
    fn words_with_blanks_and_quotes_stay_one_word() {
        assert_eq!(quoted("/Meine Programme/TreeCraft", false), "'/Meine Programme/TreeCraft'");
        assert_eq!(quoted("Eva's $HOME", false), "'Eva'\\''s $HOME'");
        assert_eq!(quoted("", false), "''");
        assert_eq!(quoted(r"C:\Meine Programme\TreeCraft.exe", true), r#""C:\Meine Programme\TreeCraft.exe""#);
        assert_eq!(quoted(r"C:\Programme\TreeCraft.exe", true), r"C:\Programme\TreeCraft.exe");
        assert_eq!(quoted("Müller", false), "'Müller'");
    }

    #[cfg(unix)]
    #[test]
    fn a_shell_reads_the_words_as_they_were() {
        for word in ["Eva's \"Baum\" $HOME `x`", "Familie Müller & Co", "a\\b"] {
            let out = std::process::Command::new("sh").args(["-c", &format!("printf %s {}", quoted(word, false))]).output().unwrap();
            assert_eq!(String::from_utf8(out.stdout).unwrap(), word);
        }
    }

    /// A `claude` that keeps its entry in a file beside it, and refuses a second one.
    #[cfg(unix)]
    fn pretend_claude(dir: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let program = dir.join("claude");
        let script = "#!/bin/sh\nentry=\"$(dirname \"$0\")/entry\"\nif [ \"$2\" = add ]; then\n  [ -e \"$entry\" ] && { echo 'already exists' >&2; exit 1; }\n  printf '%s\\n' \"$@\" > \"$entry\"\nelse\n  rm \"$entry\" 2>/dev/null || { echo 'no such server' >&2; exit 1; }\nfi\n";
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        program
    }

    #[cfg(unix)]
    #[test]
    fn claude_code_is_set_up_and_an_old_entry_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let claude = pretend_claude(dir.path());
        let entry = || std::fs::read_to_string(dir.path().join("entry")).unwrap();
        Command::new("/Meine Programme/TreeCraft".into(), false, None, None).set_up(&claude).unwrap();
        assert_eq!(entry(), "mcp\nadd\n--scope\nuser\ntreecraft\n--\n/Meine Programme/TreeCraft\nmcp\n");
        Command::new("/neu/TreeCraft".into(), true, Some("Eva's Baum"), None).set_up(&claude).unwrap();
        assert_eq!(entry(), "mcp\nadd\n--scope\nuser\ntreecraft\n--\n/neu/TreeCraft\nmcp\n--read-only\n--tree\nEva's Baum\n");
    }

    #[cfg(unix)]
    #[test]
    fn what_claude_code_says_against_it_is_passed_on() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let claude = dir.path().join("claude");
        std::fs::write(&claude, "#!/bin/sh\necho kaputt >&2\nexit 3\n").unwrap();
        std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
        let command = Command::new("/x/TreeCraft".into(), false, None, None);
        assert!(command.set_up(&claude).unwrap_err().ends_with("kaputt"));
        assert!(command.set_up(&dir.path().join("nichts")).is_err());
    }

    #[test]
    fn claude_is_found_where_its_installers_put_it() {
        let dir = tempfile::tempdir().unwrap();
        let name = if cfg!(windows) { "claude.exe" } else { "claude" };
        let home = dir.path();
        for folder in [".nvm/versions/node/v22.1.0/bin", ".local/bin", "eigener"] {
            std::fs::create_dir_all(home.join(folder)).unwrap();
            std::fs::write(home.join(folder).join(name), "").unwrap();
            let found = claude_in(vec!["bin".into(), home.join("eigener")], Some(home));
            assert_eq!(found, Some(home.join(folder).join(name)), "the later ones go before");
        }
    }

    #[test]
    fn a_place_that_does_not_last_is_noticed() {
        assert!(is_temporary(Path::new("/private/var/folders/x/T/AppTranslocation/1-2/d/TreeCraft.app/Contents/MacOS/TreeCraft")));
        assert!(!is_temporary(Path::new("/Applications/TreeCraft.app/Contents/MacOS/TreeCraft")));
    }
}
