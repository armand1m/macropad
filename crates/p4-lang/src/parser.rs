//! Recursive-descent parser: tokens -> syntax tree. Names that need no context (keys,
//! media, effects' arguments) are checked later, in `lower`, where every error is
//! reported against its span.

use crate::lexer::{Tok, Unit};
use crate::{Diag, Span};

#[derive(Debug, Clone)]
pub struct Spanned<T> {
    pub v: T,
    pub span: Span,
}

#[derive(Debug, Default)]
pub struct File {
    pub settings: Vec<Setting>,
    pub palette: Vec<(Spanned<String>, Spanned<ColorExpr>)>,
    pub layers: Vec<LayerDecl>,
    pub combos: Vec<ComboDecl>,
}

#[derive(Debug)]
pub struct Setting {
    pub name: Spanned<String>,
    pub value: Spanned<(i64, Unit)>,
}

#[derive(Debug, Clone)]
pub enum ColorExpr {
    Rgb([u8; 3]),
    /// a palette entry, `white`, `black` or `layer`
    Name(String),
    /// `dim(c)` is c / 6; `dim(c, 30%)` scales it
    Dim(Box<Spanned<ColorExpr>>, Option<Spanned<i64>>),
}

#[derive(Debug)]
pub enum Arg {
    Num(i64, Unit),
    Color(ColorExpr),
}

#[derive(Debug)]
pub struct EffectExpr {
    pub name: Spanned<String>,
    pub args: Vec<Spanned<Arg>>,
}

#[derive(Debug)]
pub struct LayerDecl {
    pub name: Spanned<String>,
    pub color: Option<Spanned<ColorExpr>>,
    pub idle: Option<EffectExpr>,
    pub press: Option<EffectExpr>,
    pub keys: Vec<(Spanned<usize>, BindingExpr)>,
}

#[derive(Debug)]
pub struct ComboDecl {
    pub keys: Vec<Spanned<usize>>,
    pub binding: BindingExpr,
    pub span: Span,
}

#[derive(Debug)]
pub enum BindingExpr {
    None,
    Single { action: Spanned<Action>, repeat: Option<Spanned<(i64, Unit)>> },
    TapHold { tap: Spanned<Action>, hold: Spanned<Action> },
}

#[derive(Debug)]
pub enum Action {
    /// `cmd+shift+4`: each part with its span, resolved in `lower`
    Shortcut(Vec<Spanned<String>>),
    KeyDown(Vec<Spanned<String>>),
    KeyUp(Vec<Spanned<String>>),
    Media(Spanned<MediaName>),
    Mouse(MouseAction),
    Type(Vec<u8>),
    Wait(Spanned<(i64, Unit)>),
    Layer(LayerAction, Option<Spanned<String>>),
    Bootloader,
    Midi(MidiAction),
    Block(Vec<Spanned<Action>>),
}

/// `midi note c4 velocity 90 channel 2`, `midi cc 64 127`, `midi program 5`
#[derive(Debug)]
pub struct MidiAction {
    pub kind: MidiKind,
    pub velocity: Option<Spanned<i64>>,
    pub channel: Option<Spanned<i64>>,
}

#[derive(Debug)]
pub enum MidiKind {
    /// A note number, or a name like `c4` (resolved in `lower`)
    Note(Spanned<NoteRef>),
    /// controller number, value
    Cc(Spanned<i64>, Spanned<i64>),
    Program(Spanned<i64>),
}

#[derive(Debug)]
pub enum NoteRef {
    Number(i64),
    Name(String),
}

#[derive(Debug)]
pub enum MediaName {
    Name(String),
    Usage(i64),
}

#[derive(Debug)]
pub enum MouseAction {
    Click(Spanned<String>),
    Down(Spanned<String>),
    Up(Spanned<String>),
    Move(Spanned<i64>, Spanned<i64>),
    Scroll(Spanned<i64>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerAction {
    Next,
    Prev,
    To,
    Toggle,
    While,
}

const ITEMS: &[&str] = &["device", "palette", "layer", "combo"];

struct Parser<'a> {
    toks: &'a [(Tok, Span)],
    pos: usize,
    end: usize,
    diags: Vec<Diag>,
}

type P<T> = Result<T, Diag>;

pub fn parse(toks: &[(Tok, Span)], src_len: usize) -> (File, Vec<Diag>) {
    let mut p = Parser { toks, pos: 0, end: src_len, diags: Vec::new() };
    let mut file = File::default();
    while p.pos < toks.len() {
        if let Err(d) = p.item(&mut file) {
            p.diags.push(d);
            p.recover_item();
        }
    }
    (file, p.diags)
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a Tok> {
        self.toks.get(self.pos).map(|(t, _)| t)
    }

    fn span(&self) -> Span {
        self.toks.get(self.pos).map_or(self.end..self.end, |(_, s)| s.clone())
    }

    fn prev_end(&self) -> usize {
        self.pos.checked_sub(1).map_or(0, |i| self.toks[i].1.end)
    }

    fn bump(&mut self) -> (Tok, Span) {
        let t = self.toks[self.pos].clone();
        self.pos += 1;
        t
    }

    fn unexpected(&self, expected: &str) -> Diag {
        match self.peek() {
            Some(t) => Diag::new(
                self.span(),
                format!("expected {expected}, found {}", t.describe()),
                format!("expected {expected}"),
            ),
            None => Diag::new(
                self.end..self.end,
                format!("expected {expected}, found the end of the file"),
                format!("expected {expected}"),
            ),
        }
    }

    fn at_sym(&self, c: char) -> bool {
        self.peek() == Some(&Tok::Sym(c))
    }

    fn at_word(&self, w: &str) -> bool {
        matches!(self.peek(), Some(Tok::Ident(s)) if s == w)
    }

    fn sym(&mut self, c: char) -> P<Span> {
        if self.at_sym(c) {
            Ok(self.bump().1)
        } else {
            Err(self.unexpected(&format!("`{c}`")))
        }
    }

    fn ident(&mut self, what: &str) -> P<Spanned<String>> {
        match self.peek() {
            Some(Tok::Ident(_)) => match self.bump() {
                (Tok::Ident(s), span) => Ok(Spanned { v: s, span }),
                _ => unreachable!(),
            },
            _ => Err(self.unexpected(what)),
        }
    }

    /// A name used as an argument (media key, button, layer): never a key reference,
    /// so a missing argument doesn't swallow the next line's `k2`.
    fn arg_ident(&mut self, what: &str) -> P<Spanned<String>> {
        if matches!(self.peek(), Some(Tok::Ident(s)) if key_index(s).is_some()) {
            return Err(self.unexpected(what));
        }
        self.ident(what)
    }

    fn number(&mut self, what: &str) -> P<Spanned<(i64, Unit)>> {
        match self.peek() {
            Some(Tok::Num(..)) => match self.bump() {
                (Tok::Num(n, u), span) => Ok(Spanned { v: (n, u), span }),
                _ => unreachable!(),
            },
            _ => Err(self.unexpected(what)),
        }
    }

    fn plain_int(&mut self, what: &str) -> P<Spanned<i64>> {
        let n = self.number(what)?;
        if n.v.1 != Unit::None {
            return Err(Diag::new(n.span, format!("expected {what}"), "a plain number, without a unit"));
        }
        Ok(Spanned { v: n.v.0, span: n.span })
    }

    /// Skip to the next top-level item after an error.
    fn recover_item(&mut self) {
        let mut depth = 0i32;
        let start = self.pos;
        while let Some(t) = self.peek() {
            match t {
                Tok::Sym('{') => depth += 1,
                Tok::Sym('}') => {
                    depth -= 1;
                    if depth <= 0 {
                        self.pos += 1;
                        if depth == 0 {
                            return;
                        }
                        depth = 0;
                        continue;
                    }
                }
                Tok::Ident(s) if depth <= 0 && self.pos > start && ITEMS.contains(&s.as_str()) => return,
                _ => {}
            }
            self.pos += 1;
        }
    }

    fn item(&mut self, file: &mut File) -> P<()> {
        let word = self.ident("`device`, `palette`, `layer` or `combo`")?;
        match word.v.as_str() {
            "device" => self.device(file),
            "palette" => self.palette(file),
            "layer" => {
                let l = self.layer()?;
                file.layers.push(l);
                Ok(())
            }
            "combo" => {
                let c = self.combo(word.span.start)?;
                file.combos.push(c);
                Ok(())
            }
            w => {
                let mut d = Diag::new(
                    word.span,
                    format!("unknown section `{w}`"),
                    "expected `device`, `palette`, `layer` or `combo`",
                );
                if let Some(s) = crate::names::suggest(w, ITEMS.iter().copied()) {
                    d = d.help(format!("did you mean `{s}`?"));
                }
                Err(d)
            }
        }
    }

    fn device(&mut self, file: &mut File) -> P<()> {
        self.sym('{')?;
        while !self.at_sym('}') {
            let name = self.ident("a setting such as `tapping_term`, or `}`")?;
            let value = self.number(&format!("a value for `{}`", name.v))?;
            file.settings.push(Setting { name, value });
        }
        self.sym('}')?;
        Ok(())
    }

    fn palette(&mut self, file: &mut File) -> P<()> {
        self.sym('{')?;
        while !self.at_sym('}') {
            let name = self.ident("a colour name, or `}`")?;
            let color = self.color_expr()?;
            file.palette.push((name, color));
        }
        self.sym('}')?;
        Ok(())
    }

    fn color_expr(&mut self) -> P<Spanned<ColorExpr>> {
        let start = self.span().start;
        match self.peek() {
            Some(Tok::Color(c)) => {
                let c = *c;
                let span = self.bump().1;
                Ok(Spanned { v: ColorExpr::Rgb(c), span })
            }
            Some(Tok::Ident(w)) if w == "dim" => {
                self.bump();
                self.sym('(')?;
                let inner = self.color_expr()?;
                let pct = if self.at_sym(',') {
                    self.bump();
                    let n = self.number("a percentage like `30%`")?;
                    if n.v.1 != Unit::Pct {
                        return Err(Diag::new(n.span, "expected a percentage", "like `30%`"));
                    }
                    Some(Spanned { v: n.v.0, span: n.span })
                } else {
                    None
                };
                self.sym(')')?;
                Ok(Spanned { v: ColorExpr::Dim(Box::new(inner), pct), span: start..self.prev_end() })
            }
            Some(Tok::Ident(_)) => {
                let n = self.ident("a colour")?;
                Ok(Spanned { v: ColorExpr::Name(n.v), span: n.span })
            }
            _ => Err(self.unexpected("a colour such as `#ff8800` or a palette name")),
        }
    }

    fn effect(&mut self) -> P<EffectExpr> {
        let name = self.ident("an effect name")?;
        let mut args = Vec::new();
        if self.at_sym('(') {
            self.bump();
            while !self.at_sym(')') {
                let s = self.span();
                let arg = match self.peek() {
                    Some(Tok::Num(n, u)) => {
                        let a = Arg::Num(*n, *u);
                        self.bump();
                        Spanned { v: a, span: s }
                    }
                    _ => {
                        let c = self.color_expr()?;
                        Spanned { v: Arg::Color(c.v), span: c.span }
                    }
                };
                args.push(arg);
                if !self.at_sym(')') {
                    self.sym(',')?;
                }
            }
            self.bump();
        }
        Ok(EffectExpr { name, args })
    }

    fn layer(&mut self) -> P<LayerDecl> {
        let name = self.ident("a layer name")?;
        let mut l = LayerDecl { name, color: None, idle: None, press: None, keys: Vec::new() };
        loop {
            if self.at_word("color") {
                self.bump();
                l.color = Some(self.color_expr()?);
            } else if self.at_word("idle") {
                self.bump();
                l.idle = Some(self.effect()?);
            } else if self.at_word("press") {
                self.bump();
                l.press = Some(self.effect()?);
            } else {
                break;
            }
        }
        if !self.at_sym('{') {
            return Err(self.unexpected("`color`, `idle`, `press` or `{`"));
        }
        self.bump();
        while !self.at_sym('}') {
            if self.peek().is_none() {
                return Err(self.unexpected("`}`"));
            }
            match self.key_line() {
                Ok(k) => l.keys.push(k),
                Err(d) => {
                    // skip to the next key or the end of the layer
                    self.diags.push(d);
                    while let Some(t) = self.peek() {
                        if matches!(t, Tok::Sym('}')) || matches!(t, Tok::Ident(s) if key_index(s).is_some()) {
                            break;
                        }
                        self.pos += 1;
                    }
                }
            }
        }
        self.bump();
        Ok(l)
    }

    fn key_ref(&mut self) -> P<Spanned<usize>> {
        let k = self.ident("a key: `k1`, `k2`, `k3` or `k4`")?;
        match key_index(&k.v) {
            Some(i) => Ok(Spanned { v: i, span: k.span }),
            None => Err(Diag::new(
                k.span,
                format!("expected a key, found `{}`", k.v),
                "keys are `k1` to `k4`, left to right",
            )),
        }
    }

    fn key_line(&mut self) -> P<(Spanned<usize>, BindingExpr)> {
        let k = self.key_ref()?;
        let b = self.binding()?;
        // the next thing must start another key or close the layer
        match self.peek() {
            Some(Tok::Sym('}')) => {}
            Some(Tok::Ident(s)) if key_index(s).is_some() => {}
            None => {}
            Some(t) => {
                return Err(Diag::new(
                    self.span(),
                    format!("unexpected {} after k{}'s action", t.describe(), k.v + 1),
                    "each key takes one action",
                )
                .help("put several actions in `{ ... }` to make a macro"))
            }
        }
        Ok((k, b))
    }

    fn binding(&mut self) -> P<BindingExpr> {
        if self.at_word("none") {
            self.bump();
            return Ok(BindingExpr::None);
        }
        if self.at_word("tap") {
            self.bump();
            let tap = self.action()?;
            if self.at_sym('|') {
                self.bump();
            }
            if !self.at_word("hold") {
                return Err(self.unexpected("`hold`: a tap-hold key needs both, `tap ACTION | hold ACTION`"));
            }
            self.bump();
            let hold = self.action()?;
            return Ok(BindingExpr::TapHold { tap, hold });
        }
        let action = self.action()?;
        let repeat = if self.at_word("repeat") {
            self.bump();
            Some(self.number("a repeat interval like `20ms`")?)
        } else {
            None
        };
        Ok(BindingExpr::Single { action, repeat })
    }

    fn shortcut(&mut self) -> P<Vec<Spanned<String>>> {
        let mut parts = Vec::new();
        loop {
            let part = match self.peek() {
                Some(Tok::Ident(_)) => self.arg_ident("an action, such as `cmd+c`, `media mute` or `type \"hi\"`")?,
                Some(Tok::Num(n, Unit::None)) if (0..=9).contains(n) => {
                    let (t, span) = self.bump();
                    let Tok::Num(n, _) = t else { unreachable!() };
                    Spanned { v: n.to_string(), span }
                }
                _ => return Err(self.unexpected("an action, such as `cmd+c`, `media mute` or `type \"hi\"`")),
            };
            parts.push(part);
            if !self.at_sym('+') {
                return Ok(parts);
            }
            self.bump();
        }
    }

    fn action(&mut self) -> P<Spanned<Action>> {
        let start = self.span().start;
        let a = self.action_inner()?;
        Ok(Spanned { v: a, span: start..self.prev_end() })
    }

    fn action_inner(&mut self) -> P<Action> {
        if self.at_sym('{')
            || (self.at_word("macro") && self.toks.get(self.pos + 1).map(|t| &t.0) == Some(&Tok::Sym('{')))
        {
            if self.at_word("macro") {
                self.bump();
            }
            self.bump();
            let mut v = Vec::new();
            while !self.at_sym('}') {
                if self.peek().is_none() {
                    return Err(self.unexpected("`}` to close the macro"));
                }
                v.push(self.action()?);
            }
            self.bump();
            return Ok(Action::Block(v));
        }
        let Some(Tok::Ident(w)) = self.peek() else {
            return Err(self.unexpected("an action, such as `cmd+c`, `media mute` or `type \"hi\"`"));
        };
        match w.as_str() {
            "media" => {
                self.bump();
                let s = self.span();
                match self.peek() {
                    Some(Tok::Num(n, Unit::None)) => {
                        let n = *n;
                        self.bump();
                        Ok(Action::Media(Spanned { v: MediaName::Usage(n), span: s }))
                    }
                    _ => {
                        let n = self.arg_ident("a media key such as `play_pause`")?;
                        Ok(Action::Media(Spanned { v: MediaName::Name(n.v), span: n.span }))
                    }
                }
            }
            "mouse" => {
                self.bump();
                let what = self.ident("`click`, `down`, `up`, `move` or `scroll`")?;
                Ok(Action::Mouse(match what.v.as_str() {
                    "click" => MouseAction::Click(self.arg_ident("a button: `left`, `right` or `middle`")?),
                    "down" => MouseAction::Down(self.arg_ident("a button: `left`, `right` or `middle`")?),
                    "up" => MouseAction::Up(self.arg_ident("a button: `left`, `right` or `middle`")?),
                    "move" => {
                        let dx = self.plain_int("a horizontal distance")?;
                        self.sym(',')?;
                        let dy = self.plain_int("a vertical distance")?;
                        MouseAction::Move(dx, dy)
                    }
                    "scroll" => MouseAction::Scroll(self.plain_int("a scroll amount (positive scrolls up)")?),
                    w => {
                        return Err(Diag::new(
                            what.span,
                            format!("unknown mouse action `{w}`"),
                            "expected `click`, `down`, `up`, `move` or `scroll`",
                        ))
                    }
                }))
            }
            "type" => {
                self.bump();
                match self.peek() {
                    Some(Tok::Str(_)) => match self.bump() {
                        (Tok::Str(s), _) => Ok(Action::Type(s)),
                        _ => unreachable!(),
                    },
                    _ => Err(self.unexpected("text in quotes, like `type \"hello\"`")),
                }
            }
            "wait" => {
                self.bump();
                Ok(Action::Wait(self.number("a duration like `300ms`")?))
            }
            "layer" => {
                self.bump();
                let op = self.ident("`next`, `prev`, `to`, `toggle` or `while`")?;
                let la = match op.v.as_str() {
                    "next" => LayerAction::Next,
                    "prev" | "previous" => LayerAction::Prev,
                    "to" => LayerAction::To,
                    "toggle" => LayerAction::Toggle,
                    "while" => LayerAction::While,
                    w => {
                        return Err(Diag::new(
                            op.span,
                            format!("unknown layer action `{w}`"),
                            "expected `next`, `prev`, `to`, `toggle` or `while`",
                        ))
                    }
                };
                let target = match la {
                    LayerAction::Next | LayerAction::Prev => None,
                    _ => Some(self.arg_ident("a layer name")?),
                };
                Ok(Action::Layer(la, target))
            }
            "bootloader" => {
                self.bump();
                Ok(Action::Bootloader)
            }
            "midi" => {
                self.bump();
                self.midi()
            }
            "keydown" => {
                self.bump();
                Ok(Action::KeyDown(self.shortcut()?))
            }
            "keyup" => {
                self.bump();
                Ok(Action::KeyUp(self.shortcut()?))
            }
            _ => Ok(Action::Shortcut(self.shortcut()?)),
        }
    }

    fn midi(&mut self) -> P<Action> {
        let what = self.ident("`note`, `cc` or `program`")?;
        let kind = match what.v.as_str() {
            "note" => {
                let s = self.span();
                match self.peek() {
                    Some(Tok::Num(..)) => {
                        let n = self.plain_int("a note number 0-127 or a name like `c4`")?;
                        MidiKind::Note(Spanned { v: NoteRef::Number(n.v), span: n.span })
                    }
                    _ => {
                        let n = self.arg_ident("a note name like `c4`, `fs3` or `bb2`, or a number 0-127")?;
                        MidiKind::Note(Spanned { v: NoteRef::Name(n.v), span: s.start..n.span.end })
                    }
                }
            }
            "cc" => {
                let n = self.plain_int("a controller number 0-127")?;
                MidiKind::Cc(n, self.plain_int("a controller value 0-127")?)
            }
            "program" => MidiKind::Program(self.plain_int("a program number 0-127")?),
            w => {
                return Err(Diag::new(
                    what.span,
                    format!("unknown MIDI message `{w}`"),
                    "expected `note`, `cc` or `program`",
                ))
            }
        };
        let mut m = MidiAction { kind, velocity: None, channel: None };
        loop {
            if self.at_word("velocity") {
                self.bump();
                m.velocity = Some(self.plain_int("a velocity 1-127")?);
            } else if self.at_word("channel") {
                self.bump();
                m.channel = Some(self.plain_int("a MIDI channel 1-16")?);
            } else {
                return Ok(Action::Midi(m));
            }
        }
    }

    fn combo(&mut self, start: usize) -> P<ComboDecl> {
        let mut keys = vec![self.key_ref()?];
        while self.at_sym('+') {
            self.bump();
            keys.push(self.key_ref()?);
        }
        if self.peek() != Some(&Tok::Arrow) {
            return Err(self.unexpected("`+` and another key, or `->` and an action"));
        }
        self.bump();
        let binding = self.binding()?;
        Ok(ComboDecl { keys, binding, span: start..self.prev_end() })
    }
}

pub fn key_index(s: &str) -> Option<usize> {
    match s {
        "k1" => Some(0),
        "k2" => Some(1),
        "k3" => Some(2),
        "k4" => Some(3),
        _ => None,
    }
}
