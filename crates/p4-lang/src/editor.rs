//! Editor intelligence for `.p4`: context-aware completion, hover documentation,
//! outline symbols and folding ranges.
//!
//! The language server is a thin protocol wrapper around these functions, so the
//! tests here exercise the same logic VS Code and Vim/Neovim see.

use crate::lexer::{self, Tok, Unit};
use crate::parser;
use crate::{docs, names, Span};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionKind {
    Keyword,
    Action,
    Effect,
    Color,
    Constant,
    Key,
    Media,
    Modifier,
    Mouse,
    Snippet,
    Property,
    Value,
    Layer,
    Palette,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    pub detail: String,
    pub documentation: String,
    pub kind: CompletionKind,
    /// Text inserted when this item is chosen. Snippet syntax is used when `snippet` is true.
    pub insert_text: String,
    pub snippet: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionList {
    /// The byte span the chosen item replaces.
    pub replace: Span,
    pub items: Vec<CompletionItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverInfo {
    pub span: Span,
    pub markdown: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SymbolKind {
    Layer,
    Combo,
    Key,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolInfo {
    pub name: String,
    pub detail: Option<String>,
    pub kind: SymbolKind,
    pub span: Span,
    pub selection: Span,
    pub children: Vec<SymbolInfo>,
}

// ---------------------------------------------------------------------------------------
// File facts used for dynamic names

#[derive(Debug, Default, Clone)]
struct FileInfo {
    palette: Vec<(String, Option<String>)>,
    layers: Vec<(String, Option<String>)>,
}

fn file_info(src: &str) -> FileInfo {
    let Ok(tokens) = lexer::lex(src) else {
        return FileInfo::default();
    };
    let (file, _) = parser::parse(&tokens, src.len());
    let slice = |span: &Span| src.get(span.clone()).map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "));
    let mut info = FileInfo {
        palette: file.palette.iter().map(|(name, color)| (name.v.clone(), slice(&color.span))).collect(),
        layers: file
            .layers
            .iter()
            .map(|layer| (layer.name.v.clone(), layer.color.as_ref().and_then(|c| slice(&c.span))))
            .collect(),
    };
    // The parser drops an unfinished layer (for example the one being edited).
    // Pick up every top-level `layer NAME` that starts a line so layer references
    // still complete inside it.
    let mut depth = 0i32;
    let mut last_end = 0usize;
    for (i, (tok, span)) in tokens.iter().enumerate() {
        if depth == 0 && is_word(tok, "layer") && src[last_end..span.start].contains('\n') {
            if let Some(name) = tokens.get(i + 1).and_then(|(t, _)| ident(t)) {
                if !info.layers.iter().any(|(n, _)| n == name) {
                    info.layers.push((name.to_string(), None));
                }
            }
        }
        match tok {
            Tok::Sym('{') => depth += 1,
            Tok::Sym('}') => depth = (depth - 1).max(0),
            _ => {}
        }
        last_end = span.end;
    }
    info
}

// ---------------------------------------------------------------------------------------
// Public analysis: completion

fn clamp_boundary(src: &str, offset: usize) -> usize {
    let mut offset = offset.min(src.len());
    while !src.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

fn line_start_of(src: &str, offset: usize) -> usize {
    src[..offset].rfind('\n').map_or(0, |i| i + 1)
}

/// A `#` (plus up to six hex digits) being typed at the cursor. The lexer treats a
/// partial colour as a comment, so completion has to spot this before lexing.
fn trailing_color_partial(src: &str, offset: usize) -> Option<(usize, &str)> {
    let start = line_start_of(src, offset);
    let before = &src[start..offset];
    let bytes = before.as_bytes();
    let mut i = bytes.len();
    while i > 0 && bytes[i - 1].is_ascii_hexdigit() {
        i -= 1;
    }
    if i > 0 && bytes[i - 1] == b'#' && bytes.len() - i <= 6 {
        Some((start + i - 1, &before[i - 1..]))
    } else {
        None
    }
}

/// True when the cursor sits after a `#` that starts a comment (not a `#rrggbb`).
fn in_comment(text: &str) -> bool {
    let b = text.as_bytes();
    let mut i = 0;
    let mut in_string = false;
    while i < b.len() {
        if in_string {
            match b[i] {
                b'\\' => i += 2,
                b'"' => {
                    in_string = false;
                    i += 1;
                }
                _ => i += 1,
            }
            continue;
        }
        match b[i] {
            b'"' => {
                in_string = true;
                i += 1;
            }
            b'#' => {
                let hex = b.get(i + 1..i + 7).filter(|h| h.iter().all(u8::is_ascii_hexdigit));
                let after_ident = b.get(i + 7).is_some_and(|&c| c.is_ascii_alphanumeric() || c == b'_');
                if hex.is_some() && !after_ident {
                    i += 7;
                } else {
                    return true;
                }
            }
            _ => i += 1,
        }
    }
    false
}

/// Completions for `src` at byte `offset`. The caller filters items by the text
/// between `replace.start` and the cursor, if the editor does client-side filtering.
pub fn completions(src: &str, offset: usize) -> CompletionList {
    let offset = clamp_boundary(src, offset);
    let empty = |replace: Span| CompletionList { replace, items: Vec::new() };

    // A partial true-colour value is lexed as a comment; handle it first.
    if let Some((start, _)) = trailing_color_partial(src, offset) {
        let Ok(tokens) = lexer::lex(&src[..start]) else {
            return empty(start..offset);
        };
        let info = file_info(src);
        let expect = analyze_tokens(src, &tokens, offset);
        if let Expect::Color { allow_layer } = expect {
            return CompletionList { replace: start..offset, items: color_items(allow_layer, &info) };
        }
        return empty(start..offset);
    }

    let line_start = line_start_of(src, offset);
    if in_comment(&src[line_start..offset]) {
        return empty(offset..offset);
    }
    let Ok(tokens) = lexer::lex(&src[..offset]) else {
        return empty(offset..offset);
    };
    let mut replace = offset..offset;
    let mut context_len = tokens.len();
    if let Some((tok, span)) = tokens.last() {
        if span.end == offset && matches!(tok, Tok::Ident(_) | Tok::Num(..) | Tok::Color(_)) {
            replace = span.clone();
            context_len -= 1;
        }
    }
    let info = file_info(src);
    let expect = analyze_tokens(src, &tokens[..context_len], offset);
    CompletionList { replace, items: items_for(&expect, &info) }
}

// ---------------------------------------------------------------------------------------
// Completion contexts

#[derive(Debug, Clone, PartialEq, Eq)]
enum Expect {
    TopLevel,
    DeviceTemplate,
    SettingName,
    SettingValue(String),
    PaletteTemplate,
    PaletteEntry,
    Color { allow_layer: bool },
    LayerTemplate,
    LayerHeaderField,
    IdleEffect,
    PressEffect,
    EffectArg { effect: String, idle: bool, index: usize },
    DimPercent,
    DimComma,
    KeyName,
    Binding,
    Action,
    NeedHold,
    HoldKeyword,
    AfterBinding,
    MediaKey,
    MouseVerb,
    MouseButton,
    MidiKind,
    TypeText,
    WaitDuration,
    LayerOp,
    LayerNameRef,
    Shortcut { after_plus: bool, has_key: bool },
    RepeatDuration,
    ComboTemplate,
    ComboAfterKey,
    ComboKey,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlockKind {
    Device,
    Palette,
    Layer,
    Macro,
}

#[derive(Debug, Clone, Copy)]
struct Block {
    kind: BlockKind,
    /// Token index of its opening `{`.
    open: usize,
}

fn is_sym(tok: &Tok, c: char) -> bool {
    matches!(tok, Tok::Sym(x) if *x == c)
}

fn is_word(tok: &Tok, w: &str) -> bool {
    matches!(tok, Tok::Ident(s) if s == w)
}

fn ident(tok: &Tok) -> Option<&str> {
    match tok {
        Tok::Ident(s) => Some(s.as_str()),
        _ => None,
    }
}

fn key_token(tok: &Tok) -> Option<usize> {
    ident(tok).and_then(parser::key_index)
}

/// Walk the tokens and work out which blocks are open. `root_start` is the first
/// token of the current top-level item (or the next position after a closed block).
fn scan_blocks(tokens: &[(Tok, Span)]) -> (Vec<Block>, usize) {
    let mut stack: Vec<Block> = Vec::new();
    let mut root_start = 0;
    for (i, (tok, _)) in tokens.iter().enumerate() {
        match tok {
            Tok::Sym('{') => {
                let kind = if stack.is_empty() {
                    let first = tokens[root_start..i].iter().find_map(|(t, _)| ident(t));
                    match first {
                        Some("device") => BlockKind::Device,
                        Some("palette") => BlockKind::Palette,
                        Some("layer") => BlockKind::Layer,
                        _ => BlockKind::Macro,
                    }
                } else {
                    BlockKind::Macro
                };
                stack.push(Block { kind, open: i });
            }
            Tok::Sym('}') => {
                if stack.pop().is_some() && stack.is_empty() {
                    root_start = i + 1;
                }
            }
            _ => {}
        }
    }
    (stack, root_start)
}

fn analyze_tokens(src: &str, tokens: &[(Tok, Span)], offset: usize) -> Expect {
    let (stack, root_start) = scan_blocks(tokens);
    let Some(block) = stack.last() else {
        return analyze_root(&tokens[root_start..]);
    };
    match block.kind {
        BlockKind::Device => analyze_device(&tokens[block.open + 1..]),
        BlockKind::Palette => analyze_palette(&tokens[block.open + 1..]),
        BlockKind::Layer => {
            let line_start = line_start_of(src, offset);
            let first_line = tokens.partition_point(|(_, span)| span.start < line_start);
            let start = first_line.max(block.open + 1);
            analyze_layer_line(&tokens[start..])
        }
        BlockKind::Macro => analyze_macro(&tokens[block.open + 1..]),
    }
}

fn analyze_root(tokens: &[(Tok, Span)]) -> Expect {
    let Some(first) = tokens.first().and_then(|(t, _)| ident(t)) else {
        return Expect::TopLevel;
    };
    match first {
        "device" => {
            if tokens.len() == 1 {
                Expect::DeviceTemplate
            } else {
                Expect::None
            }
        }
        "palette" => {
            if tokens.len() == 1 {
                Expect::PaletteTemplate
            } else {
                Expect::None
            }
        }
        "layer" => {
            if tokens.len() == 1 {
                Expect::LayerTemplate
            } else if tokens.len() == 2 {
                Expect::LayerHeaderField
            } else {
                analyze_layer_header(&tokens[2..])
            }
        }
        "combo" => analyze_combo(&tokens[1..]),
        _ => Expect::TopLevel,
    }
}

fn analyze_device(tokens: &[(Tok, Span)]) -> Expect {
    let mut i = 0;
    loop {
        if i >= tokens.len() {
            return Expect::SettingName;
        }
        let Some(name) = ident(&tokens[i].0) else {
            return Expect::SettingName;
        };
        let name = name.to_string();
        i += 1;
        if i >= tokens.len() {
            return Expect::SettingValue(name);
        }
        if matches!(tokens[i].0, Tok::Num(..)) {
            i += 1;
        } else {
            return Expect::SettingValue(name);
        }
    }
}

fn analyze_palette(tokens: &[(Tok, Span)]) -> Expect {
    let mut i = 0;
    loop {
        if i >= tokens.len() {
            return Expect::PaletteEntry;
        }
        if ident(&tokens[i].0).is_none() {
            return Expect::None;
        }
        i += 1;
        if i >= tokens.len() {
            return Expect::Color { allow_layer: false };
        }
        if let Err(expect) = parse_color(tokens, &mut i, false) {
            return expect;
        }
    }
}

fn analyze_layer_header(tokens: &[(Tok, Span)]) -> Expect {
    let mut i = 0;
    loop {
        if i >= tokens.len() {
            return Expect::LayerHeaderField;
        }
        let Some(field) = ident(&tokens[i].0) else {
            return Expect::None;
        };
        match field {
            "color" => {
                i += 1;
                if let Err(expect) = parse_color(tokens, &mut i, false) {
                    return expect;
                }
            }
            "idle" | "press" => {
                let idle = field == "idle";
                i += 1;
                if let Err(expect) = parse_effect(tokens, &mut i, idle) {
                    return expect;
                }
            }
            _ => return Expect::None,
        }
    }
}

fn effect_context(idle: bool) -> Expect {
    if idle {
        Expect::IdleEffect
    } else {
        Expect::PressEffect
    }
}

fn parse_color(tokens: &[(Tok, Span)], i: &mut usize, allow_layer: bool) -> Result<(), Expect> {
    if *i >= tokens.len() {
        return Err(Expect::Color { allow_layer });
    }
    match &tokens[*i].0 {
        Tok::Color(_) => {
            *i += 1;
            Ok(())
        }
        Tok::Ident(w) if w == "dim" => {
            *i += 1;
            if *i >= tokens.len() {
                // `dim` without `(` yet. Offer colours for the argument; the completion
                // snippet for `dim` already inserts its parentheses.
                return Err(Expect::Color { allow_layer });
            }
            if !is_sym(&tokens[*i].0, '(') {
                return Err(Expect::Color { allow_layer });
            }
            *i += 1;
            if *i >= tokens.len() {
                return Err(Expect::Color { allow_layer });
            }
            parse_color(tokens, i, allow_layer)?;
            if *i >= tokens.len() {
                return Err(Expect::DimComma);
            }
            if is_sym(&tokens[*i].0, ',') {
                *i += 1;
                if *i >= tokens.len() {
                    return Err(Expect::DimPercent);
                }
                if matches!(tokens[*i].0, Tok::Num(..)) {
                    *i += 1;
                } else {
                    return Err(Expect::DimPercent);
                }
            }
            if *i >= tokens.len() {
                return Err(Expect::None);
            }
            if is_sym(&tokens[*i].0, ')') {
                *i += 1;
                return Ok(());
            }
            Err(Expect::None)
        }
        Tok::Ident(_) => {
            *i += 1;
            Ok(())
        }
        _ => Err(Expect::Color { allow_layer }),
    }
}

fn parse_effect(tokens: &[(Tok, Span)], i: &mut usize, idle: bool) -> Result<(), Expect> {
    if *i >= tokens.len() {
        return Err(effect_context(idle));
    }
    let Some(name) = ident(&tokens[*i].0).map(str::to_string) else {
        return Err(effect_context(idle));
    };
    if !is_effect_name(&name, idle) {
        return Err(effect_context(idle));
    }
    *i += 1;
    if *i >= tokens.len() || !is_sym(&tokens[*i].0, '(') {
        return Ok(());
    }
    *i += 1;
    let mut arg = 0usize;
    loop {
        if *i >= tokens.len() {
            return Err(Expect::EffectArg { effect: name, idle, index: arg });
        }
        if is_sym(&tokens[*i].0, ')') {
            *i += 1;
            return Ok(());
        }
        if docs::is_color_arg(&name, idle, arg) {
            parse_color(tokens, i, true)?;
        } else {
            // Duration, speed, brightness: one number token. Unknown argument shapes are
            // consumed too so the cursor after them still reaches the next field.
            *i += 1;
        }
        if *i >= tokens.len() {
            return Err(Expect::None);
        }
        if is_sym(&tokens[*i].0, ',') {
            *i += 1;
            arg += 1;
            if *i >= tokens.len() {
                return Err(Expect::EffectArg { effect: name, idle, index: arg });
            }
            continue;
        }
        if is_sym(&tokens[*i].0, ')') {
            *i += 1;
            return Ok(());
        }
        return Err(Expect::None);
    }
}

fn is_effect_name(name: &str, idle: bool) -> bool {
    if idle {
        matches!(name, "off" | "solid" | "breathe" | "rainbow" | "gradient")
    } else {
        matches!(name, "none" | "flash" | "fade" | "ripple")
    }
}

fn analyze_combo(tokens: &[(Tok, Span)]) -> Expect {
    if tokens.is_empty() {
        return Expect::ComboTemplate;
    }
    let mut i = 0;
    loop {
        if i >= tokens.len() {
            return if i == 0 { Expect::ComboTemplate } else { Expect::ComboAfterKey };
        }
        if key_token(&tokens[i].0).is_none() {
            return Expect::None;
        }
        i += 1;
        if i >= tokens.len() {
            return Expect::ComboAfterKey;
        }
        if is_sym(&tokens[i].0, '+') {
            i += 1;
            if i >= tokens.len() {
                return Expect::ComboKey;
            }
            continue;
        }
        if matches!(tokens[i].0, Tok::Arrow) {
            i += 1;
            if i >= tokens.len() {
                return Expect::Binding;
            }
            return analyze_binding(&tokens[i..]);
        }
        return Expect::ComboAfterKey;
    }
}

fn analyze_layer_line(tokens: &[(Tok, Span)]) -> Expect {
    let Some(first) = tokens.first() else {
        return Expect::KeyName;
    };
    if key_token(&first.0).is_some() {
        analyze_binding(&tokens[1..])
    } else {
        Expect::KeyName
    }
}

fn analyze_macro(tokens: &[(Tok, Span)]) -> Expect {
    let mut i = 0;
    loop {
        if i >= tokens.len() {
            return Expect::Action;
        }
        match parse_action(tokens, &mut i) {
            Ok(()) => {}
            Err(expect) => return expect,
        }
    }
}

fn analyze_binding(tokens: &[(Tok, Span)]) -> Expect {
    if tokens.is_empty() {
        return Expect::Binding;
    }
    if is_word(&tokens[0].0, "none") {
        return Expect::AfterBinding;
    }
    let mut i = 0;
    if is_word(&tokens[0].0, "tap") {
        i = 1;
        if i >= tokens.len() {
            return Expect::Action;
        }
        if let Err(expect) = parse_action(tokens, &mut i) {
            return expect;
        }
        if i >= tokens.len() {
            return Expect::NeedHold;
        }
        if is_sym(&tokens[i].0, '|') {
            i += 1;
            if i >= tokens.len() {
                return Expect::HoldKeyword;
            }
        }
        if !is_word(&tokens[i].0, "hold") {
            return Expect::HoldKeyword;
        }
        i += 1;
        if i >= tokens.len() {
            return Expect::Action;
        }
        if let Err(expect) = parse_action(tokens, &mut i) {
            return expect;
        }
        return if i >= tokens.len() { Expect::AfterBinding } else { Expect::None };
    }
    if let Err(expect) = parse_action(tokens, &mut i) {
        return expect;
    }
    if i < tokens.len() && is_word(&tokens[i].0, "repeat") {
        i += 1;
        if i >= tokens.len() {
            return Expect::RepeatDuration;
        }
        if !matches!(tokens[i].0, Tok::Num(..)) {
            return Expect::RepeatDuration;
        }
    }
    Expect::AfterBinding
}

fn parse_action(tokens: &[(Tok, Span)], i: &mut usize) -> Result<(), Expect> {
    if *i >= tokens.len() {
        return Err(Expect::Action);
    }
    let tok = &tokens[*i].0;
    if is_sym(tok, '{') {
        let start = *i;
        let mut depth = 0i32;
        let mut j = start;
        while j < tokens.len() {
            if is_sym(&tokens[j].0, '{') {
                depth += 1;
            } else if is_sym(&tokens[j].0, '}') {
                depth -= 1;
                if depth == 0 {
                    *i = j + 1;
                    return Ok(());
                }
            }
            j += 1;
        }
        // The cursor is inside this macro block; the block scanner usually catches it,
        // but a nested block on the same line lands here.
        return Err(Expect::Action);
    }
    let Some(word) = ident(tok) else {
        return parse_shortcut(tokens, i);
    };
    match word {
        "media" => {
            *i += 1;
            if *i >= tokens.len() {
                return Err(Expect::MediaKey);
            }
            *i += 1;
            Ok(())
        }
        "mouse" => parse_mouse(tokens, i),
        "midi" => parse_midi(tokens, i),
        "type" => {
            *i += 1;
            if *i >= tokens.len() {
                return Err(Expect::TypeText);
            }
            if matches!(tokens[*i].0, Tok::Str(_)) {
                *i += 1;
                Ok(())
            } else {
                Err(Expect::TypeText)
            }
        }
        "wait" => {
            *i += 1;
            if *i >= tokens.len() {
                return Err(Expect::WaitDuration);
            }
            if matches!(tokens[*i].0, Tok::Num(..)) {
                *i += 1;
                Ok(())
            } else {
                Err(Expect::WaitDuration)
            }
        }
        "layer" => {
            *i += 1;
            if *i >= tokens.len() {
                return Err(Expect::LayerOp);
            }
            let Some(op) = ident(&tokens[*i].0) else {
                return Err(Expect::LayerOp);
            };
            *i += 1;
            match op {
                "next" | "prev" | "previous" => Ok(()),
                "to" | "toggle" | "while" => {
                    if *i >= tokens.len() {
                        return Err(Expect::LayerNameRef);
                    }
                    if ident(&tokens[*i].0).is_some() {
                        *i += 1;
                        Ok(())
                    } else {
                        Err(Expect::LayerNameRef)
                    }
                }
                _ => Err(Expect::LayerOp),
            }
        }
        "bootloader" => {
            *i += 1;
            Ok(())
        }
        "keydown" | "keyup" => {
            *i += 1;
            if *i >= tokens.len() {
                return Err(Expect::Shortcut { after_plus: false, has_key: false });
            }
            parse_shortcut(tokens, i)
        }
        "macro" => {
            *i += 1;
            if *i >= tokens.len() || !is_sym(&tokens[*i].0, '{') {
                return Err(Expect::Action);
            }
            parse_action(tokens, i)
        }
        _ => parse_shortcut(tokens, i),
    }
}

fn parse_shortcut(tokens: &[(Tok, Span)], i: &mut usize) -> Result<(), Expect> {
    let mut has_key = false;
    loop {
        if *i >= tokens.len() {
            return Err(Expect::Shortcut { after_plus: false, has_key });
        }
        let is_key = match &tokens[*i].0 {
            Tok::Ident(w) => names::key(w).is_some(),
            Tok::Num(n, Unit::None) if (0..=9).contains(n) => true,
            _ => return Err(Expect::Shortcut { after_plus: false, has_key }),
        };
        has_key |= is_key;
        *i += 1;
        if *i < tokens.len() && is_sym(&tokens[*i].0, '+') {
            *i += 1;
            if *i >= tokens.len() {
                return Err(Expect::Shortcut { after_plus: true, has_key });
            }
            continue;
        }
        return Ok(());
    }
}

/// `midi note N`, `midi cc N V`, `midi program N`, then any `velocity N` / `channel N`.
fn parse_midi(tokens: &[(Tok, Span)], i: &mut usize) -> Result<(), Expect> {
    *i += 1;
    let args = match tokens.get(*i).and_then(|t| ident(&t.0)) {
        Some("note") | Some("program") => 1,
        Some("cc") => 2,
        _ => return Err(Expect::MidiKind),
    };
    *i += 1;
    for _ in 0..args {
        if *i >= tokens.len() || !matches!(tokens[*i].0, Tok::Num(..) | Tok::Ident(_)) {
            return Err(Expect::None);
        }
        *i += 1;
    }
    while *i < tokens.len() && matches!(ident(&tokens[*i].0), Some("velocity" | "channel")) {
        *i += 1;
        if *i >= tokens.len() || !matches!(tokens[*i].0, Tok::Num(..)) {
            return Err(Expect::None);
        }
        *i += 1;
    }
    Ok(())
}

fn parse_mouse(tokens: &[(Tok, Span)], i: &mut usize) -> Result<(), Expect> {
    *i += 1;
    if *i >= tokens.len() {
        return Err(Expect::MouseVerb);
    }
    let Some(verb) = ident(&tokens[*i].0).map(str::to_string) else {
        return Err(Expect::MouseVerb);
    };
    if !matches!(verb.as_str(), "click" | "down" | "up" | "move" | "scroll") {
        return Err(Expect::MouseVerb);
    }
    *i += 1;
    match verb.as_str() {
        "click" | "down" | "up" => {
            if *i >= tokens.len() || ident(&tokens[*i].0).is_none() {
                return Err(Expect::MouseButton);
            }
            *i += 1;
            Ok(())
        }
        "move" => {
            if *i >= tokens.len() || !matches!(tokens[*i].0, Tok::Num(..)) {
                return Err(Expect::None);
            }
            *i += 1;
            if *i >= tokens.len() || !is_sym(&tokens[*i].0, ',') {
                return Err(Expect::None);
            }
            *i += 1;
            if *i >= tokens.len() || !matches!(tokens[*i].0, Tok::Num(..)) {
                return Err(Expect::None);
            }
            *i += 1;
            Ok(())
        }
        "scroll" => {
            if *i >= tokens.len() || !matches!(tokens[*i].0, Tok::Num(..)) {
                return Err(Expect::None);
            }
            *i += 1;
            Ok(())
        }
        _ => unreachable!(),
    }
}

// ---------------------------------------------------------------------------------------
// Turning expectations into completion items

fn from_doc(label: &str, insert_text: &str, snippet: bool, kind: CompletionKind, doc: docs::Doc) -> CompletionItem {
    CompletionItem {
        label: label.to_string(),
        detail: doc.signature.clone(),
        documentation: doc.markdown(),
        kind,
        insert_text: insert_text.to_string(),
        snippet,
    }
}

fn plain_doc(name: &str, summary: &str) -> docs::Doc {
    docs::Doc {
        name: name.to_string(),
        signature: name.to_string(),
        kind: "value",
        summary: summary.to_string(),
        details: Vec::new(),
        example: None,
    }
}

fn palette_doc(name: &str, info: &FileInfo) -> docs::Doc {
    let value = info.palette.iter().find(|(n, _)| n == name).and_then(|(_, c)| c.clone());
    let mut d = docs::Doc {
        name: name.to_string(),
        signature: name.to_string(),
        kind: "palette colour",
        summary: format!(
            "A named colour from this file's palette{}.",
            value.as_ref().map_or(String::new(), |v| format!(" (`{v}`)"))
        ),
        details: vec!["Use it anywhere a colour is accepted: `color`, LED effects and `dim(...)`.".to_string()],
        example: Some(format!("layer main color {name} {{ k1 media play_pause }}")),
    };
    if value.is_none() {
        d.summary = "A colour name declared in the file's `palette { ... }` block.".to_string();
    }
    d
}

fn layer_doc(name: &str, info: &FileInfo) -> docs::Doc {
    let found = info.layers.iter().position(|(n, _)| n == name);
    let (summary, detail) = match found {
        Some(i) => (
            format!("Layer `{name}`, number {} in this file.", i + 1),
            info.layers[i].1.as_ref().map_or_else(
                || "No `color` is set, so the layer colour defaults to white.".to_string(),
                |color| format!("Its colour is `{color}`."),
            ),
        ),
        None => (
            "A layer name.".to_string(),
            "Layer names come from the `layer NAME ...` declarations in this file.".to_string(),
        ),
    };
    docs::Doc {
        name: name.to_string(),
        signature: name.to_string(),
        kind: "layer",
        summary,
        details: vec![detail],
        example: Some(format!("layer to {name}")),
    }
}

fn color_items(allow_layer: bool, info: &FileInfo) -> Vec<CompletionItem> {
    let mut items = Vec::new();
    for (name, _) in &info.palette {
        items.push(from_doc(name, name, false, CompletionKind::Color, palette_doc(name, info)));
    }
    items.push(from_doc("#ff8800", "#${1:ff8800}", true, CompletionKind::Color, docs::color_hex()));
    for name in ["white", "black"] {
        if let Some(doc) = docs::color_name(name, allow_layer) {
            items.push(from_doc(name, name, false, CompletionKind::Color, doc));
        }
    }
    if allow_layer {
        if let Some(doc) = docs::color_name("layer", true) {
            items.push(from_doc("layer", "layer", false, CompletionKind::Color, doc));
        }
    }
    if let Some(doc) = docs::color_fn("dim") {
        items.push(from_doc("dim", "dim(${1:#ff8800})", true, CompletionKind::Effect, doc));
    }
    items
}

fn section_items() -> Vec<CompletionItem> {
    ["device", "palette", "layer", "combo"]
        .into_iter()
        .filter_map(|word| {
            let doc = docs::top_level(word)?;
            Some(from_doc(word, &format!("{word} "), false, CompletionKind::Keyword, doc))
        })
        .collect()
}

fn action_items() -> Vec<CompletionItem> {
    let mut items = Vec::new();
    let named = [
        ("media", "media ", false, CompletionKind::Action),
        ("mouse", "mouse ", false, CompletionKind::Mouse),
        ("midi", "midi ", false, CompletionKind::Action),
        ("type", "type \"${1:hello}\"", true, CompletionKind::Action),
        ("wait", "wait ${1:300ms}", true, CompletionKind::Action),
        ("layer", "layer ", false, CompletionKind::Action),
        ("bootloader", "bootloader", false, CompletionKind::Action),
        ("keydown", "keydown ", false, CompletionKind::Action),
        ("keyup", "keyup ", false, CompletionKind::Action),
        ("macro", "macro {\n  ${1:action}\n}", true, CompletionKind::Snippet),
    ];
    for (word, insert, snippet, kind) in named {
        if let Some(doc) = docs::action(word) {
            items.push(from_doc(word, insert, snippet, kind, doc));
        }
    }
    let block_doc = docs::Doc {
        name: "{ ... }".to_string(),
        signature: "{ action  action ... }".to_string(),
        kind: "macro",
        summary: "Run several actions in order when the key is pressed.".to_string(),
        details: vec!["Inside a macro, shortcuts and clicks become taps and `wait` pauses are allowed.".to_string()],
        example: Some("{ cmd+a  wait 30ms  cmd+c  type \"copied!\" }".to_string()),
    };
    items.push(from_doc("{ ... }", "{ ${1:action} }", true, CompletionKind::Snippet, block_doc));
    items.extend(shortcut_items(false, false));
    items
}

fn binding_items() -> Vec<CompletionItem> {
    let mut items = Vec::new();
    if let Some(doc) = docs::binding_keyword("none") {
        items.push(from_doc("none", "none", false, CompletionKind::Keyword, doc));
    }
    if let Some(doc) = docs::binding_keyword("tap") {
        items.push(from_doc("tap", "tap ${1:action} | hold ${2:action}", true, CompletionKind::Keyword, doc));
    }
    items.extend(action_items());
    items
}

fn shortcut_modifiers() -> Vec<CompletionItem> {
    docs::primary_modifier_names()
        .into_iter()
        .filter_map(|name| {
            let doc = docs::modifier(name)?;
            Some(from_doc(name, name, false, CompletionKind::Modifier, doc))
        })
        .collect()
}

fn shortcut_named_keys() -> Vec<CompletionItem> {
    let mut items = Vec::new();
    for name in docs::primary_key_names() {
        if let Some(doc) = docs::key(name) {
            items.push(from_doc(name, name, false, CompletionKind::Key, doc));
        }
    }
    items
}

fn shortcut_all_keys() -> Vec<CompletionItem> {
    let mut items = Vec::new();
    for c in ('a'..='z').chain('0'..='9') {
        let name = c.to_string();
        if let Some(doc) = docs::key(&name) {
            items.push(from_doc(&name, &name, false, CompletionKind::Key, doc));
        }
    }
    for n in 1..=24 {
        let name = format!("f{n}");
        if let Some(doc) = docs::key(&name) {
            items.push(from_doc(&name, &name, false, CompletionKind::Key, doc));
        }
    }
    items.extend(shortcut_named_keys());
    items
}

fn shortcut_items(after_plus: bool, has_key: bool) -> Vec<CompletionItem> {
    if !after_plus {
        let mut items = shortcut_modifiers();
        items.extend(shortcut_named_keys());
        items.extend((1..=24).filter_map(|n| {
            let name = format!("f{n}");
            docs::key(&name).map(|doc| from_doc(&name, &name, false, CompletionKind::Key, doc))
        }));
        return items;
    }
    let mut items = Vec::new();
    if !has_key {
        items.extend(shortcut_all_keys());
    }
    // Once a key is chosen, only modifiers can legally follow.
    items.extend(shortcut_modifiers());
    items
}

fn effect_items(idle: bool) -> Vec<CompletionItem> {
    let words: &[(&str, &str)] = if idle {
        &[
            ("off", "off"),
            ("solid", "solid(${1:dim(layer)})"),
            ("breathe", "breathe(${1:3s})"),
            ("rainbow", "rainbow(${1:24}, ${2:60})"),
            ("gradient", "gradient(${1:#0078ff})"),
        ]
    } else {
        &[
            ("none", "none"),
            ("flash", "flash(${1:150ms})"),
            ("fade", "fade(${1:300ms})"),
            ("ripple", "ripple(${1:400ms}, ${2:white})"),
        ]
    };
    words
        .iter()
        .filter_map(|(word, insert)| {
            let doc = if idle { docs::idle_effect(word) } else { docs::press_effect(word) }?;
            Some(from_doc(word, insert, insert.contains("${"), CompletionKind::Effect, doc))
        })
        .collect()
}

fn value_item(label: &str, insert: &str, summary: &str, kind: CompletionKind) -> CompletionItem {
    let doc = plain_doc(label, summary);
    CompletionItem {
        label: label.to_string(),
        detail: doc.signature.clone(),
        documentation: doc.markdown(),
        kind,
        insert_text: insert.to_string(),
        snippet: false,
    }
}

fn items_for(expect: &Expect, info: &FileInfo) -> Vec<CompletionItem> {
    match expect {
        Expect::TopLevel => section_items(),
        Expect::DeviceTemplate => {
            let doc = docs::Doc {
                name: "device { ... }".to_string(),
                signature: "device { ... }".to_string(),
                kind: "block",
                summary: "A starting device block with the default-like values filled in.".to_string(),
                details: vec!["Every setting is optional; change or remove any of them.".to_string()],
                example: Some("device {\n  tapping_term 200ms\n  combo_term 50ms\n  brightness 63%\n}".to_string()),
            };
            vec![from_doc(
                "{ settings }",
                "{\n  ${1:tapping_term 200ms}\n  combo_term 50ms\n  brightness 63%\n}",
                true,
                CompletionKind::Snippet,
                doc,
            )]
        }
        Expect::SettingName => ["tapping_term", "combo_term", "brightness"]
            .into_iter()
            .filter_map(|name| {
                let doc = docs::setting(name)?;
                let insert = match name {
                    "tapping_term" => "tapping_term ${1:200ms}",
                    "combo_term" => "combo_term ${1:50ms}",
                    _ => "brightness ${1:63%}",
                };
                Some(from_doc(name, insert, true, CompletionKind::Property, doc))
            })
            .collect(),
        Expect::SettingValue(name) => match name.as_str() {
            "tapping_term" => vec![value_item(
                "200ms",
                "200ms",
                "Default tapping term. 5–1275 ms in 5 ms steps.",
                CompletionKind::Value,
            )],
            "combo_term" => vec![value_item(
                "50ms",
                "50ms",
                "Default combo window. 5–1275 ms in 5 ms steps.",
                CompletionKind::Value,
            )],
            "brightness" => vec![
                value_item(
                    "63%",
                    "63%",
                    "A percentage from 0% to 100% (63% is about 160 of 255).",
                    CompletionKind::Value,
                ),
                value_item("160", "160", "A level from 0 to 255. The default is 160.", CompletionKind::Value),
            ],
            _ => docs::setting(name)
                .map(|doc| vec![from_doc(name, name, false, CompletionKind::Property, doc)])
                .unwrap_or_default(),
        },
        Expect::PaletteTemplate => {
            let doc = docs::top_level("palette").expect("palette is documented");
            vec![from_doc("{ colours }", "{\n  ${1:ocean} ${2:#0050ff}\n}", true, CompletionKind::Snippet, doc)]
        }
        Expect::PaletteEntry => {
            let doc = docs::Doc {
                name: "name #rrggbb".to_string(),
                signature: "name #rrggbb".to_string(),
                kind: "palette entry",
                summary: "Declare a colour name and its value inside `palette { ... }`.".to_string(),
                details: vec![
                    "Names can use letters, digits and underscores. Later colour positions can refer to them by name."
                        .to_string(),
                ],
                example: Some("palette {\n  ocean #0050ff\n}".to_string()),
            };
            vec![from_doc("name #rrggbb", "${1:name} ${2:#ff8800}", true, CompletionKind::Snippet, doc)]
        }
        Expect::Color { allow_layer } => color_items(*allow_layer, info),
        Expect::LayerTemplate => {
            let doc = docs::top_level("layer").expect("layer is documented");
            vec![from_doc(
                "layer template",
                "${1:name} color ${2:#0050ff} idle solid(dim(layer)) press fade(300ms) {\n  k1 ${3:media play_pause}\n  k2 ${4:media next}\n  k3 ${5:media prev}\n  k4 tap layer next | hold { wait 3s  bootloader }\n}",
                true,
                CompletionKind::Snippet,
                doc,
            )]
        }
        Expect::LayerHeaderField => {
            let mut items = Vec::new();
            for (name, insert) in [
                ("color", "color ${1:#0050ff}"),
                ("idle", "idle ${1:solid(dim(layer))}"),
                ("press", "press ${1:fade(300ms)}"),
            ] {
                if let Some(doc) = docs::layer_field(name) {
                    items.push(from_doc(name, insert, true, CompletionKind::Property, doc));
                }
            }
            let body = docs::Doc {
                name: "bindings".to_string(),
                signature: "{ k1 ... k4 ... }".to_string(),
                kind: "layer body",
                summary: "Open the layer and add bindings for the four keys.".to_string(),
                details: Vec::new(),
                example: Some("{\n  k1 media play_pause\n  k2 media next\n  k3 media prev\n  k4 none\n}".to_string()),
            };
            items.push(from_doc(
                "{ bindings }",
                "{\n  k1 ${1:media play_pause}\n  k2 ${2:media next}\n  k3 ${3:media prev}\n  k4 ${4:none}\n}",
                true,
                CompletionKind::Snippet,
                body,
            ));
            items
        }
        Expect::IdleEffect => effect_items(true),
        Expect::PressEffect => effect_items(false),
        Expect::EffectArg { effect, idle, index } => {
            if docs::is_color_arg(effect, *idle, *index) {
                return color_items(true, info);
            }
            let Some(doc) = docs::effect_arg(effect, *idle, *index) else {
                return Vec::new();
            };
            let (label, insert) = match (effect.as_str(), *idle, *index) {
                ("breathe", true, 0) => ("3s", "3s"),
                ("rainbow", true, 0) => ("24", "24"),
                ("rainbow", true, 1) => ("60", "60"),
                (_, false, 0) => ("300ms", "300ms"),
                _ => return Vec::new(),
            };
            vec![from_doc(label, insert, false, CompletionKind::Value, doc)]
        }
        Expect::DimPercent => vec![value_item(
            "30%",
            "30%",
            "An optional percentage from 0% to 100%. Without it, `dim(COLOR)` divides the colour by six.",
            CompletionKind::Value,
        )],
        Expect::DimComma => {
            let doc = docs::color_fn("dim").expect("dim is documented");
            vec![from_doc(", 30%", ", ${1:30}%", true, CompletionKind::Snippet, doc)]
        }
        Expect::KeyName => ["k1", "k2", "k3", "k4"]
            .into_iter()
            .filter_map(|name| docs::trigger(name).map(|doc| from_doc(name, name, false, CompletionKind::Key, doc)))
            .collect(),
        Expect::Binding => binding_items(),
        Expect::Action => action_items(),
        Expect::NeedHold => {
            let mut doc = docs::binding_keyword("hold").expect("hold is documented");
            doc.summary = "Finish a tap-hold binding by adding the hold action.".to_string();
            vec![from_doc("| hold …", "| hold ${1:action}", true, CompletionKind::Keyword, doc)]
        }
        Expect::HoldKeyword => {
            let doc = docs::binding_keyword("hold").expect("hold is documented");
            vec![from_doc("hold", "hold ", false, CompletionKind::Keyword, doc)]
        }
        Expect::AfterBinding => docs::binding_keyword("repeat")
            .map(|doc| vec![from_doc("repeat", "repeat ${1:20ms}", true, CompletionKind::Keyword, doc)])
            .unwrap_or_default(),
        Expect::MediaKey => {
            let mut items: Vec<CompletionItem> = docs::primary_media_names()
                .into_iter()
                .filter_map(|name| docs::media(name).map(|doc| from_doc(name, name, false, CompletionKind::Media, doc)))
                .collect();
            let raw = plain_doc(
                "0x00cd",
                "A raw consumer-page usage from 0x0001 to 0xFFFF. For example, `0x00cd` is play/pause.",
            );
            items.push(from_doc("0x00cd", "0x00cd", false, CompletionKind::Constant, raw));
            items
        }
        Expect::MouseVerb => [
            ("click", "click ${1:left}"),
            ("down", "down ${1:left}"),
            ("up", "up ${1:right}"),
            ("move", "move ${1:0},${2:-6}"),
            ("scroll", "scroll ${1:-2}"),
        ]
        .into_iter()
        .filter_map(|(word, insert)| {
            docs::mouse_verb(word).map(|doc| from_doc(word, insert, true, CompletionKind::Mouse, doc))
        })
        .collect(),
        Expect::MidiKind => [("note", "note ${1:c4}"), ("cc", "cc ${1:64} ${2:127}"), ("program", "program ${1:0}")]
            .into_iter()
            .filter_map(|(word, insert)| {
                docs::midi_word(word).map(|doc| from_doc(word, insert, true, CompletionKind::Action, doc))
            })
            .collect(),
        Expect::MouseButton => ["left", "right", "middle"]
            .into_iter()
            .filter_map(|word| {
                docs::mouse_button(word).map(|doc| from_doc(word, word, false, CompletionKind::Constant, doc))
            })
            .collect(),
        Expect::TypeText => {
            let doc = plain_doc(
                "\"hello\"",
                "Text to type. Up to 255 ASCII characters; the US layout is assumed. Escapes: \\n, \\t, \\\" and \\\\.",
            );
            vec![from_doc("\"hello\"", "\"${1:hello}\"", true, CompletionKind::Text, doc)]
        }
        Expect::WaitDuration => vec![value_item(
            "300ms",
            "300ms",
            "Pause inside a macro. A positive multiple of 5 ms; for example `300ms` or `3s`.",
            CompletionKind::Value,
        )],
        Expect::RepeatDuration => vec![value_item(
            "20ms",
            "20ms",
            "How often a held key repeats. A multiple of 5 ms from 5 ms to 1275 ms.",
            CompletionKind::Value,
        )],
        Expect::LayerOp => ["next", "prev", "to", "toggle", "while"]
            .into_iter()
            .filter_map(|word| {
                let doc = docs::layer_op(word)?;
                let insert = match word {
                    "next" | "prev" => word.to_string(),
                    _ => format!("{word} "),
                };
                Some(from_doc(word, &insert, false, CompletionKind::Keyword, doc))
            })
            .collect(),
        Expect::LayerNameRef => {
            let mut items: Vec<CompletionItem> = info
                .layers
                .iter()
                .map(|(name, _)| from_doc(name, name, false, CompletionKind::Layer, layer_doc(name, info)))
                .collect();
            if items.is_empty() {
                items.push(value_item(
                    "layer name",
                    "",
                    "Declare layers with `layer NAME ... { ... }`; their names become available here.",
                    CompletionKind::Layer,
                ));
            }
            items
        }
        Expect::Shortcut { after_plus, has_key } => shortcut_items(*after_plus, *has_key),
        Expect::ComboTemplate => {
            let doc = docs::top_level("combo").expect("combo is documented");
            vec![from_doc("k1+k2 -> …", "${1:k1}+${2:k2} -> ${3:media mute}", true, CompletionKind::Snippet, doc)]
        }
        Expect::ComboKey => ["k1", "k2", "k3", "k4"]
            .into_iter()
            .filter_map(|name| docs::trigger(name).map(|doc| from_doc(name, name, false, CompletionKind::Key, doc)))
            .collect(),
        Expect::ComboAfterKey => {
            let mut items = Vec::new();
            for name in ["k2", "k3", "k4"] {
                if let Some(doc) = docs::trigger(name) {
                    let insert = format!("+ {name}");
                    items.push(from_doc(&insert, &insert, false, CompletionKind::Key, doc));
                }
            }
            let arrow = docs::Doc {
                name: "-> action".to_string(),
                signature: "-> ACTION".to_string(),
                kind: "combo action",
                summary: "Choose what the combo does when all its keys are pressed together.".to_string(),
                details: vec!["Any binding action works, including shortcuts, media keys and macros.".to_string()],
                example: Some("combo k1+k3 -> media mute".to_string()),
            };
            items.push(from_doc("-> action", "-> ${1:media mute}", true, CompletionKind::Snippet, arrow));
            items
        }
        Expect::None => Vec::new(),
    }
}

// ---------------------------------------------------------------------------------------
// Hover

fn color_doc_from_word(word: &str, allow_layer: bool, info: &FileInfo) -> Option<docs::Doc> {
    if let Some(doc) = docs::color_name(word, allow_layer).or_else(|| docs::color_fn(word)) {
        return Some(doc);
    }
    if let Some((name, _)) = info.palette.iter().find(|(name, _)| name == word) {
        return Some(palette_doc(name, info));
    }
    None
}

fn shortcut_word_doc(word: &str) -> Option<docs::Doc> {
    docs::modifier(word).or_else(|| docs::key(word))
}

fn doc_for_expect(expect: &Expect, word: &str, info: &FileInfo) -> Option<docs::Doc> {
    match expect {
        Expect::TopLevel => docs::top_level(word),
        Expect::DeviceTemplate => docs::top_level("device"),
        Expect::SettingName | Expect::SettingValue(_) => docs::setting(word),
        Expect::PaletteTemplate => docs::top_level("palette"),
        Expect::PaletteEntry => info.palette.iter().find(|(n, _)| n == word).map(|(n, _)| palette_doc(n, info)),
        Expect::Color { allow_layer } => color_doc_from_word(word, *allow_layer, info),
        Expect::LayerTemplate => info.layers.iter().find(|(n, _)| n == word).map(|(n, _)| layer_doc(n, info)),
        Expect::LayerHeaderField => docs::layer_field(word),
        Expect::IdleEffect => docs::idle_effect(word),
        Expect::PressEffect => docs::press_effect(word),
        Expect::EffectArg { effect, idle, index } => {
            if docs::is_color_arg(effect, *idle, *index) {
                color_doc_from_word(word, true, info)
            } else {
                docs::effect_arg(effect, *idle, *index)
            }
        }
        Expect::DimPercent | Expect::DimComma => docs::color_fn("dim"),
        Expect::KeyName => docs::trigger(word),
        Expect::Binding => {
            docs::binding_keyword(word).or_else(|| docs::action(word)).or_else(|| shortcut_word_doc(word))
        }
        Expect::Action => docs::action(word)
            .or_else(|| docs::binding_keyword("macro").filter(|_| word == "macro"))
            .or_else(|| shortcut_word_doc(word)),
        Expect::NeedHold | Expect::HoldKeyword => docs::binding_keyword("hold"),
        Expect::AfterBinding => docs::midi_word(word).or_else(|| docs::binding_keyword("repeat")),
        Expect::MediaKey => docs::media(word),
        Expect::MouseVerb => docs::mouse_verb(word),
        Expect::MouseButton => docs::mouse_button(word),
        Expect::MidiKind => docs::midi_word(word),
        Expect::TypeText => None,
        Expect::WaitDuration => docs::action("wait"),
        Expect::LayerOp => docs::layer_op(word),
        Expect::LayerNameRef => info.layers.iter().find(|(n, _)| n == word).map(|(n, _)| layer_doc(n, info)),
        Expect::Shortcut { .. } => shortcut_word_doc(word),
        Expect::RepeatDuration => docs::binding_keyword("repeat"),
        Expect::ComboTemplate | Expect::ComboAfterKey | Expect::ComboKey => docs::trigger(word),
        Expect::None => None,
    }
}

/// Hover documentation for the token at byte `offset`.
pub fn hover(src: &str, offset: usize) -> Option<HoverInfo> {
    let offset = clamp_boundary(src, offset);
    let tokens = lexer::lex(src).ok()?;
    let index = tokens.iter().position(|(_, span)| span.start <= offset && offset < span.end)?;
    let (tok, span) = &tokens[index];
    let info = file_info(src);
    if let Tok::Color([r, g, b]) = tok {
        let hex = format!("#{r:02x}{g:02x}{b:02x}");
        let doc = docs::Doc {
            name: "colour".to_string(),
            signature: hex.clone(),
            kind: "colour literal",
            summary: format!("True colour `{hex}`."),
            details: vec![format!("Red {r}, green {g}, blue {b}. Each channel is 00 to ff.")],
            example: Some(format!("layer main color {hex} {{ k1 media play_pause }}")),
        };
        return Some(HoverInfo { span: span.clone(), markdown: doc.markdown() });
    }
    let word = ident(tok);
    let expect = analyze_tokens(src, &tokens[..index], span.start);
    let doc = match word {
        Some(word) => doc_for_expect(&expect, word, &info).or_else(|| {
            // Contexts like an argument value still get useful docs from the word alone.
            match expect {
                Expect::Color { .. } => None,
                Expect::None => docs::any_doc(word),
                _ => None,
            }
        }),
        None => match &expect {
            Expect::EffectArg { effect, idle, index } => docs::effect_arg(effect, *idle, *index),
            Expect::SettingValue(name) => docs::setting(name),
            Expect::WaitDuration => docs::action("wait"),
            Expect::RepeatDuration => docs::binding_keyword("repeat"),
            Expect::DimPercent | Expect::DimComma => docs::color_fn("dim"),
            _ => None,
        },
    }?;
    Some(HoverInfo { span: span.clone(), markdown: doc.markdown() })
}

// ---------------------------------------------------------------------------------------
// Outline symbols and folding

fn line_detail(src: &str, pos: usize) -> Option<String> {
    let start = src[..pos].rfind('\n').map_or(0, |i| i + 1);
    let end = src[pos..].find('\n').map_or(src.len(), |i| pos + i);
    let text = src[start..end].trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

fn matching_block(tokens: &[(Tok, Span)], from: usize) -> Option<(usize, usize)> {
    let mut open = None;
    for (i, (tok, _)) in tokens.iter().enumerate().skip(from) {
        if is_sym(tok, '{') {
            open = Some(i);
            break;
        }
    }
    let open = open?;
    let mut depth = 0i32;
    for (j, (tok, _)) in tokens.iter().enumerate().skip(open) {
        if is_sym(tok, '{') {
            depth += 1;
        } else if is_sym(tok, '}') {
            depth -= 1;
            if depth == 0 {
                return Some((open, j));
            }
        }
    }
    None
}

/// Layers and combos for an editor's outline, with one child per key binding.
pub fn document_symbols(src: &str) -> Vec<SymbolInfo> {
    let Ok(tokens) = lexer::lex(src) else {
        return Vec::new();
    };
    let (file, _) = parser::parse(&tokens, src.len());
    let mut out = Vec::new();
    for layer in &file.layers {
        let start_token = tokens.iter().position(|(_, span)| span.start == layer.name.span.start).unwrap_or(0);
        let block = matching_block(&tokens, start_token);
        let start = tokens
            .iter()
            .take(start_token)
            .rev()
            .find(|(tok, _)| is_word(tok, "layer"))
            .map_or(layer.name.span.start, |(_, span)| span.start);
        let end = block.map_or(layer.name.span.end, |(_, close)| tokens[close].1.end);
        let children = layer
            .keys
            .iter()
            .map(|(key, _)| {
                let pos = key.span.start;
                SymbolInfo {
                    name: format!("k{}", key.v + 1),
                    detail: line_detail(src, pos),
                    kind: SymbolKind::Key,
                    span: key.span.clone(),
                    selection: key.span.clone(),
                    children: Vec::new(),
                }
            })
            .collect();
        out.push(SymbolInfo {
            name: layer.name.v.clone(),
            detail: layer.color.as_ref().and_then(|c| src.get(c.span.clone())).map(|s| s.to_string()),
            kind: SymbolKind::Layer,
            span: start..end,
            selection: layer.name.span.clone(),
            children,
        });
    }
    for combo in &file.combos {
        let keys: Vec<String> = combo.keys.iter().map(|k| format!("k{}", k.v + 1)).collect();
        out.push(SymbolInfo {
            name: format!("combo {}", keys.join("+")),
            detail: line_detail(src, combo.span.start),
            kind: SymbolKind::Combo,
            span: combo.span.clone(),
            selection: combo.span.clone(),
            children: Vec::new(),
        });
    }
    out
}

/// Every `{ ... }` block that spans more than one line, as byte spans.
pub fn folding_ranges(src: &str) -> Vec<Span> {
    let Ok(tokens) = lexer::lex(src) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut stack = Vec::new();
    for (tok, span) in &tokens {
        if is_sym(tok, '{') {
            stack.push(span.start);
        } else if is_sym(tok, '}') {
            if let Some(start) = stack.pop() {
                if src[start..span.end].contains('\n') {
                    out.push(start..span.end);
                }
            }
        }
    }
    out.sort_by_key(|span| span.start);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels_at(src: &str, marker: &str) -> Vec<String> {
        let offset = src.find(marker).expect("marker") + marker.len();
        completions(src, offset).items.into_iter().map(|i| i.label).collect()
    }

    fn item<'a>(items: &'a [CompletionItem], label: &str) -> &'a CompletionItem {
        items
            .iter()
            .find(|i| i.label == label)
            .unwrap_or_else(|| panic!("no item {label}; got {:?}", items.iter().map(|i| &i.label).collect::<Vec<_>>()))
    }

    #[test]
    fn top_level_offers_sections_then_templates() {
        let c = completions("", 0);
        let labels: Vec<_> = c.items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, ["device", "palette", "layer", "combo"]);
        assert_eq!(c.items[2].insert_text, "layer ");
        assert!(labels_at("device ", "device ").contains(&"{ settings }".to_string()));
        assert!(labels_at("layer ", "layer ").contains(&"layer template".to_string()));
        assert!(labels_at("palette ", "palette ").contains(&"{ colours }".to_string()));
        assert!(labels_at("combo ", "combo ").contains(&"k1+k2 -> …".to_string()));
    }

    #[test]
    fn device_settings_and_values_complete() {
        let src = "device {\n  \n}";
        let labels = labels_at(src, "  ");
        assert_eq!(labels, ["tapping_term", "combo_term", "brightness"]);
        let after = "device {\n  tapping_term ";
        let items = completions(after, after.len()).items;
        assert_eq!(item(&items, "200ms").kind, CompletionKind::Value);
        let src = "device {\n  tapping_term 200ms\n  ";
        let labels = labels_at(src, "  ");
        assert!(labels.contains(&"brightness".to_string()));
    }

    #[test]
    fn layer_header_completes_fields_effects_and_arguments() {
        let src = "layer media color #0050ff ";
        let labels = labels_at(src, "color #0050ff ");
        assert!(labels.contains(&"idle".to_string()));
        assert!(labels.contains(&"press".to_string()));
        assert!(labels.contains(&"{ bindings }".to_string()));

        let src = "layer media color #0050ff idle ";
        let labels = labels_at(src, "idle ");
        assert!(labels.contains(&"breathe".to_string()));
        assert!(!labels.contains(&"flash".to_string()));

        let src = "layer media press ";
        let labels = labels_at(src, "press ");
        assert!(labels.contains(&"ripple".to_string()));
        assert!(!labels.contains(&"breathe".to_string()));

        let src = "layer media idle breathe(";
        let items = completions(src, src.len()).items;
        assert_eq!(items[0].label, "3s");

        let src = "layer media press ripple(300ms, ";
        let labels = labels_at(src, ", ");
        assert!(labels.contains(&"layer".to_string()));
        assert!(labels.contains(&"white".to_string()));

        let src = "palette { ocean #0050ff }\nlayer media color ocean idle solid(";
        let labels = labels_at(src, "solid(");
        assert!(labels.contains(&"ocean".to_string()));
        assert!(labels.contains(&"layer".to_string()));

        let src = "palette { ocean #0050ff }\nlayer media color ";
        let labels = labels_at(src, "color ");
        assert!(labels.contains(&"ocean".to_string()));
        assert!(!labels.contains(&"layer".to_string()));
    }

    #[test]
    fn layer_body_completes_keys_actions_and_named_targets() {
        let src = "palette { ocean #0050ff }\nlayer media color ocean {\n  ";
        let labels = labels_at(src, "  ");
        assert_eq!(labels, ["k1", "k2", "k3", "k4"]);

        let src = "layer media {\n  k1 ";
        let labels = labels_at(src, "k1 ");
        assert!(labels.contains(&"none".to_string()));
        assert!(labels.contains(&"tap".to_string()));
        assert!(labels.contains(&"media".to_string()));
        assert!(labels.contains(&"mouse".to_string()));

        let src = "layer media {\n  k1 media ";
        let labels = labels_at(src, "k1 media ");
        assert!(labels.contains(&"play_pause".to_string()));
        assert!(labels.contains(&"volume_up".to_string()));

        let src = "layer edit color #ffc800 { k1 none }\nlayer media { k2 layer to ";
        let labels = labels_at(src, "to ");
        assert_eq!(labels, ["edit", "media"]);

        let src = "layer media {\n  k1 tap media play_pause ";
        let labels = labels_at(src, "play_pause ");
        assert_eq!(labels, ["| hold …"]);
        let src = "layer media {\n  k1 tap media play_pause | ";
        assert_eq!(labels_at(src, "| "), ["hold"]);

        let src = "layer media {\n  k1 mouse ";
        assert!(labels_at(src, "k1 mouse ").contains(&"scroll".to_string()));
        let src = "layer media {\n  k1 mouse click ";
        assert_eq!(labels_at(src, "mouse click "), ["left", "right", "middle"]);

        let src = "layer media {\n  k1 cmd+";
        let labels = labels_at(src, "cmd+");
        assert!(labels.contains(&"c".to_string()));
        assert!(labels.contains(&"shift".to_string()));
        assert!(!labels.contains(&"play_pause".to_string()));

        let src = "layer media {\n  k1 mouse scroll -2 ";
        assert_eq!(labels_at(src, "scroll -2 "), ["repeat"]);
    }

    #[test]
    fn macros_continue_with_actions_and_combos_work() {
        let src = "layer media {\n  k1 { cmd+a  wait 30ms  ";
        let labels = labels_at(src, "wait 30ms  ");
        assert!(labels.contains(&"type".to_string()));
        assert!(labels.contains(&"media".to_string()));
        let src = "layer media {\n  k1 { cmd+a  cmd+";
        assert!(labels_at(src, "  cmd+").contains(&"c".to_string()));
        let src = "layer media {\n  k1 wait ";
        assert!(labels_at(src, "wait ").contains(&"300ms".to_string()));

        let src = "layer media { k1 none }\ncombo k1+";
        let labels = labels_at(src, "k1+");
        assert_eq!(labels, ["k1", "k2", "k3", "k4"]);
        let src = "layer media { k1 none }\ncombo k1 ";
        let labels = labels_at(src, "combo k1 ");
        assert!(labels.contains(&"-> action".to_string()));
        assert!(labels.contains(&"+ k2".to_string()));
        let src = "layer media { k1 none }\ncombo k1+k2 -> ";
        let labels = labels_at(src, "-> ");
        assert!(labels.contains(&"tap".to_string()));
        assert!(labels.contains(&"media".to_string()));
    }

    #[test]
    fn replacement_span_covers_the_word_being_typed() {
        let src = "layer media color ";
        let c = completions(src, src.len());
        assert_eq!(c.replace, src.len()..src.len());
        let src = "layer media color #ff";
        let c = completions(src, src.len());
        assert_eq!(&src[c.replace.clone()], "#ff");
        assert!(c.items.iter().any(|i| i.label == "#ff8800"));
        let complete = "layer x color #ff8800 ";
        assert!(completions(complete, complete.len()).items.iter().any(|i| i.label == "idle"));
    }

    #[test]
    fn comments_do_not_get_completions() {
        let src = "layer media {\n  k1 none # what ";
        assert!(completions(src, src.len()).items.is_empty());
    }

    #[test]
    fn hover_explains_words_in_context() {
        let src = "layer media color #0050ff idle breathe(3s) press ripple(300ms, white) {\n  k1 tap media play_pause | hold { wait 3s  bootloader }\n}\ncombo k1+k3 -> media mute";
        let at = |needle: &str| {
            let pos = src.find(needle).unwrap_or_else(|| panic!("{needle}"));
            hover(src, pos + 1).unwrap_or_else(|| panic!("no hover at {needle}"))
        };
        assert!(at("breathe").markdown.contains("idle LED effect"));
        assert!(at("ripple").markdown.contains("press LED effect"));
        assert!(at("play_pause").markdown.contains("Play / pause"));
        assert!(at("hold").markdown.contains("long-press"));
        assert!(at("bootloader").markdown.contains("USB bootloader"));
        assert!(at("k1+k3").markdown.contains("Key 1"));
        assert!(at("#0050ff").markdown.contains("True colour `#0050ff`"));
        let palette = "palette { ocean #0050ff }\nlayer media color ocean { k1 none }";
        let pos = palette.find("color ocean").unwrap() + "color ".len();
        assert!(hover(palette, pos + 1).unwrap().markdown.contains("#0050ff"));
    }

    #[test]
    fn midi_completes_its_messages_and_explains_its_options() {
        let labels = labels_at("layer a {\n  k1 midi \n}", "k1 midi ");
        assert_eq!(labels, ["note", "cc", "program"]);
        assert!(labels_at("layer a {\n  k1 m\n}", "k1 m").contains(&"midi".to_string()));
        let after = labels_at("layer a {\n  k1 midi note c4 velocity 90 \n}", "velocity 90 ");
        assert!(after.contains(&"repeat".to_string()), "the action is complete: {after:?}");
        let src = "layer a {\n  k1 midi note c4 velocity 90 channel 2\n  k2 { midi cc 64 127  wait 5ms }\n}";
        let at = |needle: &str| hover(src, src.find(needle).unwrap() + 1).unwrap().markdown;
        assert!(at("midi note").contains("USB-MIDI"));
        assert!(at("note c4").contains("note on when the key goes down"));
        assert!(at("velocity").contains("1-127"));
        assert!(at("channel").contains("1-16"));
        assert!(at("cc 64").contains("control change"));
        assert!(at("wait").contains("Pause"), "the macro goes on after a midi action");
    }

    #[test]
    fn outline_and_folds_follow_the_file() {
        let src = "layer media color #0050ff {\n  k1 media play_pause\n  k2 none\n}\ncombo k1+k2 -> media mute\n";
        let symbols = document_symbols(src);
        assert_eq!(symbols.len(), 2);
        assert_eq!(symbols[0].name, "media");
        assert_eq!(symbols[0].children.len(), 2);
        assert_eq!(symbols[0].children[0].name, "k1");
        assert_eq!(symbols[0].children[0].detail.as_deref(), Some("k1 media play_pause"));
        assert_eq!(symbols[1].name, "combo k1+k2");
        assert_eq!(folding_ranges(src).len(), 1);
    }
}
