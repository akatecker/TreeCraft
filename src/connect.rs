//! What an AI program needs to work with TreeCraft: the command of the MCP server, ready to be
//! pasted. TreeCraft itself writes nothing into the settings of other programs.

use std::path::{Path, PathBuf};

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

    /// The entry for the settings file of Claude Desktop, which many programs understand.
    pub fn json(&self) -> String {
        format!("{:#}", serde_json::json!({ "mcpServers": { "treecraft": { "command": self.program_text(), "args": self.args } } }))
    }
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

    #[test]
    fn a_place_that_does_not_last_is_noticed() {
        assert!(is_temporary(Path::new("/private/var/folders/x/T/AppTranslocation/1-2/d/TreeCraft.app/Contents/MacOS/TreeCraft")));
        assert!(!is_temporary(Path::new("/Applications/TreeCraft.app/Contents/MacOS/TreeCraft")));
    }
}
