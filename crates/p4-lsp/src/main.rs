//! `p4-lsp`: the language server for `.p4` layouts.
//!
//! Speaks LSP over stdio. Diagnostics, completion and hover come from `p4_lang`,
//! the same code `push4 check` uses. Editors never need a Rust toolchain once
//! this binary is installed.

use std::collections::HashMap;

use p4_lang::{editor, Diag};
use tower_lsp_server::jsonrpc::Result;
use tower_lsp_server::ls_types::*;
use tower_lsp_server::{Client, LanguageServer, LspService, Server};

const TRIGGERS: &[&str] = &[" ", "(", ",", "+", "|", "#", ">"];
const SOURCE: &str = "p4";

#[derive(Debug, Default)]
struct Backend {
    client: Option<Client>,
    docs: std::sync::Mutex<HashMap<String, String>>,
}

impl Backend {
    fn new(client: Client) -> Self {
        Backend { client: Some(client), docs: std::sync::Mutex::new(HashMap::new()) }
    }

    fn text(&self, uri: &Uri) -> Option<String> {
        self.docs.lock().ok()?.get(uri.as_str()).cloned()
    }

    async fn publish(&self, uri: Uri, text: &str) {
        if let Some(client) = &self.client {
            let diags = diagnostics_for(&uri, text);
            client.publish_diagnostics(uri, diags, None).await;
        }
    }
}

// ---------------------------------------------------------------------------------------
// Positions and protocol conversion

fn clamp(src: &str, mut offset: usize) -> usize {
    offset = offset.min(src.len());
    while !src.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

fn offset_to_position(src: &str, offset: usize) -> Position {
    let offset = clamp(src, offset);
    let before = &src[..offset];
    let line = before.bytes().filter(|b| *b == b'\n').count() as u32;
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let character = src[line_start..offset].encode_utf16().count() as u32;
    Position { line, character }
}

fn position_to_offset(src: &str, position: Position) -> usize {
    let mut line_start = 0usize;
    for _ in 0..position.line {
        match src[line_start..].find('\n') {
            Some(i) => line_start += i + 1,
            None => return src.len(),
        }
    }
    let line_end = src[line_start..].find('\n').map_or(src.len(), |i| line_start + i);
    let mut utf16 = 0u32;
    let mut offset = line_start;
    for ch in src[line_start..line_end].chars() {
        if utf16 >= position.character {
            break;
        }
        utf16 += ch.len_utf16() as u32;
        offset += ch.len_utf8();
    }
    offset
}

fn span_to_range(src: &str, span: &std::ops::Range<usize>) -> Range {
    let start = clamp(src, span.start);
    let end = clamp(src, span.end.max(start));
    Range { start: offset_to_position(src, start), end: offset_to_position(src, end) }
}

fn diagnostics_for(uri: &Uri, src: &str) -> Vec<Diagnostic> {
    let Err(diags) = p4_lang::compile(src) else {
        return Vec::new();
    };
    diags.iter().map(|d| diagnostic(uri, src, d)).collect()
}

fn diagnostic(uri: &Uri, src: &str, d: &Diag) -> Diagnostic {
    let mut message = d.message.clone();
    if let Some(help) = &d.help {
        message.push_str("\nhelp: ");
        message.push_str(help);
    }
    let related = if d.notes.is_empty() {
        None
    } else {
        Some(
            d.notes
                .iter()
                .map(|(span, label)| DiagnosticRelatedInformation {
                    location: Location { uri: uri.clone(), range: span_to_range(src, span) },
                    message: label.clone(),
                })
                .collect(),
        )
    };
    Diagnostic {
        range: span_to_range(src, &d.span),
        severity: Some(DiagnosticSeverity::ERROR),
        code: None,
        code_description: None,
        source: Some(SOURCE.to_string()),
        message,
        related_information: related,
        tags: None,
        data: None,
    }
}

fn completion_kind(kind: editor::CompletionKind) -> CompletionItemKind {
    use editor::CompletionKind as K;
    match kind {
        K::Keyword | K::Action => CompletionItemKind::KEYWORD,
        K::Effect => CompletionItemKind::FUNCTION,
        K::Color | K::Palette => CompletionItemKind::COLOR,
        K::Constant | K::Media => CompletionItemKind::CONSTANT,
        K::Key | K::Layer => CompletionItemKind::VALUE,
        K::Modifier => CompletionItemKind::TYPE_PARAMETER,
        K::Mouse => CompletionItemKind::METHOD,
        K::Snippet => CompletionItemKind::SNIPPET,
        K::Property => CompletionItemKind::PROPERTY,
        K::Value => CompletionItemKind::VALUE,
        K::Text => CompletionItemKind::TEXT,
    }
}

fn completion_item(edit: &TextEdit, item: editor::CompletionItem, index: usize) -> CompletionItem {
    CompletionItem {
        label: item.label,
        kind: Some(completion_kind(item.kind)),
        detail: Some(item.detail),
        documentation: Some(Documentation::MarkupContent(MarkupContent {
            kind: MarkupKind::Markdown,
            value: item.documentation,
        })),
        sort_text: Some(format!("{index:04}")),
        insert_text: Some(item.insert_text.clone()),
        insert_text_format: Some(if item.snippet { InsertTextFormat::SNIPPET } else { InsertTextFormat::PLAIN_TEXT }),
        text_edit: Some(CompletionTextEdit::Edit(TextEdit { range: edit.range, new_text: item.insert_text })),
        ..Default::default()
    }
}

#[allow(deprecated)]
fn document_symbol(symbol: editor::SymbolInfo, src: &str) -> DocumentSymbol {
    use editor::SymbolKind as K;
    let kind = match symbol.kind {
        K::Layer => SymbolKind::CLASS,
        K::Combo => SymbolKind::FUNCTION,
        K::Key => SymbolKind::FIELD,
    };
    DocumentSymbol {
        name: symbol.name,
        detail: symbol.detail,
        kind,
        tags: None,
        deprecated: None,
        range: span_to_range(src, &symbol.span),
        selection_range: span_to_range(src, &symbol.selection),
        children: if symbol.children.is_empty() {
            None
        } else {
            Some(symbol.children.into_iter().map(|child| document_symbol(child, src)).collect())
        },
    }
}

// ---------------------------------------------------------------------------------------
// LSP implementation

impl LanguageServer for Backend {
    async fn initialize(&self, _: InitializeParams) -> Result<InitializeResult> {
        Ok(InitializeResult {
            server_info: Some(ServerInfo {
                name: "p4-lsp".to_string(),
                version: Some(env!("CARGO_PKG_VERSION").to_string()),
            }),
            capabilities: ServerCapabilities {
                text_document_sync: Some(TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)),
                completion_provider: Some(CompletionOptions {
                    resolve_provider: Some(false),
                    trigger_characters: Some(TRIGGERS.iter().map(|s| s.to_string()).collect()),
                    ..Default::default()
                }),
                hover_provider: Some(HoverProviderCapability::Simple(true)),
                document_symbol_provider: Some(OneOf::Left(true)),
                folding_range_provider: Some(FoldingRangeProviderCapability::Simple(true)),
                ..Default::default()
            },
            ..Default::default()
        })
    }

    async fn initialized(&self, _: InitializedParams) {}

    async fn shutdown(&self) -> Result<()> {
        Ok(())
    }

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        let doc = params.text_document;
        if let Ok(mut docs) = self.docs.lock() {
            docs.insert(doc.uri.as_str().to_string(), doc.text.clone());
        }
        self.publish(doc.uri, &doc.text).await;
    }

    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        let uri = params.text_document.uri;
        let Some(change) = params.content_changes.into_iter().last() else {
            return;
        };
        if let Ok(mut docs) = self.docs.lock() {
            docs.insert(uri.as_str().to_string(), change.text.clone());
        }
        self.publish(uri, &change.text).await;
    }

    async fn did_close(&self, params: DidCloseTextDocumentParams) {
        let uri = params.text_document.uri;
        if let Ok(mut docs) = self.docs.lock() {
            docs.remove(uri.as_str());
        }
        if let Some(client) = &self.client {
            client.publish_diagnostics(uri, Vec::new(), None).await;
        }
    }

    async fn completion(&self, params: CompletionParams) -> Result<Option<CompletionResponse>> {
        let position = params.text_document_position.position;
        let uri = params.text_document_position.text_document.uri;
        let Some(text) = self.text(&uri) else {
            return Ok(None);
        };
        let offset = position_to_offset(&text, position);
        let list = editor::completions(&text, offset);
        let edit = TextEdit { range: span_to_range(&text, &list.replace), new_text: String::new() };
        let items = list.items.into_iter().enumerate().map(|(i, item)| completion_item(&edit, item, i)).collect();
        Ok(Some(CompletionResponse::Array(items)))
    }

    async fn hover(&self, params: HoverParams) -> Result<Option<Hover>> {
        let position = params.text_document_position_params.position;
        let uri = params.text_document_position_params.text_document.uri;
        let Some(text) = self.text(&uri) else {
            return Ok(None);
        };
        let offset = position_to_offset(&text, position);
        Ok(editor::hover(&text, offset).map(|h| Hover {
            contents: HoverContents::Markup(MarkupContent { kind: MarkupKind::Markdown, value: h.markdown }),
            range: Some(span_to_range(&text, &h.span)),
        }))
    }

    async fn document_symbol(&self, params: DocumentSymbolParams) -> Result<Option<DocumentSymbolResponse>> {
        let uri = params.text_document.uri;
        let Some(text) = self.text(&uri) else {
            return Ok(None);
        };
        let symbols: Vec<DocumentSymbol> =
            editor::document_symbols(&text).into_iter().map(|s| document_symbol(s, &text)).collect();
        Ok(Some(DocumentSymbolResponse::Nested(symbols)))
    }

    async fn folding_range(&self, params: FoldingRangeParams) -> Result<Option<Vec<FoldingRange>>> {
        let uri = params.text_document.uri;
        let Some(text) = self.text(&uri) else {
            return Ok(None);
        };
        let ranges = editor::folding_ranges(&text)
            .into_iter()
            .map(|span| {
                let start = offset_to_position(&text, span.start);
                let end = offset_to_position(&text, span.end.saturating_sub(1));
                FoldingRange {
                    start_line: start.line,
                    start_character: None,
                    end_line: end.line,
                    end_character: None,
                    kind: None,
                    collapsed_text: None,
                }
            })
            .collect();
        Ok(Some(ranges))
    }
}

fn usage() {
    eprintln!(
        "p4-lsp {}\n\nLanguage server for Push-4 .p4 configs.\n\nUsage: p4-lsp [--stdio]\n\nEditors start this over stdio. Hover docs, completion and diagnostics\ncome from the same compiler as `push4 check`.",
        env!("CARGO_PKG_VERSION")
    );
}

#[tokio::main]
async fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--version" | "-V") => {
            println!("p4-lsp {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some("--help" | "-h") => {
            usage();
            return;
        }
        Some("--stdio") | None => {}
        Some(other) => {
            eprintln!("p4-lsp: unknown option `{other}`\n");
            usage();
            std::process::exit(2);
        }
    }
    let (service, socket) = LspService::new(Backend::new);
    Server::new(tokio::io::stdin(), tokio::io::stdout(), socket).serve(service).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_use_utf16_columns() {
        let src = "a😀b\nnext";
        assert_eq!(offset_to_position(src, src.find('b').unwrap()), Position { line: 0, character: 3 });
        assert_eq!(position_to_offset(src, Position { line: 0, character: 3 }), src.find('b').unwrap());
        assert_eq!(position_to_offset(src, Position { line: 1, character: 2 }), src.find("xt").unwrap());
        assert_eq!(position_to_offset(src, Position { line: 99, character: 0 }), src.len());
    }

    #[test]
    fn spans_outside_or_inside_multibyte_text_are_clamped() {
        let src = "é\nx";
        let range = span_to_range(src, &(0..src.len() + 20));
        assert_eq!(range.start, Position { line: 0, character: 0 });
        assert_eq!(range.end, Position { line: 1, character: 1 });
    }

    #[test]
    fn compiler_errors_become_lsp_diagnostics_with_help_and_notes() {
        let uri: Uri = "file:///tmp/layout.p4".parse().unwrap();
        let src = "layer main {\n  k1 media mutee\n}\n";
        let diags = diagnostics_for(&uri, src);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].severity, Some(DiagnosticSeverity::ERROR));
        assert_eq!(diags[0].source.as_deref(), Some("p4"));
        assert!(diags[0].message.contains("unknown media key"), "{}", diags[0].message);
        assert!(diags[0].message.contains("help:"), "{}", diags[0].message);
        assert_eq!(diags[0].range.start.line, 1);
        assert!(diagnostics_for(&uri, "layer main { k1 none }").is_empty());
    }

    #[test]
    fn completion_items_use_snippets_for_complex_insertions() {
        let src = "layer main {\n  k1 ";
        let list = editor::completions(src, src.len());
        let edit = TextEdit { range: span_to_range(src, &list.replace), new_text: String::new() };
        let items: Vec<CompletionItem> =
            list.items.into_iter().enumerate().map(|(i, item)| completion_item(&edit, item, i)).collect();
        let tap = items.iter().find(|i| i.label == "tap").unwrap();
        assert_eq!(tap.insert_text_format, Some(InsertTextFormat::SNIPPET));
        assert_eq!(tap.sort_text.as_deref(), Some("0001"));
        let media = items.iter().find(|i| i.label == "media").unwrap();
        assert_eq!(media.insert_text_format, Some(InsertTextFormat::PLAIN_TEXT));
        assert!(matches!(media.documentation, Some(Documentation::MarkupContent(_))));
    }
}
