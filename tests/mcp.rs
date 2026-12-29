//! The MCP server and the command line as another program sees them: the real binary, pipes,
//! and a database in a folder of its own.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use serde_json::{Value, json};
use treecraft::store::Store;
use treecraft::ui::DEMO_GEDCOM;

const WAIT: Duration = Duration::from_secs(60);

fn binary(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_treecraft"));
    // Never the real database, whatever happens.
    command.env("TREECRAFT_DATA", dir).env("TREECRAFT_LANG", "de").args(args);
    command
}

struct Client {
    child: Child,
    input: Option<ChildStdin>,
    lines: Receiver<String>,
    next: i64,
}

impl Client {
    fn start(dir: &Path, args: &[&str]) -> Client {
        let mut all = vec!["mcp"];
        all.extend(args);
        let mut child = binary(dir, &all).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let output = child.stdout.take().unwrap();
        let (send, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                if send.send(line.expect("the output is UTF-8")).is_err() {
                    break;
                }
            }
        });
        Client { input: child.stdin.take(), child, lines, next: 0 }
    }

    /// With the handshake of an older client.
    fn legacy(dir: &Path, args: &[&str]) -> Client {
        let mut client = Client::start(dir, args);
        client.initialize("2025-11-25");
        client
    }

    fn initialize(&mut self, version: &str) -> Value {
        let answer = self.ask("initialize", json!({ "protocolVersion": version, "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } }));
        self.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        answer["result"].clone()
    }

    fn raw(&mut self, bytes: &[u8]) {
        let input = self.input.as_mut().unwrap();
        input.write_all(bytes).unwrap();
        input.write_all(b"\n").unwrap();
        input.flush().unwrap();
    }

    fn send(&mut self, message: &Value) {
        self.raw(message.to_string().as_bytes());
    }

    /// The next message; every line of the output has to be one.
    fn read(&mut self) -> Value {
        let line = self.lines.recv_timeout(WAIT).expect("an answer in time");
        let message: Value = serde_json::from_str(&line).unwrap_or_else(|_| panic!("not a message: {line}"));
        for message in message.as_array().unwrap_or(&vec![message.clone()]) {
            assert_eq!(message["jsonrpc"], "2.0");
        }
        message
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        self.send(&json!({ "jsonrpc": "2.0", "id": self.next, "method": method, "params": params }));
        let answer = self.read();
        assert_eq!(answer["id"], json!(self.next), "{answer}");
        assert!(answer.get("result").is_some() != answer.get("error").is_some(), "{answer}");
        answer
    }

    /// Calls a tool: (is it an error, the content).
    fn tool(&mut self, name: &str, arguments: Value) -> (bool, Value) {
        let answer = self.ask("tools/call", json!({ "name": name, "arguments": arguments }));
        let result = &answer["result"];
        let text = result["content"][0]["text"].as_str().unwrap_or_else(|| panic!("{answer}"));
        if result["isError"] == json!(true) {
            assert!(result.get("structuredContent").is_none());
            return (true, json!(text));
        }
        assert_eq!(serde_json::from_str::<Value>(text).unwrap(), result["structuredContent"], "both forms say the same");
        (false, result["structuredContent"].clone())
    }

    fn ok(&mut self, name: &str, arguments: Value) -> Value {
        let (failed, answer) = self.tool(name, arguments);
        assert!(!failed, "{name}: {answer}");
        answer
    }

    /// Closes the input; the server ends by itself and in order.
    fn finish(mut self) -> (Vec<Value>, String) {
        drop(self.input.take());
        let mut rest = Vec::new();
        while let Ok(line) = self.lines.recv_timeout(WAIT) {
            rest.push(serde_json::from_str(&line).unwrap());
        }
        let status = self.child.wait().unwrap();
        let mut errors = String::new();
        std::io::Read::read_to_string(self.child.stderr.as_mut().unwrap(), &mut errors).unwrap();
        assert!(status.success(), "{status}: {errors}");
        (rest, errors)
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn folder() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    database(dir.path()).import("Beispiel", "Familie Baumgartner", DEMO_GEDCOM, "").unwrap();
    dir
}

fn database(dir: &Path) -> Store {
    Store::open(&dir.join("treecraft.sqlite")).unwrap()
}

fn exported(dir: &Path) -> Vec<u8> {
    let store = database(dir);
    let id = store.trees().unwrap()[0].id;
    store.export(id, false).unwrap().bytes
}

fn meta() -> Value {
    json!({ "io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientCapabilities": {}, "io.modelcontextprotocol/clientInfo": { "name": "test", "version": "1" } })
}

#[test]
fn an_older_client_works_through_a_session() {
    let dir = folder();
    let mut client = Client::start(dir.path(), &[]);
    let hello = client.initialize("2025-06-18");
    assert_eq!(hello["protocolVersion"], "2025-06-18");
    assert!(hello["capabilities"]["tools"].is_object());
    assert_eq!((hello["serverInfo"]["name"].as_str(), hello["serverInfo"]["version"].as_str()), (Some("treecraft"), Some(env!("CARGO_PKG_VERSION"))));
    assert!(hello["instructions"].as_str().unwrap().contains("Kennungen"));
    assert_eq!(client.ask("ping", json!({}))["result"], json!({}));

    let list = client.ask("tools/list", json!({}))["result"].clone();
    assert!(list.get("resultType").is_none() && list.get("nextCursor").is_none());
    let tools = list["tools"].as_array().unwrap();
    assert!(tools.len() > 35);
    for tool in tools {
        assert_eq!((tool["inputSchema"]["type"].as_str(), tool["outputSchema"]["type"].as_str()), (Some("object"), Some("object")));
        assert!(!tool["description"].as_str().unwrap().is_empty() && tool["annotations"]["openWorldHint"] == json!(false));
    }
    let hints = |name: &str| tools.iter().find(|t| t["name"] == name).unwrap()["annotations"].clone();
    assert_eq!(hints("get_person")["readOnlyHint"], json!(true));
    assert_eq!((hints("delete_record")["readOnlyHint"].clone(), hints("delete_record")["destructiveHint"].clone()), (json!(false), json!(true)));
    assert_eq!(hints("create_person")["destructiveHint"], json!(false));

    let found = client.ok("search_persons", json!({ "name": "baumgartner johann" }));
    let id = found["persons"][0]["id"].clone();
    let person = client.ok("get_person", json!({ "person": id }));
    let birth = person["facts"].as_array().unwrap().iter().find(|f| f["tag"] == "BIRT").unwrap().clone();
    let done = client.ok("change_fact", json!({ "record": id, "tag": "BIRT", "check": birth["check"], "date": "um 1790", "note": "Zeile\nzwei – „ä“ 🌳" }));
    assert!(done["label"].as_str().unwrap().starts_with("KI: Geburt geändert"));
    // A mistake is a result the AI reads, not a broken connection.
    let (failed, text) = client.tool("get_person", json!({ "person": "I4711" }));
    assert!(failed && text.as_str().unwrap().contains("search_persons"));
    client.ok("undo", json!({}));
    // An unknown tool is a mistake in the protocol.
    assert_eq!(client.ask("tools/call", json!({ "name": "format_disk" }))["error"]["code"], -32602);
    let (rest, errors) = client.finish();
    assert!(rest.is_empty() && errors.is_empty(), "{errors}");
    assert_eq!(exported(dir.path()), DEMO_GEDCOM);
}

#[test]
fn versions_are_negotiated() {
    let dir = folder();
    for (asked, given) in [("2025-11-25", "2025-11-25"), ("2025-03-26", "2025-03-26"), ("2024-11-05", "2024-11-05"), ("2026-07-28", "2025-11-25"), ("1999-01-01", "2025-11-25")] {
        let mut client = Client::start(dir.path(), &[]);
        assert_eq!(client.initialize(asked)["protocolVersion"], given, "asked for {asked}");
        client.finish();
    }
    let mut client = Client::start(dir.path(), &[]);
    assert_eq!(client.ask("initialize", json!({}))["error"]["code"], -32602);
}

#[test]
fn a_modern_client_needs_no_handshake() {
    let dir = folder();
    let mut client = Client::start(dir.path(), &[]);
    let found = client.ask("server/discover", json!({ "_meta": meta() }))["result"].clone();
    assert_eq!(found["resultType"], "complete");
    assert_eq!(found["supportedVersions"][0], "2026-07-28");
    assert_eq!(found["_meta"]["io.modelcontextprotocol/serverInfo"]["name"], "treecraft");
    assert!(found["ttlMs"].as_u64().is_some() && found["cacheScope"] == "private" && found["capabilities"]["tools"].is_object());
    let list = client.ask("tools/list", json!({ "_meta": meta() }))["result"].clone();
    assert!(list["resultType"] == "complete" && list["ttlMs"].as_u64().is_some() && list["cacheScope"] == "private");
    let call = client.ask("tools/call", json!({ "_meta": meta(), "name": "statistics", "arguments": {} }))["result"].clone();
    assert!(call["resultType"] == "complete" && call["isError"] == json!(false) && call["structuredContent"]["persons"] == json!(33));
    assert!(call["_meta"]["io.modelcontextprotocol/serverInfo"].is_object());
    // No "arguments" at all is the same as none.
    assert_eq!(client.ask("tools/call", json!({ "_meta": meta(), "name": "list_trees" }))["result"]["isError"], json!(false));

    let mut other = meta();
    other["io.modelcontextprotocol/protocolVersion"] = json!("2030-01-01");
    let error = client.ask("tools/list", json!({ "_meta": other }))["error"].clone();
    assert_eq!((error["code"].as_i64(), error["data"]["requested"].as_str()), (Some(-32022), Some("2030-01-01")));
    assert!(error["data"]["supported"].as_array().unwrap().contains(&json!("2026-07-28")));
    let mut other = meta();
    other.as_object_mut().unwrap().remove("io.modelcontextprotocol/clientCapabilities");
    assert_eq!(client.ask("tools/list", json!({ "_meta": other }))["error"]["code"], -32602);
    // Gone in this revision.
    assert_eq!(client.ask("ping", json!({ "_meta": meta() }))["error"]["code"], -32601);

    // A subscription is confirmed, stays open and is answered at the end.
    client.send(&json!({ "jsonrpc": "2.0", "id": "abo", "method": "subscriptions/listen", "params": { "_meta": meta(), "notifications": { "toolsListChanged": true } } }));
    let confirmed = client.read();
    assert_eq!(confirmed["method"], "notifications/subscriptions/acknowledged");
    assert_eq!(confirmed["params"]["_meta"]["io.modelcontextprotocol/subscriptionId"], "abo");
    client.send(&json!({ "jsonrpc": "2.0", "id": 77, "method": "subscriptions/listen", "params": { "_meta": meta(), "notifications": {} } }));
    client.read();
    client.send(&json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "_meta": meta(), "requestId": 77 } }));
    let (rest, _) = client.finish();
    assert_eq!(rest.len(), 1, "the cancelled one gets nothing: {rest:?}");
    assert_eq!((rest[0]["id"].as_str(), rest[0]["result"]["resultType"].as_str()), (Some("abo"), Some("complete")));
}

#[test]
fn bad_messages_are_answered_and_survived() {
    let dir = folder();
    let mut client = Client::start(dir.path(), &[]);
    // Before anything was agreed on.
    let early = client.ask("tools/call", json!({ "name": "delete_record", "arguments": { "record": "I1" } }));
    assert!(early["error"]["code"] == -32602 && early["error"]["message"].as_str().unwrap().contains("initialize"));
    assert_eq!(client.ask("ping", json!({}))["result"], json!({}));
    client.initialize("2025-11-25");

    let deep = "[".repeat(100_000);
    let no_id: [(&[u8], i64); 14] = [
        (b"{", -32700),
        (b"hello", -32700),
        (b"\xff\xfe\x00", -32700),
        (b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\xc3\"}", -32700),
        (b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"} {}", -32700),
        (deep.as_bytes(), -32700),
        (b"1", -32600),
        (b"null", -32600),
        (b"[]", -32600),
        (b"[{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}]", -32600),
        (b"{}", -32600),
        (b"{\"jsonrpc\":\"2.0\",\"id\":null,\"method\":\"ping\"}", -32600),
        (b"{\"jsonrpc\":\"2.0\",\"id\":{},\"method\":\"ping\"}", -32600),
        (b"{\"jsonrpc\":\"2.0\",\"id\":1.5,\"method\":\"ping\"}", -32600),
    ];
    for (bytes, code) in no_id {
        let shown = String::from_utf8_lossy(&bytes[..bytes.len().min(60)]).into_owned();
        client.raw(bytes);
        let answer = client.read();
        assert_eq!(answer["error"]["code"], json!(code), "{shown}: {answer}");
        assert!(answer.get("id").is_none(), "{shown}: {answer}");
    }
    for (message, code) in [
        (json!({ "jsonrpc": "1.0", "id": 5, "method": "ping" }), -32600),
        (json!({ "id": 5, "method": "ping" }), -32600),
        (json!({ "jsonrpc": "2.0", "id": 5 }), -32600),
        (json!({ "jsonrpc": "2.0", "id": 5, "method": 7 }), -32600),
        (json!({ "jsonrpc": "2.0", "id": 5, "method": "ping", "params": [1] }), -32602),
        (json!({ "jsonrpc": "2.0", "id": 5, "method": "resources/list" }), -32601),
        (json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call" }), -32602),
        (json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": 3 } }), -32602),
        (json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/list", "params": { "cursor": "x" } }), -32602),
        (json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/list", "params": { "_meta": { "io.modelcontextprotocol/protocolVersion": 7 } } }), -32602),
    ] {
        client.send(&message);
        let answer = client.read();
        assert_eq!((answer["error"]["code"].as_i64(), answer["id"].as_i64()), (Some(code), Some(5)), "{message}: {answer}");
    }
    // Wrong parameters of a tool are explained to the AI.
    for arguments in [json!([1]), json!("x"), json!(7), json!({ "person": 1 }), json!({ "person": "I1", "extra": true }), json!({})] {
        let (failed, text) = client.tool("get_person", arguments.clone());
        assert!(failed && !text.as_str().unwrap().is_empty(), "{arguments}");
    }
    // Nothing comes back for these.
    for line in [&b""[..], b"   \r", b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/whatever\"}", b"{\"jsonrpc\":\"2.0\",\"method\":\"tools/call\",\"params\":{\"name\":\"delete_record\",\"arguments\":{\"record\":\"I1\"}}}", b"{\"jsonrpc\":\"2.0\",\"id\":9,\"result\":{}}", b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/cancelled\",\"params\":3}"] {
        client.raw(line);
    }
    // A large text (with every escape) and a line that is longer than allowed.
    let large = "Wort \"ä\" \\ \t\n".repeat(200_000);
    let note = client.ok("create_note", json!({ "text": large.trim() }));
    let read = client.ok("get_entry", json!({ "record": note["id"] }));
    assert!(read["text"].as_str().unwrap().len() > 2_000_000);
    client.ok("undo", json!({}));
    client.raw(&vec![b'x'; (128 << 20) + 5]);
    assert_eq!(client.read()["error"]["code"], -32600);
    // CR LF at the end of a line is fine, and the server is still well.
    client.raw(b"{\"jsonrpc\":\"2.0\",\"id\":\"zuletzt\",\"method\":\"ping\"}\r");
    assert_eq!(client.read()["id"], "zuletzt");
    let (rest, errors) = client.finish();
    assert!(rest.is_empty() && errors.is_empty(), "{errors}");
    assert_eq!(exported(dir.path()), DEMO_GEDCOM);
}

#[test]
fn batches_exist_only_for_the_version_that_had_them() {
    let dir = folder();
    let mut client = Client::start(dir.path(), &[]);
    client.initialize("2025-03-26");
    client.send(&json!([{ "jsonrpc": "2.0", "id": 1, "method": "ping" }, { "jsonrpc": "2.0", "method": "notifications/x" }, 7, { "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "list_trees" } }]));
    let answers = client.read();
    let answers = answers.as_array().unwrap();
    assert_eq!(answers.len(), 3);
    assert!(answers[0]["id"] == 1 && answers[1]["error"]["code"] == -32600 && answers[2]["result"]["isError"] == json!(false));
    client.send(&json!([{ "jsonrpc": "2.0", "method": "notifications/x" }]));
    assert!(client.finish().0.is_empty());
}

#[test]
fn a_message_cut_off_by_the_end_is_no_command() {
    let dir = folder();
    let mut client = Client::legacy(dir.path(), &[]);
    let input = client.input.as_mut().unwrap();
    input.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"delete_record\",\"argu").unwrap();
    let (rest, _) = client.finish();
    assert_eq!((rest.len(), rest[0]["error"]["code"].as_i64()), (1, Some(-32700)));
    assert_eq!(exported(dir.path()), DEMO_GEDCOM);
}

#[test]
fn read_only_and_one_tree_hold_over_the_wire() {
    let dir = folder();
    database(dir.path()).import("Geheim", "Andere Familie", DEMO_GEDCOM, "").unwrap();
    let mut client = Client::legacy(dir.path(), &["--read-only", "--tree", "Beispiel"]);
    let list = client.ask("tools/list", json!({}))["result"]["tools"].clone();
    assert!(list.as_array().unwrap().iter().all(|t| t["annotations"]["readOnlyHint"] == json!(true)));
    for (tool, arguments) in [("delete_record", json!({ "record": "I1" })), ("undo", json!({})), ("create_record", json!({ "gedcom": "0 INDI\n1 NAME x" })), ("import_gedcom", json!({ "text": "0 HEAD\n0 TRLR" })), ("export_file", json!({ "path": dir.path().join("x.ged") }))] {
        let (failed, text) = client.tool(tool, arguments);
        assert!(failed && text.as_str().unwrap().contains("--read-only"), "{tool}: {text}");
    }
    let (failed, text) = client.tool("search_persons", json!({ "tree": "Geheim" }));
    assert!(failed && !text.as_str().unwrap().contains("Andere Familie"));
    assert_eq!(client.ok("list_trees", json!({}))["trees"].as_array().unwrap().len(), 1);
    client.finish();
    assert_eq!(exported(dir.path()), DEMO_GEDCOM);
    assert!(!dir.path().join("x.ged").exists());

    // Deleted while the server runs: the others are still not named.
    let mut client = Client::legacy(dir.path(), &["--tree", "Beispiel"]);
    let store = database(dir.path());
    store.delete_tree(store.trees().unwrap().iter().find(|t| t.name == "Beispiel").unwrap().id).unwrap();
    let (failed, text) = client.tool("search_persons", json!({}));
    assert!(failed && !text.as_str().unwrap().contains("Geheim"), "{text}");
    client.finish();

    // A name that is not there is said at the start, on the error channel.
    let out = binary(dir.path(), &["mcp", "--tree", "Nirgends"]).stdin(Stdio::null()).output().unwrap();
    assert!(!out.status.success() && out.stdout.is_empty());
    assert!(String::from_utf8(out.stderr).unwrap().contains("Geheim"));
}

#[test]
fn two_processes_write_at_the_same_time() {
    let dir = folder();
    let count = 40;
    let writers: Vec<_> = ["Eins", "Zwei", "Drei"]
        .into_iter()
        .map(|name| {
            let path = dir.path().to_path_buf();
            std::thread::spawn(move || {
                let mut client = Client::legacy(&path, &[]);
                for n in 0..count {
                    // All of them into the same record, and one new record each.
                    client.ok("add_fact", json!({ "record": "I1", "tag": "OCCU", "value": format!("{name} {n}") }));
                    client.ok("add_relative", json!({ "person": "I31", "relation": "child", "given": format!("{name}{n}"), "surname": "Kind" }));
                }
                client.finish();
            })
        })
        .collect();
    // The window (this process) works on the same person meanwhile.
    let store = database(dir.path());
    let id = store.trees().unwrap()[0].id;
    let mut tree = store.load(id).unwrap();
    for n in 0..count {
        while let Err(e) = treecraft::edit::update_record(&store, &mut tree, "I1", "Fenster", |node, eol| {
            node.add("OCCU", &format!("Fenster {n}"), eol);
        }) {
            assert!(e.is_stale(), "{e}");
        }
    }
    for writer in writers {
        writer.join().unwrap();
    }
    let text = String::from_utf8(exported(dir.path())).unwrap();
    for n in 0..count {
        for name in ["Eins", "Zwei", "Drei", "Fenster"] {
            assert_eq!(text.matches(&format!("1 OCCU {name} {n}\n")).count(), 1, "{name} {n}");
        }
        for name in ["Eins", "Zwei", "Drei"] {
            assert_eq!(text.matches(&format!("1 NAME {name}{n} /Kind/\n")).count(), 1, "{name} {n}");
        }
    }
    // One step per change, the tables for searching are right, and everything can be undone.
    let mut steps: Vec<i64> = store.log(id, 100_000).unwrap().iter().map(|e| e.group).collect();
    steps.dedup();
    assert_eq!(steps.len(), count * 7);
    let index = store.index_dump(id).unwrap();
    store.rebuild_index(id).unwrap();
    assert_eq!(store.index_dump(id).unwrap(), index);
    let mut tree = store.load(id).unwrap();
    while store.undo_tree(&mut tree).unwrap().is_some() {}
    assert_eq!(exported(dir.path()), DEMO_GEDCOM);
}

#[test]
fn the_command_line_calls_tools() {
    let dir = folder();
    let run = |args: &[&str], input: &str| {
        let mut child = binary(dir.path(), args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        let out = child.wait_with_output().unwrap();
        (out.status.code(), String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
    };
    let (code, out, _) = run(&["tools"], "");
    assert!(code == Some(0) && out.contains("search_persons") && out.contains("* create_person"));
    let (_, out, _) = run(&["tools", "--json", "--read-only"], "");
    assert!(serde_json::from_str::<Value>(&out).unwrap().as_array().unwrap().iter().all(|t| t["changes"] == json!(false)));
    assert_eq!(run(&["tools", "nix"], "").0, Some(1));
    let (code, out, _) = run(&["call", "search_persons", r#"{"born_to":1800}"#], "");
    assert!(code == Some(0) && serde_json::from_str::<Value>(&out).unwrap()["total"].as_i64().unwrap() > 0);
    let (_, out, _) = run(&["call", "create_person", "-"], r#"{"given":"Eva"}"#);
    assert_eq!(serde_json::from_str::<Value>(&out).unwrap()["label"], "API: Person angelegt: Eva");
    // Another call is another process: the steps are still its own.
    assert_eq!(run(&["call", "undo"], "").0, Some(0));
    for (args, message) in [
        (&["call", "get_person", r#"{"person":"I999"}"#][..], "search_persons"),
        (&["call", "get_person", "{"], "kein gültiges JSON"),
        (&["call", "nix"], "nix"),
        (&["call", "--read-only", "undo"], "--read-only"),
        (&["call"], "treecraft call"),
        (&["mcp", "--frei"], "--frei"),
        (&["mcp", "--tree"], "braucht einen Wert"),
    ] {
        let (code, out, errors) = run(args, "");
        assert!(code == Some(1) && out.is_empty() && errors.contains(message), "{args:?}: {errors}");
    }
    assert_eq!(exported(dir.path()), DEMO_GEDCOM);
    // --data goes before the environment.
    let other = tempfile::tempdir().unwrap();
    let (_, out, _) = run(&["call", "--data", other.path().to_str().unwrap(), "list_trees"], "");
    assert_eq!(serde_json::from_str::<Value>(&out).unwrap()["trees"], json!([]));
    assert!(other.path().join("treecraft.sqlite").exists());
}
