//! TreeCraft without a window, started from a terminal or by another program:
//! `treecraft mcp`, `treecraft tools`, `treecraft call <tool> '<json>'`.

use crate::i18n::{self, mark, ta, tr};
use std::io::{Read, Write};
use std::path::PathBuf;

use serde_json::Value;

use crate::api::{self, Access, Api};
use crate::store::{self, Store};

const HELP: &str = mark!("\
TreeCraft – Stammbäume am eigenen Rechner

  treecraft                          öffnet das Fenster
  treecraft mcp [Optionen]           MCP-Server für KI-Programme (Ein- und Ausgabe über die Standardkanäle)
  treecraft tools [Werkzeug|--json]  zeigt die Werkzeuge
  treecraft call [Optionen] <Werkzeug> ['<JSON>'|-]
                                     führt ein Werkzeug aus; - liest die Parameter von der Standardeingabe

Optionen:
  --tree NAME    nur dieser Stammbaum
  --read-only    nur lesen, jede Änderung wird abgelehnt
  --data ORDNER  Ordner der Datenbank (sonst TREECRAFT_DATA oder der Benutzerordner)
");

#[derive(Default)]
struct Options {
    tree: Option<String>,
    read_only: bool,
    data: Option<PathBuf>,
    json: bool,
    rest: Vec<String>,
}

fn options(args: &[String]) -> Result<Options, String> {
    let mut out = Options::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_string())),
            _ => (arg.as_str(), None),
        };
        let mut value = || inline.clone().or_else(|| args.next().cloned()).filter(|v| !v.is_empty()).ok_or_else(|| ta!("{name} braucht einen Wert."));
        match name {
            "--tree" => out.tree = Some(value()?),
            "--data" => out.data = Some(value()?.into()),
            "--read-only" => out.read_only = true,
            "--json" => out.json = true,
            _ if name.starts_with("--") => { let help = tr(HELP); return Err(ta!("Die Option {name} gibt es nicht.\n\n{help}")) },
            _ => out.rest.push(arg.clone()),
        }
    }
    Ok(out)
}

fn open(options: &Options, prefix: &'static str) -> Result<Api, String> {
    let path = match &options.data {
        Some(dir) => dir.join("treecraft.sqlite"),
        None => store::database_path(),
    };
    let store = Store::open(&path).map_err(|e| ta!("Die Datenbank {} konnte nicht geöffnet werden: {e}", path.display()))?;
    i18n::set_lang(i18n::chosen(store.setting(i18n::SETTING).as_deref()));
    Ok(Api::new(store, options.tree.clone(), options.read_only).map_err(|e| e.0)?.with_label_prefix(tr(prefix)))
}

/// Writes to the output; a reader that has gone away is no error.
fn show(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes()).and_then(|_| out.flush());
}

/// Runs a command if the arguments (without the program name) are one. `None`: open the
/// window. Otherwise the exit code.
pub fn run(args: &[String]) -> Option<i32> {
    let (command, rest) = args.split_first()?;
    i18n::set_lang(i18n::chosen(None));
    let result = match command.as_str() {
        "mcp" => mcp(rest),
        "call" => call(rest),
        "tools" => tools(rest),
        "help" | "--help" | "-h" => {
            show(tr(HELP));
            Ok(())
        }
        "--version" | "-V" => {
            show(concat!("TreeCraft ", env!("CARGO_PKG_VERSION"), "\n"));
            Ok(())
        }
        // Whatever the system hands to a window program (macOS: -psn_…) is not for us.
        _ => return None,
    };
    Some(match result {
        Ok(()) => 0,
        Err(message) => {
            // Not `eprintln!`: that would panic if nobody listens.
            let _ = writeln!(std::io::stderr(), "{message}");
            1
        }
    })
}

fn mcp(args: &[String]) -> Result<(), String> {
    let options = options(args)?;
    if let Some(extra) = options.rest.first() {
        { let help = tr(HELP); return Err(ta!("„{extra}“ gehört nicht hierher.\n\n{help}")) };
    }
    let mut server = crate::mcp::Server::new(open(&options, mark!("KI: "))?);
    match server.run(std::io::stdin().lock(), std::io::stdout().lock()) {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => Err(ta!("Die Verbindung ist abgebrochen: {e}")),
        _ => Ok(()),
    }
}

fn call(args: &[String]) -> Result<(), String> {
    let options = options(args)?;
    let (name, json) = match options.rest.as_slice() {
        [name] => (name, "{}".to_string()),
        [name, json] if json == "-" => {
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text).map_err(|e| ta!("Die Parameter konnten nicht gelesen werden: {e}"))?;
            (name, text)
        }
        [name, json] => (name, json.clone()),
        _ => return Err(HELP.to_string()),
    };
    let json: Value = serde_json::from_str(&json).map_err(|e| ta!("Die Parameter sind kein gültiges JSON: {e}"))?;
    let answer = open(&options, "API: ")?.call(name, &json).map_err(|e| e.message)?;
    show(&format!("{answer:#}\n"));
    Ok(())
}

fn tools(args: &[String]) -> Result<(), String> {
    let options = options(args)?;
    let wanted: Vec<&api::Tool> = match options.rest.first() {
        Some(name) => vec![api::find(name).ok_or_else(|| ta!("Das Werkzeug „{name}“ gibt es nicht. „treecraft tools“ zeigt alle."))?],
        None => api::tools().iter().filter(|t| !options.read_only || t.access == Access::Read).collect(),
    };
    if options.json || !options.rest.is_empty() {
        let list: Vec<Value> = wanted.iter().map(|t| serde_json::json!({ "name": t.name, "title": t.title, "description": t.description, "changes": t.access != Access::Read, "input": t.input, "output": t.output })).collect();
        show(&format!("{:#}\n", Value::Array(list)));
        return Ok(());
    }
    let mut text = String::new();
    for tool in wanted {
        let mark = if tool.access == Access::Read { " " } else { "*" };
        text.push_str(&format!("{mark} {:<18} {}\n", tool.name, tool.title));
    }
    text.push_str(ta!("\n* ändert etwas. Einzelheiten: treecraft tools <Werkzeug>\n"));
    show(&text);
    Ok(())
}
