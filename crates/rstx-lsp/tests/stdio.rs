// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A scripted session with the `rstx-lsp` binary over stdio.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::too_many_lines
)]

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: i64,
}

impl Client {
    fn start() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rstx-lsp"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("start rstx-lsp");
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Client {
            child,
            stdin,
            stdout,
            next_id: 1,
        }
    }

    fn send(&mut self, message: &Value) {
        let body = message.to_string();
        write!(self.stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        self.stdin.flush().unwrap();
    }

    fn receive(&mut self) -> Value {
        let mut length = 0;
        loop {
            let mut line = String::new();
            self.stdout.read_line(&mut line).unwrap();
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some(n) = line.strip_prefix("Content-Length: ") {
                length = n.parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        self.stdout.read_exact(&mut body).unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    fn notify(&mut self, method: &str, params: &Value) {
        self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    /// Sends a request and returns its result, skipping notifications.
    fn request(&mut self, method: &str, params: &Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let message = self.receive();
            if message["id"] == json!(id) {
                assert!(message.get("error").is_none(), "{message}");
                return message["result"].clone();
            }
        }
    }

    /// The next notification of `method`.
    fn notification(&mut self, method: &str) -> Value {
        loop {
            let message = self.receive();
            if message["method"] == json!(method) {
                return message["params"].clone();
            }
        }
    }
}

const URI: &str = "file:///tmp/rstx-lsp-test/doc.rst";

/// The URI of a file, as clients write it (`file:///C:/dir` on Windows).
fn file_uri(path: &std::path::Path) -> String {
    use std::fmt::Write;
    let path = path.to_string_lossy().replace('\\', "/");
    let mut uri = String::from("file://");
    if !path.starts_with('/') {
        uri.push('/');
    }
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~:".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

const TEXT: &str = "\
Title
=====

Intro with a link_ to *ünïcödé* text.

.. _link: https://example.org

Section
-------

See `Section`_, the footnote [#n]_ and |sub|.

.. [#n] The note.

.. |sub| replace:: substituted

.. note::

   A note
   on two lines.

*oops
";

#[test]
fn session() {
    let mut client = Client::start();
    let init = client.request(
        "initialize",
        &json!({"capabilities": {}, "processId": null, "rootUri": null}),
    );
    assert_eq!(init["serverInfo"]["name"], "rstx-lsp");
    assert_eq!(init["capabilities"]["positionEncoding"], "utf-16");
    client.notify("initialized", &json!({}));

    client.notify(
        "textDocument/didOpen",
        &json!({"textDocument": {"uri": URI, "languageId": "rst", "version": 1, "text": TEXT}}),
    );
    let diagnostics = client.notification("textDocument/publishDiagnostics");
    assert_eq!(diagnostics["uri"], URI);
    let warnings: Vec<&Value> = diagnostics["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["severity"] == 2)
        .collect();
    assert_eq!(warnings.len(), 1, "{diagnostics}");
    assert_eq!(
        warnings[0]["message"],
        "Inline emphasis start-string without end-string."
    );
    assert_eq!(warnings[0]["range"]["start"]["line"], 21);

    let doc = json!({"uri": URI});
    let symbols = client.request("textDocument/documentSymbol", &json!({"textDocument": doc}));
    assert_eq!(symbols[0]["name"], "Title");
    assert_eq!(symbols[0]["children"][0]["name"], "Section");
    assert_eq!(
        symbols[0]["children"][0]["selectionRange"]["start"]["line"],
        7
    );

    let folds = client.request("textDocument/foldingRange", &json!({"textDocument": doc}));
    let folds: Vec<(u64, u64)> = folds
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["startLine"].as_u64().unwrap(),
                f["endLine"].as_u64().unwrap(),
            )
        })
        .collect();
    assert!(folds.contains(&(7, 21)), "{folds:?}"); // the section
    assert!(folds.contains(&(16, 19)), "{folds:?}"); // the note

    let at = |line: u32, character: u32| json!({"textDocument": doc, "position": {"line": line, "character": character}});
    // `link_` on line 3 (after UTF-16 positions of the earlier text).
    let definition = client.request("textDocument/definition", &at(3, 15));
    assert_eq!(definition["uri"], URI);
    assert_eq!(definition["range"]["start"]["line"], 5);
    // `Section`_ goes to the section title.
    let definition = client.request("textDocument/definition", &at(10, 6));
    assert_eq!(definition["range"]["start"]["line"], 7);
    // The footnote and the substitution.
    let definition = client.request("textDocument/definition", &at(10, 31));
    assert_eq!(definition["range"]["start"]["line"], 12);
    let definition = client.request("textDocument/definition", &at(10, 41));
    assert_eq!(definition["range"]["start"]["line"], 14);
    // Nothing to go to on plain text.
    assert_eq!(
        client.request("textDocument/definition", &at(3, 2)),
        Value::Null
    );

    // References to the target `link`, from its definition.
    let mut params = at(5, 5);
    params["context"] = json!({"includeDeclaration": false});
    let references = client.request("textDocument/references", &params);
    let starts: Vec<&Value> = references
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["range"]["start"])
        .collect();
    assert_eq!(
        starts,
        [&json!({"line": 3, "character": 13})],
        "{references}"
    );
    // References to the section, from a reference, with the declaration.
    let mut params = at(10, 6);
    params["context"] = json!({"includeDeclaration": true});
    let references = client.request("textDocument/references", &params);
    let reference_lines: Vec<u64> = references
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(reference_lines, [7, 10]);

    let links = client.request("textDocument/documentLink", &json!({"textDocument": doc}));
    assert_eq!(links[0]["target"], "https://example.org");
    assert_eq!(
        links[0]["range"]["start"],
        json!({"line": 3, "character": 13})
    );

    let hover = client.request("textDocument/hover", &at(3, 15));
    assert_eq!(hover["contents"]["value"], "Link to <https://example.org>");

    client.notify("textDocument/didChange", &json!({"textDocument": {"uri": URI, "version": 2}, "contentChanges": [{"text": "Fine.\n"}]}),
    );
    let diagnostics = client.notification("textDocument/publishDiagnostics");
    assert_eq!(diagnostics["diagnostics"], json!([]));

    client.request("shutdown", &Value::Null);
    client.notify("exit", &Value::Null);
    let status = client.child.wait().unwrap();
    assert!(status.success());
}

/// The errors the server publishes for `text` with the initialization
/// options `options`.
fn errors(options: &Value, text: &str) -> Vec<String> {
    let mut client = Client::start();
    client.request(
        "initialize",
        &json!({"capabilities": {}, "processId": null, "rootUri": null, "initializationOptions": options}),
    );
    client.notify("initialized", &json!({}));
    client.notify(
        "textDocument/didOpen",
        &json!({"textDocument": {"uri": URI, "languageId": "rst", "version": 1, "text": text}}),
    );
    let diagnostics = client.notification("textDocument/publishDiagnostics");
    client.request("shutdown", &Value::Null);
    client.notify("exit", &Value::Null);
    client.child.wait().unwrap();
    diagnostics["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["severity"] == 1)
        .map(|d| d["message"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn sphinx_by_default() {
    let text = ".. versionadded:: 1.0\n\n.. code-block:: python\n\n   x = 1\n";
    assert_eq!(errors(&json!({}), text), Vec::<String>::new());
    // docutils knows `code-block` as another name of `code`.
    let errors = errors(&json!({"dialect": "docutils"}), text);
    assert_eq!(errors, ["Unknown directive type \"versionadded\"."]);
}

#[test]
fn references_reach_other_documents() {
    let root = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("lsp-workspace");
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::create_dir_all(root.join("_build")).unwrap();
    let a = "Title\n=====\n\n.. _intro:\n\nIntro\n-----\n\nText.\n";
    std::fs::write(root.join("a.rst"), a).unwrap();
    std::fs::write(root.join("_build/c.rst"), ".. _built:\n\nBuilt\n=====\n").unwrap();
    let b = "B\n=\n\nSee :ref:`intro`, :doc:`../a`, :ref:`built` and :ref:`missing`.\n";
    std::fs::write(root.join("sub/b.rst"), b).unwrap();
    let root_uri = file_uri(&root);
    let b_uri = format!("{root_uri}/sub/b.rst");

    let mut client = Client::start();
    client.request(
        "initialize",
        &json!({"capabilities": {}, "processId": null, "rootUri": root_uri}),
    );
    client.notify("initialized", &json!({}));
    client.notify(
        "textDocument/didOpen",
        &json!({"textDocument": {"uri": b_uri, "languageId": "rst", "version": 1, "text": b}}),
    );
    let diagnostics = client.notification("textDocument/publishDiagnostics");
    let messages: Vec<&str> = diagnostics["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["message"].as_str().unwrap())
        .collect();
    // `_build` is not indexed.
    assert_eq!(
        messages,
        ["undefined label: 'built'", "undefined label: 'missing'"]
    );

    let at = |character: u32| json!({"textDocument": {"uri": b_uri}, "position": {"line": 3, "character": character}});
    let label = client.request("textDocument/definition", &at(11));
    assert_eq!(label["uri"], format!("{root_uri}/a.rst"), "{label}");
    assert_eq!(label["range"]["start"]["line"], 5, "{label}");
    let document = client.request("textDocument/definition", &at(21));
    assert_eq!(document["uri"], format!("{root_uri}/a.rst"), "{document}");
    assert_eq!(document["range"]["start"]["line"], 0, "{document}");
    // Completion offers the workspace's labels and documents.
    let labels = labels_of(&client.request("textDocument/completion", &at(10)));
    assert!(labels.contains(&"intro".to_owned()), "{labels:?}");
    let documents = labels_of(&client.request("textDocument/completion", &at(24)));
    assert_eq!(documents, ["/a"]);
    // Renaming the label from the reference renames its definition too.
    let prepared = client.request("textDocument/prepareRename", &at(11));
    assert_eq!(prepared["placeholder"], "intro", "{prepared}");
    assert_eq!(prepared["range"]["start"]["character"], 10, "{prepared}");
    assert_eq!(
        client.request("textDocument/prepareRename", &at(1)),
        Value::Null
    );
    let rename = |character| json!({"textDocument": {"uri": b_uri}, "position": {"line": 3, "character": character}, "newName": "start"});
    let edit = client.request("textDocument/rename", &rename(11));
    let a_edits = &edit["changes"][format!("{root_uri}/a.rst")];
    assert_eq!(a_edits[0]["newText"], "start", "{edit}");
    assert_eq!(
        a_edits[0]["range"]["start"],
        json!({"line": 3, "character": 4}),
        "{edit}"
    );
    let b_edits = &edit["changes"][&b_uri];
    assert_eq!(b_edits.as_array().unwrap().len(), 1, "{edit}");
    assert_eq!(
        b_edits[0]["range"]["start"],
        json!({"line": 3, "character": 10}),
        "{edit}"
    );
    let links = client.request(
        "textDocument/documentLink",
        &json!({"textDocument": {"uri": b_uri}}),
    );
    assert_eq!(
        links[0]["target"],
        format!("{root_uri}/a.rst#intro"),
        "{links}"
    );

    // Without the index, the references are unresolved.
    client.request("shutdown", &Value::Null);
    client.notify("exit", &Value::Null);
    client.child.wait().unwrap();
    let mut client = Client::start();
    client.request(
        "initialize",
        &json!({"capabilities": {}, "processId": null, "rootUri": root_uri,
                "initializationOptions": {"workspaceIndex": false}}),
    );
    client.notify("initialized", &json!({}));
    client.notify(
        "textDocument/didOpen",
        &json!({"textDocument": {"uri": b_uri, "languageId": "rst", "version": 1, "text": b}}),
    );
    let diagnostics = client.notification("textDocument/publishDiagnostics");
    assert_eq!(
        diagnostics["diagnostics"].as_array().unwrap().len(),
        4,
        "{diagnostics}"
    );
    client.request("shutdown", &Value::Null);
    client.notify("exit", &Value::Null);
    client.child.wait().unwrap();
}

/// The labels of a completion response.
fn labels_of(items: &Value) -> Vec<String> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["label"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn completes_markup() {
    let text =
        ".. |sub| replace:: x\n\n.. ima\n\n.. image:: a.png\n   :alt: A\n   :\n\nSee :re and |s\n";
    let mut client = Client::start();
    client.request(
        "initialize",
        &json!({"capabilities": {}, "processId": null, "rootUri": null}),
    );
    client.notify("initialized", &json!({}));
    client.notify(
        "textDocument/didOpen",
        &json!({"textDocument": {"uri": URI, "languageId": "rst", "version": 1, "text": text}}),
    );
    client.notification("textDocument/publishDiagnostics");
    let complete = |client: &mut Client, line: u32, character: u32| {
        client.request(
            "textDocument/completion",
            &json!({"textDocument": {"uri": URI}, "position": {"line": line, "character": character}}),
        )
    };
    let directives = complete(&mut client, 2, 6);
    let image = directives
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["label"] == "image")
        .unwrap();
    assert_eq!(image["textEdit"]["newText"], "image:: ");
    assert_eq!(image["textEdit"]["range"]["start"]["character"], 3);
    // The Sphinx subset's directives are there too.
    assert!(labels_of(&directives).contains(&"code-block".to_owned()));
    // `alt` is given already.
    let options = labels_of(&complete(&mut client, 6, 4));
    assert!(options.contains(&"width".to_owned()), "{options:?}");
    assert!(!options.contains(&"alt".to_owned()), "{options:?}");
    let roles = labels_of(&complete(&mut client, 8, 7));
    assert!(roles.contains(&"ref".to_owned()), "{roles:?}");
    assert!(roles.contains(&"emphasis".to_owned()), "{roles:?}");
    assert_eq!(labels_of(&complete(&mut client, 8, 14)), ["sub"]);
    // Nothing in plain text.
    assert_eq!(
        labels_of(&complete(&mut client, 8, 2)),
        Vec::<String>::new()
    );
    let tokens = client.request(
        "textDocument/semanticTokens/full",
        &json!({"textDocument": {"uri": URI}}),
    );
    // `|sub|` on line 0: a name (3), declared (1), at column 3.
    assert_eq!(
        tokens["data"].as_array().unwrap()[0..5],
        [0, 3, 5, 3, 1],
        "{tokens}"
    );
    client.request("shutdown", &Value::Null);
    client.notify("exit", &Value::Null);
    client.child.wait().unwrap();
}

#[test]
fn formats_documents() {
    let mut client = Client::start();
    client.request(
        "initialize",
        &json!({"capabilities": {}, "processId": null, "rootUri": null}),
    );
    client.notify("initialized", &json!({}));
    let text = "Title\n====\n\nText.  \n";
    client.notify(
        "textDocument/didOpen",
        &json!({"textDocument": {"uri": URI, "languageId": "rst", "version": 1, "text": text}}),
    );
    client.notification("textDocument/publishDiagnostics");
    let edits = client.request(
        "textDocument/formatting",
        &json!({"textDocument": {"uri": URI}, "options": {"tabSize": 3, "insertSpaces": true}}),
    );
    assert_eq!(
        edits,
        json!([
            {"range": {"start": {"line": 1, "character": 0}, "end": {"line": 1, "character": 4}}, "newText": "====="},
            {"range": {"start": {"line": 3, "character": 0}, "end": {"line": 3, "character": 7}}, "newText": "Text."},
        ])
    );
    client.request("shutdown", &Value::Null);
    client.notify("exit", &Value::Null);
    client.child.wait().unwrap();
}

#[test]
fn docstrings_become_markdown() {
    let mut client = Client::start();
    client.request(
        "initialize",
        &json!({"capabilities": {}, "processId": null, "rootUri": null}),
    );
    client.notify("initialized", &json!({}));
    let result = client.request(
        "rstx/docstring",
        &json!({"docstring": "Say *hello*.\n\n    Returns:\n        str: The greeting.\n", "style": "rest"}),
    );
    let markdown = result["markdown"].as_str().unwrap();
    assert!(markdown.starts_with("Say *hello*."), "{markdown}");
    client.request("shutdown", &Value::Null);
    client.notify("exit", &Value::Null);
    client.child.wait().unwrap();
}

#[test]
fn a_root_that_is_no_uri_leaves_no_workspace() {
    let mut client = Client::start();
    let result = client.request(
        "initialize",
        &json!({"capabilities": {}, "processId": null, "rootUri": "file://C:\\dir"}),
    );
    assert!(result["capabilities"].is_object(), "{result}");
    client.notify("initialized", &json!({}));
    client.notify(
        "textDocument/didOpen",
        &json!({"textDocument": {"uri": URI, "languageId": "rst", "version": 1, "text": "Text *x\n"}}),
    );
    let diagnostics = client.notification("textDocument/publishDiagnostics");
    assert_eq!(diagnostics["diagnostics"].as_array().map(Vec::len), Some(1));
}
