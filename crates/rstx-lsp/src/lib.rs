// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The reStructuredText language server of rstx.
//!
//! [`run`] serves one client over a connection (the `rstx-lsp` binary uses
//! stdio): it keeps the open documents, parses each one on every change
//! (whole-document sync), and answers with diagnostics, the outline,
//! folding ranges, definitions, references, hovers, document links,
//! completions, semantic tokens, the renaming of labels and formatting.
//!
//! The client may pass initialization options: `languageCode` (the
//! documents' language, default `en`), `dialect` (`sphinx`, the default,
//! for the single-document Sphinx subset, or `docutils`) and
//! `tags` (Sphinx's tags for `only`), `defaultRole`, `maxDiagnostics` and
//! `workspaceIndex`. Directives such as `include` read files below the
//! first workspace folder. In the Sphinx dialect, the server indexes the
//! labels and titles of the `.rst` files below it (unless `workspaceIndex`
//! is `false`), so that `:ref:` and `:doc:` find other documents, as in a
//! Sphinx project, and definitions lead there. The request
//! `rstx/docstring` gives a Python docstring as Markdown, for hovers in
//! Python code.

mod analysis;
mod completion;
mod index;
mod rename;
mod semantic;
mod workspace;

use rstx::hash::HashMap;
use std::collections::VecDeque;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lsp_server::{Connection, Message, Notification, Request, RequestId, Response};
use lsp_types::notification::{
    DidChangeTextDocument, DidCloseTextDocument, DidOpenTextDocument, Notification as _,
    PublishDiagnostics,
};
use lsp_types::request::{
    Completion, DocumentLinkRequest, DocumentSymbolRequest, FoldingRangeRequest, Formatting,
    GotoDefinition, HoverRequest, PrepareRenameRequest, References, Rename, Request as _,
    SemanticTokensFullRequest,
};
use lsp_types::{
    CompletionOptions, CompletionParams, CompletionResponse, DidChangeTextDocumentParams,
    DidCloseTextDocumentParams, DidOpenTextDocumentParams, DocumentFormattingParams, DocumentLink,
    DocumentLinkOptions, DocumentLinkParams, DocumentSymbolParams, DocumentSymbolResponse,
    FoldingRangeParams, FoldingRangeProviderCapability, GotoDefinitionParams,
    GotoDefinitionResponse, Hover, HoverContents, HoverParams, HoverProviderCapability,
    InitializeParams, Location, MarkupContent, MarkupKind, OneOf, PositionEncodingKind,
    PrepareRenameResponse, PublishDiagnosticsParams, Range, ReferenceParams, RenameOptions,
    RenameParams, SemanticTokens, SemanticTokensFullOptions, SemanticTokensOptions,
    SemanticTokensParams, SemanticTokensResult, SemanticTokensServerCapabilities,
    ServerCapabilities, ServerInfo, TextDocumentPositionParams, TextDocumentSyncCapability,
    TextDocumentSyncKind, TextEdit, Uri, WorkDoneProgressOptions, WorkspaceEdit,
};

use analysis::Analysis;
use completion::Catalog;
use index::{Encoding, LineIndex};
use workspace::Workspace;

/// The error type of the server loop.
pub type BoxError = Box<dyn Error + Send + Sync>;

/// Server settings from the client.
struct Settings {
    encoding: Encoding,
    language_code: String,
    /// The directives and roles: the Sphinx subset unless the client
    /// asks for docutils'.
    dialect: rstx::Dialect,
    /// Sphinx's tags for `only`, if the client gave them.
    tags: Option<Vec<String>>,
    /// The default role, if the client gave one.
    default_role: Option<String>,
    files: Option<rstx::fs::DirResolver>,
    /// The first workspace folder.
    root: Option<PathBuf>,
    /// Whether to index the workspace's documents.
    workspace_index: bool,
    /// The most diagnostics published for a document (0: all).
    max_diagnostics: usize,
}

/// The open documents and the settings.
struct Server {
    settings: Settings,
    documents: HashMap<String, Analysis>,
    /// The workspace's documents, if indexed.
    workspace: Option<Workspace>,
    /// The directives and roles, for completion.
    catalog: Catalog,
}

/// Serves one client on `connection` until it shuts down.
///
/// # Errors
///
/// If the connection fails or the client breaks the protocol during
/// initialization.
pub fn run(connection: &Connection) -> Result<(), BoxError> {
    let (id, params) = connection.initialize_start()?;
    let params = initialize_params(params)?;
    let settings = settings(&params);
    let encoding = match settings.encoding {
        Encoding::Utf8 => PositionEncodingKind::UTF8,
        Encoding::Utf16 => PositionEncodingKind::UTF16,
    };
    let capabilities = ServerCapabilities {
        position_encoding: Some(encoding),
        text_document_sync: Some(TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)),
        document_symbol_provider: Some(OneOf::Left(true)),
        folding_range_provider: Some(FoldingRangeProviderCapability::Simple(true)),
        definition_provider: Some(OneOf::Left(true)),
        hover_provider: Some(HoverProviderCapability::Simple(true)),
        references_provider: Some(OneOf::Left(true)),
        document_link_provider: Some(DocumentLinkOptions {
            resolve_provider: Some(false),
            work_done_progress_options: WorkDoneProgressOptions::default(),
        }),
        semantic_tokens_provider: Some(SemanticTokensServerCapabilities::SemanticTokensOptions(
            SemanticTokensOptions {
                legend: semantic::legend(),
                full: Some(SemanticTokensFullOptions::Bool(true)),
                ..SemanticTokensOptions::default()
            },
        )),
        document_formatting_provider: Some(OneOf::Left(true)),
        rename_provider: Some(OneOf::Right(RenameOptions {
            prepare_provider: Some(true),
            work_done_progress_options: WorkDoneProgressOptions::default(),
        })),
        completion_provider: Some(CompletionOptions {
            trigger_characters: Some([":", "`", "<", "|"].map(str::to_owned).to_vec()),
            ..CompletionOptions::default()
        }),
        ..ServerCapabilities::default()
    };
    let result = serde_json::json!({
        "capabilities": capabilities,
        "serverInfo": ServerInfo {
            name: "rstx-lsp".to_owned(),
            version: Some(env!("CARGO_PKG_VERSION").to_owned()),
        },
    });
    connection.initialize_finish(id, result)?;
    let workspace = settings
        .root
        .clone()
        .filter(|_| settings.workspace_index && settings.dialect == rstx::Dialect::SphinxSubset)
        .map(|root| {
            Workspace::scan(root, settings.encoding, |path, text| {
                parse(&settings, Some(path), text, None)
            })
        });
    let catalog = Catalog::new(&options(&settings));
    let mut server = Server {
        settings,
        documents: HashMap::default(),
        workspace,
        catalog,
    };
    // Messages received but not handled yet.
    let mut queue = VecDeque::new();
    loop {
        let message = match queue.pop_front() {
            Some(message) => message,
            None => match connection.receiver.recv() {
                Ok(message) => message,
                Err(_) => break,
            },
        };
        if let Message::Notification(notification) = &message
            && notification.method == DidChangeTextDocument::METHOD
        {
            // The connection hands over one message at a time, so a change
            // that follows is not waiting yet: wait for it a little.
            if queue.is_empty()
                && let Ok(next) = connection.receiver.recv_timeout(SETTLE)
            {
                queue.push_back(next);
            }
            if superseded(notification, queue.front()) {
                continue;
            }
        }
        match message {
            Message::Request(request) => {
                if connection.handle_shutdown(&request)? {
                    return Ok(());
                }
                let response = server.request(request);
                connection.sender.send(Message::Response(response))?;
            }
            Message::Notification(notification) => {
                for message in server.notification(notification) {
                    connection.sender.send(message)?;
                }
            }
            Message::Response(_) => {}
        }
    }
    Ok(())
}

/// The request for a docstring as Markdown (see `Server::docstring`).
const DOCSTRING_REQUEST: &str = "rstx/docstring";

/// How long the server waits after a change for another one that replaces
/// it (see [`superseded`]).
const SETTLE: Duration = Duration::from_millis(10);

/// Whether the change `notification` is replaced by `next`, a change of
/// the same document that comes right after it: with whole-document sync,
/// only the last text matters, and nothing between them asks about this
/// one. Parsing each of the changes an editor sends while the user types
/// would put the server further and further behind on a document that
/// takes long to parse.
fn superseded(notification: &Notification, next: Option<&Message>) -> bool {
    let uri = |n: &Notification| n.params.get("textDocument")?.get("uri").cloned();
    match next {
        Some(Message::Notification(next)) => {
            next.method == DidChangeTextDocument::METHOD
                && uri(notification).is_some()
                && uri(notification) == uri(next)
        }
        _ => false,
    }
}

/// The settings from the client's initialization.
fn settings(params: &InitializeParams) -> Settings {
    let utf8 = params
        .capabilities
        .general
        .as_ref()
        .and_then(|g| g.position_encodings.as_ref())
        .is_some_and(|e| e.contains(&PositionEncodingKind::UTF8));
    let options = params.initialization_options.as_ref();
    let language_code = options
        .and_then(|o| o.get("languageCode"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("en")
        .to_owned();
    let dialect = match options
        .and_then(|o| o.get("dialect"))
        .and_then(serde_json::Value::as_str)
    {
        Some("docutils") => rstx::Dialect::Docutils,
        _ => rstx::Dialect::SphinxSubset,
    };
    let tags = options
        .and_then(|o| o.get("tags"))
        .and_then(serde_json::Value::as_array)
        .map(|tags| {
            tags.iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::to_owned)
                .collect()
        });
    let default_role = options
        .and_then(|o| o.get("defaultRole"))
        .and_then(serde_json::Value::as_str)
        .filter(|r| !r.is_empty())
        .map(str::to_owned);
    let workspace_index = options
        .and_then(|o| o.get("workspaceIndex"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let max_diagnostics = options
        .and_then(|o| o.get("maxDiagnostics"))
        .and_then(serde_json::Value::as_u64)
        .map_or(1_000, |n| usize::try_from(n).unwrap_or(usize::MAX));
    #[allow(deprecated)] // older clients only send `rootUri`
    let root = params
        .workspace_folders
        .as_ref()
        .and_then(|f| f.first())
        .map(|f| &f.uri)
        .or(params.root_uri.as_ref())
        .and_then(file_path);
    Settings {
        encoding: if utf8 {
            Encoding::Utf8
        } else {
            Encoding::Utf16
        },
        language_code,
        dialect,
        tags,
        default_role,
        files: root
            .as_ref()
            .and_then(|r| rstx::fs::DirResolver::new(r).ok()),
        root,
        workspace_index,
        max_diagnostics,
    }
}

/// The path of a `file:` URI.
/// The client's `initialize` parameters. A workspace root that is not a
/// URI (such as `file://C:\\dir`) is left out instead of stopping the
/// server: without it, there is no workspace.
fn initialize_params(params: serde_json::Value) -> Result<InitializeParams, BoxError> {
    match serde_json::from_value(params.clone()) {
        Ok(params) => Ok(params),
        Err(error) => {
            let mut params = params;
            if let Some(fields) = params.as_object_mut() {
                fields.remove("rootUri");
                fields.remove("workspaceFolders");
            }
            serde_json::from_value(params).map_err(|_| error.into())
        }
    }
}

fn file_path(uri: &Uri) -> Option<PathBuf> {
    let rest = uri.as_str().strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let hex = |j: usize| bytes.get(j).and_then(|&h| char::from(h).to_digit(16));
        if b == b'%'
            && let (Some(hi), Some(lo)) = (hex(i + 1), hex(i + 2))
        {
            decoded.push(u8::try_from(hi * 16 + lo).unwrap_or(b'?'));
            i += 3;
            continue;
        }
        decoded.push(b);
        i += 1;
    }
    let path = String::from_utf8(decoded).ok()?;
    // `file:///C:/x` on Windows.
    let path = match path.get(1..3) {
        Some(drive) if cfg!(windows) && drive.ends_with(':') => path.get(1..)?.to_owned(),
        _ => path,
    };
    Some(PathBuf::from(path))
}

/// Parses the document at `path` with the settings and `xrefs`; `None` if
/// the parser refuses it (larger than the input limit).
fn parse(
    settings: &Settings,
    path: Option<&Path>,
    text: &str,
    xrefs: Option<&dyn rstx::XrefResolver>,
) -> Option<rstx::Document> {
    let mut opts = options(settings);
    if let Some(path) = path.and_then(Path::to_str) {
        path.clone_into(&mut opts.source_name);
    }
    let mut host = rstx::Host::default();
    if let Some(files) = &settings.files {
        host.files = Some(files);
        opts.file_insertion_enabled = true;
    }
    host.xrefs = xrefs;
    rstx::parse_with(text, &opts, &host).ok()
}

/// The parser options of the settings.
fn options(settings: &Settings) -> rstx::ParseOptions {
    let mut opts = rstx::ParseOptions::default();
    opts.language_code.clone_from(&settings.language_code);
    opts.dialect = settings.dialect;
    // Sphinx keeps the first section a section (its `doctitle_xform` is
    // off), so that it is in the outline and labels name it.
    opts.doctitle_xform = settings.dialect != rstx::Dialect::SphinxSubset;
    opts.tags.clone_from(&settings.tags);
    opts.default_role.clone_from(&settings.default_role);
    opts
}

impl Server {
    /// Parses a document, with the other documents of the workspace for
    /// its cross-references; `None` if the parser refuses it.
    fn analyze(&self, uri: &Uri, text: String) -> Option<Analysis> {
        let path = file_path(uri);
        let workspace = self.workspace.as_ref();
        let docname = path.as_deref().and_then(|p| workspace?.docname(p));
        let resolver = workspace
            .zip(docname.as_deref())
            .map(|(w, d)| w.resolver(d));
        let xrefs = resolver.as_ref().map(|r| r as &dyn rstx::XrefResolver);
        let doc = parse(&self.settings, path.as_deref(), &text, xrefs)?;
        let index = LineIndex::new(&text, self.settings.encoding);
        Some(Analysis { text, doc, index })
    }

    fn notification(&mut self, notification: Notification) -> Vec<Message> {
        let (uri, text) = match notification.method.as_str() {
            DidOpenTextDocument::METHOD => {
                let Ok(params) =
                    serde_json::from_value::<DidOpenTextDocumentParams>(notification.params)
                else {
                    return Vec::new();
                };
                (params.text_document.uri, Some(params.text_document.text))
            }
            DidChangeTextDocument::METHOD => {
                let Ok(params) =
                    serde_json::from_value::<DidChangeTextDocumentParams>(notification.params)
                else {
                    return Vec::new();
                };
                // Whole-document sync: the last change is the text.
                (
                    params.text_document.uri,
                    params.content_changes.into_iter().last().map(|c| c.text),
                )
            }
            DidCloseTextDocument::METHOD => {
                let Ok(params) =
                    serde_json::from_value::<DidCloseTextDocumentParams>(notification.params)
                else {
                    return Vec::new();
                };
                self.documents.remove(params.text_document.uri.as_str());
                return vec![publish(params.text_document.uri, Vec::new())];
            }
            _ => return Vec::new(),
        };
        let Some(text) = text else {
            return Vec::new();
        };
        let Some(analysis) = self.analyze(&uri, text) else {
            self.documents.remove(uri.as_str());
            return vec![publish(uri, Vec::new())];
        };
        let diagnostics = analysis.diagnostics(self.settings.max_diagnostics);
        if let (Some(workspace), Some(path)) = (&mut self.workspace, file_path(&uri)) {
            let encoding = self.settings.encoding;
            workspace.update(&path, &analysis.text, &analysis.doc, encoding);
        }
        self.documents.insert(uri.as_str().to_owned(), analysis);
        vec![publish(uri, diagnostics)]
    }

    fn request(&self, request: Request) -> Response {
        let id = request.id.clone();
        let result = match request.method.as_str() {
            DocumentSymbolRequest::METHOD => self.document_symbols(request.params),
            FoldingRangeRequest::METHOD => self.folding_ranges(request.params),
            GotoDefinition::METHOD => self.definition(request.params),
            HoverRequest::METHOD => self.hover(request.params),
            References::METHOD => self.references(request.params),
            DocumentLinkRequest::METHOD => self.links(request.params),
            Completion::METHOD => self.completion(request.params),
            PrepareRenameRequest::METHOD => self.prepare_rename(request.params),
            Rename::METHOD => self.rename(request.params),
            Formatting::METHOD => self.formatting(request.params),
            SemanticTokensFullRequest::METHOD => self.semantic_tokens(request.params),
            DOCSTRING_REQUEST => self.docstring(&request.params),
            _ => {
                return Response::new_err(
                    id,
                    lsp_server::ErrorCode::MethodNotFound as i32,
                    format!("unknown request {}", request.method),
                );
            }
        };
        match result {
            Ok(value) => Response::new_ok(id, value),
            Err(error) if error.is::<Failed>() => Response::new_err(
                id,
                lsp_server::ErrorCode::RequestFailed as i32,
                error.to_string(),
            ),
            Err(error) => invalid_params(id, &error.to_string()),
        }
    }

    fn document(&self, uri: &Uri) -> Option<&Analysis> {
        self.documents.get(uri.as_str())
    }

    fn document_symbols(&self, params: serde_json::Value) -> Result<serde_json::Value, BoxError> {
        let params: DocumentSymbolParams = serde_json::from_value(params)?;
        let symbols = self
            .document(&params.text_document.uri)
            .map(Analysis::symbols);
        Ok(serde_json::to_value(
            symbols.map(DocumentSymbolResponse::Nested),
        )?)
    }

    fn folding_ranges(&self, params: serde_json::Value) -> Result<serde_json::Value, BoxError> {
        let params: FoldingRangeParams = serde_json::from_value(params)?;
        let ranges = self
            .document(&params.text_document.uri)
            .map(Analysis::folding_ranges);
        Ok(serde_json::to_value(ranges)?)
    }

    fn definition(&self, params: serde_json::Value) -> Result<serde_json::Value, BoxError> {
        let params: GotoDefinitionParams = serde_json::from_value(params)?;
        let position = params.text_document_position_params;
        let uri = position.text_document.uri;
        let location = self.document(&uri).and_then(|a| {
            let offset = a.index.offset(&a.text, position.position);
            if let Some((target, _, _)) = a.definition_at(offset) {
                return Some(Location::new(uri.clone(), a.node_range(target)));
            }
            // A cross-reference to another document of the workspace.
            let link = a.link_at(offset)?;
            let workspace = self.workspace.as_ref()?;
            let (file, range) = match workspace.label_at(&link) {
                Some((file, label)) => (file.to_owned(), label.range),
                None => (
                    workspace.document(&link)?.uri.clone(),
                    lsp_types::Range::default(),
                ),
            };
            Some(Location::new(file.parse().ok()?, range))
        });
        Ok(serde_json::to_value(
            location.map(GotoDefinitionResponse::Scalar),
        )?)
    }

    fn references(&self, params: serde_json::Value) -> Result<serde_json::Value, BoxError> {
        let params: ReferenceParams = serde_json::from_value(params)?;
        let position = params.text_document_position;
        let uri = position.text_document.uri;
        let locations: Option<Vec<Location>> = self.document(&uri).map(|a| {
            let offset = a.index.offset(&a.text, position.position);
            a.references(offset, params.context.include_declaration)
                .into_iter()
                .map(|(start, end)| Location::new(uri.clone(), a.index.range(&a.text, start, end)))
                .collect()
        });
        Ok(serde_json::to_value(locations)?)
    }

    fn links(&self, params: serde_json::Value) -> Result<serde_json::Value, BoxError> {
        let params: DocumentLinkParams = serde_json::from_value(params)?;
        let links: Option<Vec<DocumentLink>> = self.document(&params.text_document.uri).map(|a| {
            a.links()
                .into_iter()
                .filter_map(|(start, end, url)| {
                    Some(DocumentLink {
                        range: a.index.range(&a.text, start, end),
                        target: Some(url.parse().ok()?),
                        tooltip: None,
                        data: None,
                    })
                })
                .collect()
        });
        Ok(serde_json::to_value(links)?)
    }

    fn completion(&self, params: serde_json::Value) -> Result<serde_json::Value, BoxError> {
        let params: CompletionParams = serde_json::from_value(params)?;
        let position = params.text_document_position;
        let uri = position.text_document.uri;
        let items = self.document(&uri).map(|a| {
            let offset = a.index.offset(&a.text, position.position);
            let workspace = self.workspace.as_ref();
            let docname = file_path(&uri).and_then(|p| workspace?.docname(&p));
            let docname = docname.as_deref();
            completion::complete(a, offset, &self.catalog, workspace, docname)
        });
        Ok(serde_json::to_value(items.map(CompletionResponse::Array))?)
    }

    /// The label at a position that can be renamed: in its document, and
    /// normalised.
    fn renamable(
        &self,
        uri: &Uri,
        position: lsp_types::Position,
    ) -> Option<(Range, String, String)> {
        let a = self.document(uri)?;
        let offset = a.index.offset(&a.text, position);
        let found = rename::label_at(a, offset)?;
        let old = analysis::normalize_name(&found.name);
        // The label must be defined: here, or for a cross-reference in the
        // workspace.
        let here = rename::occurrences(a).iter().any(|o| {
            matches!(
                o.form,
                rename::Form::Definition | rename::Form::QuotedDefinition
            ) && analysis::normalize_name(&o.name) == old
        });
        let elsewhere = found.form == rename::Form::Xref
            && self.workspace.as_ref().is_some_and(|w| w.has_label(&old));
        (here || elsewhere).then(|| {
            (
                a.index.range(&a.text, found.start, found.end),
                found.name,
                old,
            )
        })
    }

    fn prepare_rename(&self, params: serde_json::Value) -> Result<serde_json::Value, BoxError> {
        let params: TextDocumentPositionParams = serde_json::from_value(params)?;
        let response = self
            .renamable(&params.text_document.uri, params.position)
            .map(
                |(range, placeholder, _)| PrepareRenameResponse::RangeWithPlaceholder {
                    range,
                    placeholder,
                },
            );
        Ok(serde_json::to_value(response)?)
    }

    // `WorkspaceEdit` keys its changes by `Uri`, whose interior
    // mutability (lazily parsed parts) does not change its hash.
    #[allow(clippy::mutable_key_type)]
    fn rename(&self, params: serde_json::Value) -> Result<serde_json::Value, BoxError> {
        let params: RenameParams = serde_json::from_value(params)?;
        let position = params.text_document_position;
        let uri = position.text_document.uri;
        let Some((_, _, old)) = self.renamable(&uri, position.position) else {
            return Err("there is no label to rename here".into());
        };
        let new = params.new_name.trim();
        rename::check_name(new).map_err(|e| format!("cannot rename to {new:?}: {e}"))?;
        let mut changes: HashMap<Uri, Vec<TextEdit>> = HashMap::default();
        let mut add = |uri: &Uri, a: &Analysis| {
            let edits: Vec<TextEdit> = rename::edits(a, &old, new)
                .into_iter()
                .map(|(start, end, text)| TextEdit::new(a.index.range(&a.text, start, end), text))
                .collect();
            if !edits.is_empty() {
                changes.insert(uri.clone(), edits);
            }
        };
        if let Some(a) = self.document(&uri) {
            add(&uri, a);
        }
        // The other documents of the workspace: open, or read from disk if
        // they may contain the name.
        let words: Vec<&str> = old.split_whitespace().collect();
        for (file, path) in self.workspace.iter().flat_map(Workspace::files) {
            let Ok(file) = file.parse::<Uri>() else {
                continue;
            };
            if file == uri {
                continue;
            }
            if let Some(a) = self.document(&file) {
                add(&file, a);
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let lower = text.to_lowercase();
            if !words.iter().all(|w| lower.contains(w)) {
                continue;
            }
            if let Some(a) = self.analyze(&file, text) {
                add(&file, &a);
            }
        }
        Ok(serde_json::to_value(WorkspaceEdit::new(changes))?)
    }

    fn formatting(&self, params: serde_json::Value) -> Result<serde_json::Value, BoxError> {
        let params: DocumentFormattingParams = serde_json::from_value(params)?;
        let uri = params.text_document.uri;
        let Some(a) = self.document(&uri) else {
            return Ok(serde_json::Value::Null);
        };
        let options = params.options;
        let mut format_options = rstx::formatter::FormatOptions::default();
        format_options.trim_trailing_whitespace = options.trim_trailing_whitespace != Some(false);
        format_options.final_newline = options.insert_final_newline != Some(false)
            && options.trim_final_newlines != Some(false);
        let edits = rstx::formatter::edits(&a.doc, &format_options);
        if edits.is_empty() {
            return Ok(serde_json::json!([]));
        }
        // Keep the formatting only if the document stays the same.
        let formatted = rstx::formatter::apply(&a.text, &edits);
        let same = self
            .analyze(&uri, formatted)
            .is_some_and(|b| rstx::formatter::same_tree(&a.doc, &b.doc));
        if !same {
            return Err(Box::new(Failed(
                "rstx-lsp did not format the document: the result would parse differently"
                    .to_owned(),
            )));
        }
        let edits: Vec<TextEdit> = edits
            .into_iter()
            .map(|e| TextEdit::new(a.index.range(&a.text, e.range.start, e.range.end), e.text))
            .collect();
        Ok(serde_json::to_value(edits)?)
    }

    fn semantic_tokens(&self, params: serde_json::Value) -> Result<serde_json::Value, BoxError> {
        let params: SemanticTokensParams = serde_json::from_value(params)?;
        let tokens = self.document(&params.text_document.uri).map(|a| {
            SemanticTokensResult::Tokens(SemanticTokens {
                result_id: None,
                data: semantic::tokens(a),
            })
        });
        Ok(serde_json::to_value(tokens)?)
    }

    /// `rstx/docstring`: a Python docstring (`docstring`, in the
    /// convention `style`: `auto`, `google`, `numpy` or `rest`) as
    /// Markdown, for a client's hover over Python code.
    fn docstring(&self, params: &serde_json::Value) -> Result<serde_json::Value, BoxError> {
        use rstx::docstring::{DocstringOptions, DocstringStyle};
        let text = params
            .get("docstring")
            .and_then(serde_json::Value::as_str)
            .ok_or("missing docstring")?;
        let mut options = DocstringOptions::default();
        options.style = match params.get("style").and_then(serde_json::Value::as_str) {
            None | Some("auto") => DocstringStyle::Auto,
            Some("google") => DocstringStyle::Google,
            Some("numpy") => DocstringStyle::Numpy,
            Some("rest") => DocstringStyle::Rest,
            Some(other) => return Err(format!("unknown docstring style {other}").into()),
        };
        let mut opts = rstx::ParseOptions::default();
        opts.language_code.clone_from(&self.settings.language_code);
        opts.dialect = rstx::Dialect::SphinxSubset;
        opts.doctitle_xform = false;
        opts.default_role.clone_from(&self.settings.default_role);
        let doc = rstx::docstring::parse(text, &options, &opts)?;
        let markdown = rstx::markdown::to_string(&doc, &rstx::markdown::MarkdownOptions::default());
        Ok(serde_json::json!({ "markdown": markdown }))
    }

    fn hover(&self, params: serde_json::Value) -> Result<serde_json::Value, BoxError> {
        let params: HoverParams = serde_json::from_value(params)?;
        let position = params.text_document_position_params;
        let hover = self.document(&position.text_document.uri).and_then(|a| {
            let offset = a.index.offset(&a.text, position.position);
            let (target, start, end) = a.definition_at(offset)?;
            let text = a.describe(target);
            (!text.is_empty()).then(|| Hover {
                contents: HoverContents::Markup(MarkupContent {
                    kind: MarkupKind::Markdown,
                    value: text,
                }),
                range: Some(a.index.range(&a.text, start, end)),
            })
        });
        Ok(serde_json::to_value(hover)?)
    }
}

/// A request that could not be done (`RequestFailed`), with the reason.
#[derive(Debug)]
struct Failed(String);

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for Failed {}

fn publish(uri: Uri, diagnostics: Vec<lsp_types::Diagnostic>) -> Message {
    let params = PublishDiagnosticsParams {
        uri,
        diagnostics,
        version: None,
    };
    Message::Notification(Notification::new(
        PublishDiagnostics::METHOD.to_owned(),
        params,
    ))
}

fn invalid_params(id: RequestId, message: &str) -> Response {
    Response::new_err(
        id,
        lsp_server::ErrorCode::InvalidParams as i32,
        message.to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(uri: &str) -> Notification {
        Notification::new(
            DidChangeTextDocument::METHOD.to_owned(),
            serde_json::json!({"textDocument": {"uri": uri, "version": 1}, "contentChanges": []}),
        )
    }

    #[test]
    fn later_changes_supersede_earlier_ones() {
        let next = |n: Notification| Some(Message::Notification(n));
        assert!(superseded(
            &change("file:///a"),
            next(change("file:///a")).as_ref()
        ));
        assert!(!superseded(
            &change("file:///a"),
            next(change("file:///b")).as_ref()
        ));
        assert!(!superseded(&change("file:///a"), None));
        // A request in between is about the earlier text.
        let request = Message::Request(Request::new(
            RequestId::from(1),
            HoverRequest::METHOD.to_owned(),
            serde_json::json!({}),
        ));
        assert!(!superseded(&change("file:///a"), Some(&request)));
    }
}
