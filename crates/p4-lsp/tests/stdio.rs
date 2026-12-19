//! End-to-end test of the real `p4-lsp` binary over stdio, framed as LSP requires.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{json, Value};

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: i64,
}

impl Client {
    fn start() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_p4-lsp"))
            .arg("--stdio")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("start p4-lsp");
        let stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        Client { child, stdin, stdout, next_id: 0 }
    }

    fn send(&mut self, message: &Value) {
        let body = serde_json::to_vec(message).unwrap();
        write!(self.stdin, "Content-Length: {}\r\n\r\n", body.len()).unwrap();
        self.stdin.write_all(&body).unwrap();
        self.stdin.flush().unwrap();
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    fn read(&mut self) -> Value {
        let mut length = 0usize;
        loop {
            let mut line = String::new();
            let n = self.stdout.read_line(&mut line).unwrap();
            assert!(n > 0, "server closed stdout while a message was expected");
            if let Some(rest) = line.trim_end().strip_prefix("Content-Length:") {
                length = rest.trim().parse().expect("Content-Length");
            }
            if line == "\r\n" || line == "\n" {
                break;
            }
        }
        let mut body = vec![0u8; length];
        self.stdout.read_exact(&mut body).unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let message = self.read();
            if message.get("id").and_then(Value::as_i64) == Some(id) && message.get("method").is_none() {
                return message;
            }
        }
    }

    fn wait_diagnostics(&mut self, uri: &str) -> Vec<Value> {
        loop {
            let message = self.read();
            if message.get("method").and_then(Value::as_str) == Some("textDocument/publishDiagnostics")
                && message["params"]["uri"].as_str() == Some(uri)
            {
                return message["params"]["diagnostics"].as_array().cloned().unwrap_or_default();
            }
        }
    }
}

#[test]
fn initializes_compiles_completes_hovers_and_outlines_over_stdio() {
    let mut client = Client::start();
    let init = client.request("initialize", json!({"capabilities": {}}));
    let result = &init["result"];
    assert_eq!(result["serverInfo"]["name"], "p4-lsp");
    assert!(result["capabilities"]["completionProvider"]["triggerCharacters"].as_array().is_some());
    assert_eq!(result["capabilities"]["textDocumentSync"], 1);
    client.notify("initialized", json!({}));

    let uri = "file:///tmp/layout.p4";
    client.notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": uri, "languageId": "p4", "version": 1, "text": "layer main {\n  k1 media mutee\n}\n"}}),
    );
    let diags = client.wait_diagnostics(uri);
    assert_eq!(diags.len(), 1, "{diags:?}");
    let message = diags[0]["message"].as_str().unwrap();
    assert!(message.contains("unknown media key `mutee`"), "{message}");
    assert!(message.contains("did you mean `mute`?"), "{message}");
    assert_eq!(diags[0]["range"]["start"]["line"], 1);
    assert_eq!(diags[0]["severity"], 1);

    let editing = "layer main {\n  k1 ";
    client.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": editing}]}),
    );
    // While typing an unfinished binding the compiler reports an error; that must
    // replace the previous "unknown media key" diagnostic rather than pile up.
    let editing_diags = client.wait_diagnostics(uri);
    assert!(editing_diags.iter().all(|d| !d["message"].as_str().unwrap().contains("unknown media key")));
    assert!(!editing_diags.is_empty());

    let completion = client.request(
        "textDocument/completion",
        json!({"textDocument": {"uri": uri}, "position": {"line": 1, "character": 5}}),
    );
    let items = completion["result"].as_array().expect("completion array");
    let tap = items.iter().find(|item| item["label"] == "tap").expect("tap completion");
    assert_eq!(tap["insertTextFormat"], 2, "tap is a snippet");
    assert!(tap["documentation"]["value"].as_str().unwrap().contains("short press"));
    let media = items.iter().find(|item| item["label"] == "media").expect("media completion");
    assert_eq!(media["insertTextFormat"], 1);
    assert!(media["textEdit"]["newText"].as_str().unwrap().starts_with("media"));
    let kinds: Vec<&str> = items.iter().map(|item| item["label"].as_str().unwrap()).collect();
    assert!(kinds.contains(&"none") && kinds.contains(&"tap") && kinds.contains(&"mouse"));

    let hover = client
        .request("textDocument/hover", json!({"textDocument": {"uri": uri}, "position": {"line": 1, "character": 3}}));
    let hover_text = hover["result"]["contents"]["value"].as_str().expect("hover markdown");
    assert!(hover_text.contains("Key 1"), "{hover_text}");

    let done = "layer main color #0050ff {\n  k1 media play_pause\n  k2 none\n}\ncombo k1+k2 -> media mute\n";
    client.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri, "version": 3}, "contentChanges": [{"text": done}]}),
    );
    assert!(client.wait_diagnostics(uri).is_empty());
    let symbols = client.request("textDocument/documentSymbol", json!({"textDocument": {"uri": uri}}));
    let symbols = symbols["result"].as_array().expect("document symbols");
    assert_eq!(symbols.len(), 2, "{symbols:?}");
    assert_eq!(symbols[0]["name"], "main");
    assert_eq!(symbols[0]["children"].as_array().unwrap().len(), 2);
    assert_eq!(symbols[1]["name"], "combo k1+k2");
    let folds = client.request("textDocument/foldingRange", json!({"textDocument": {"uri": uri}}));
    let folds = folds["result"].as_array().expect("folding ranges");
    assert_eq!(folds.len(), 1, "{folds:?}");
    assert_eq!(folds[0]["startLine"], 0);
    assert_eq!(folds[0]["endLine"], 3);

    let shutdown = client.request("shutdown", Value::Null);
    assert!(shutdown["result"].is_null());
    client.notify("exit", Value::Null);
    drop(client.stdin);
    let status = client.child.wait().expect("wait for p4-lsp");
    assert!(status.success(), "p4-lsp exited with {status}");
}
