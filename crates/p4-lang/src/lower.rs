//! Syntax tree -> p4_blob::Config, checking names, units and the chip's limits.

use std::collections::HashMap;

use p4_blob::{
    idle, layer_op, midi, press, Binding, Combo, Config, Effect, Layer, Op, Rgb, MAX_COMBOS, MAX_LAYERS, NUM_KEYS,
    TICK_MS,
};

use crate::lexer::Unit;
use crate::names;
use crate::parser::*;
use crate::{Diag, Span};

const DEFAULT_TAPPING_TERM_MS: i64 = 200;
const DEFAULT_COMBO_TERM_MS: i64 = 50;
const DEFAULT_BRIGHTNESS: u8 = 160;
/// Longest single WAIT; longer waits are split into chunks of this size.
const WAIT_CHUNK: i64 = 250;

struct Ctx<'a> {
    diags: Vec<Diag>,
    palette: HashMap<&'a str, Rgb>,
    layers: HashMap<&'a str, usize>,
}

pub fn lower(file: &File) -> (Option<Config>, Vec<Diag>) {
    let mut cx = Ctx { diags: Vec::new(), palette: HashMap::new(), layers: HashMap::new() };

    // ---- device settings ----
    let mut tapping = DEFAULT_TAPPING_TERM_MS;
    let mut combo_term = DEFAULT_COMBO_TERM_MS;
    let mut brightness = DEFAULT_BRIGHTNESS;
    for s in &file.settings {
        match s.name.v.as_str() {
            "tapping_term" => tapping = cx.duration_ms(&s.value).unwrap_or(tapping),
            "combo_term" => combo_term = cx.duration_ms(&s.value).unwrap_or(combo_term),
            "brightness" => brightness = cx.level(&s.value, "brightness").unwrap_or(brightness),
            w => {
                let mut d = Diag::new(s.name.span.clone(), format!("unknown setting `{w}`"), "not a device setting");
                if let Some(m) = names::suggest(w, ["tapping_term", "combo_term", "brightness"]) {
                    d = d.help(format!("did you mean `{m}`?"));
                }
                cx.diags.push(d);
            }
        }
    }
    let tapping_term_ticks = cx.ticks(
        tapping,
        &file.settings.iter().find(|s| s.name.v == "tapping_term").map(|s| s.value.span.clone()).unwrap_or(0..0),
        "tapping_term",
        1,
    );
    let combo_term_ticks = cx.ticks(
        combo_term,
        &file.settings.iter().find(|s| s.name.v == "combo_term").map(|s| s.value.span.clone()).unwrap_or(0..0),
        "combo_term",
        1,
    );

    // ---- palette and layer names (layers can refer to each other in any order) ----
    for (name, c) in &file.palette {
        if let Some(rgb) = cx.color(c, None) {
            cx.palette.insert(name.v.as_str(), rgb);
        }
    }
    for (i, l) in file.layers.iter().enumerate() {
        if cx.layers.insert(l.name.v.as_str(), i).is_some() {
            cx.diags.push(Diag::new(
                l.name.span.clone(),
                format!("layer `{}` is defined twice", l.name.v),
                "a second layer with this name",
            ));
        }
    }
    if file.layers.is_empty() {
        cx.diags.push(
            Diag::new(0..0, "no layers", "a config needs at least one layer")
                .help("add `layer main color #0050ff { k1 media play_pause }`"),
        );
    }
    if file.layers.len() > MAX_LAYERS {
        let l = &file.layers[MAX_LAYERS];
        cx.diags.push(Diag::new(
            l.name.span.clone(),
            format!("too many layers: {} of at most {MAX_LAYERS}", file.layers.len()),
            "one too many",
        ));
    }

    // ---- layers ----
    let mut layers = Vec::new();
    for l in &file.layers {
        let color = l.color.as_ref().and_then(|c| cx.color(c, None)).unwrap_or(Rgb(255, 255, 255));
        let idle = match &l.idle {
            Some(e) => cx.idle(e, color),
            None => Effect { kind: idle::SOLID, speed: 0, color: dim(color, None), param: 0 },
        };
        let press = match &l.press {
            Some(e) => cx.press(e, color),
            None => Effect { kind: press::FADE, speed: 30, color, param: 0 },
        };
        let mut keys: [Option<Binding>; NUM_KEYS] = Default::default();
        let mut seen: [Option<Span>; NUM_KEYS] = Default::default();
        for (k, b) in &l.keys {
            if let Some(first) = &seen[k.v] {
                let _ = first;
                cx.diags.push(Diag::new(
                    k.span.clone(),
                    format!("k{} is bound twice in layer `{}`", k.v + 1, l.name.v),
                    "a second binding for this key",
                ));
            }
            seen[k.v] = Some(k.span.clone());
            keys[k.v] = cx.binding(b);
        }
        layers.push(Layer { color, idle, press, flags: 0, keys });
    }

    // ---- combos ----
    let mut combos = Vec::new();
    for c in &file.combos {
        let mut mask = 0u8;
        for k in &c.keys {
            if mask & (1 << k.v) != 0 {
                cx.diags.push(Diag::new(
                    k.span.clone(),
                    format!("k{} appears twice in this combo", k.v + 1),
                    "repeated",
                ));
            }
            mask |= 1 << k.v;
        }
        if c.keys.len() < 2 {
            cx.diags.push(Diag::new(
                c.span.clone(),
                "a combo needs at least two keys",
                "like `combo k1+k3 -> media mute`",
            ));
        }
        if let Some(prev) = combos.iter().position(|x: &Combo| x.mask == mask) {
            let _ = prev;
            cx.diags.push(Diag::new(c.span.clone(), "the same keys already form a combo", "duplicate combo"));
        }
        match cx.binding(&c.binding) {
            Some(binding) => combos.push(Combo { mask, binding }),
            None => cx.diags.push(Diag::new(c.span.clone(), "a combo needs an action", "`none` here does nothing")),
        }
    }
    if combos.len() > MAX_COMBOS {
        let c = &file.combos[MAX_COMBOS];
        cx.diags.push(Diag::new(
            c.span.clone(),
            format!("too many combos: {} of at most {MAX_COMBOS}", file.combos.len()),
            "one too many",
        ));
    }

    if !cx.diags.is_empty() {
        return (None, cx.diags);
    }
    let cfg = Config { tapping_term_ticks, combo_term_ticks, brightness, layers, combos };
    (Some(cfg), cx.diags)
}

fn dim(c: Rgb, pct: Option<i64>) -> Rgb {
    let f = |v: u8| match pct {
        None => v / 6,
        Some(p) => (v as i64 * p / 100) as u8,
    };
    Rgb(f(c.0), f(c.1), f(c.2))
}

impl<'a> Ctx<'a> {
    fn err(&mut self, span: &Span, msg: impl Into<String>, label: impl Into<String>) {
        self.diags.push(Diag::new(span.clone(), msg, label));
    }

    /// A duration in ms from `200ms` or `3s`.
    fn duration_ms(&mut self, n: &Spanned<(i64, Unit)>) -> Option<i64> {
        match n.v {
            (v, Unit::Ms) => Some(v),
            (v, Unit::S) => Some(v * 1000),
            (_, Unit::None) => {
                self.diags.push(
                    Diag::new(n.span.clone(), "missing unit", "a duration needs a unit")
                        .help(format!("write `{}ms` or `{}s`", n.v.0, n.v.0)),
                );
                None
            }
            (_, Unit::Pct) => {
                self.err(&n.span, "expected a duration", "this is a percentage");
                None
            }
        }
    }

    /// ms -> engine ticks, which must fit in a byte.
    fn ticks(&mut self, ms: i64, span: &Span, what: &str, min: i64) -> u8 {
        let t = TICK_MS as i64;
        if ms % t != 0 {
            self.diags.push(
                Diag::new(span.clone(), format!("{what} must be a multiple of {t} ms"), format!("{ms} ms isn't"))
                    .help(format!("the engine runs every {t} ms; try {}ms", (ms + t / 2) / t * t)),
            );
            return 0;
        }
        let ticks = ms / t;
        if ticks < min || ticks > 255 {
            self.err(
                span,
                format!("{what} must be between {} ms and {} ms", min * t, 255 * t),
                format!("{ms} ms is out of range"),
            );
            return 0;
        }
        ticks as u8
    }

    /// 0-255 from a plain number or a percentage (rounded down).
    fn level(&mut self, n: &Spanned<(i64, Unit)>, what: &str) -> Option<u8> {
        let v = match n.v {
            (v, Unit::None) => v,
            (p, Unit::Pct) if (0..=100).contains(&p) => p * 255 / 100,
            (_, Unit::Pct) => {
                self.err(&n.span, format!("{what} must be 0% to 100%"), "out of range");
                return None;
            }
            _ => {
                self.err(&n.span, format!("{what} is a level, not a duration"), "expected 0-255 or a percentage");
                return None;
            }
        };
        if !(0..=255).contains(&v) {
            self.err(&n.span, format!("{what} must be 0 to 255"), "out of range");
            return None;
        }
        Some(v as u8)
    }

    fn color(&mut self, c: &Spanned<ColorExpr>, layer: Option<Rgb>) -> Option<Rgb> {
        match &c.v {
            ColorExpr::Rgb([r, g, b]) => Some(Rgb(*r, *g, *b)),
            ColorExpr::Name(n) => match n.as_str() {
                "white" => Some(Rgb(255, 255, 255)),
                "black" | "off" => Some(Rgb(0, 0, 0)),
                "layer" => match layer {
                    Some(l) => Some(l),
                    None => {
                        self.err(
                            &c.span,
                            "`layer` means the layer's own colour",
                            "only usable inside a layer's effects",
                        );
                        None
                    }
                },
                n => match self.palette.get(n) {
                    Some(rgb) => Some(*rgb),
                    None => {
                        let mut d = Diag::new(c.span.clone(), format!("unknown colour `{n}`"), "not in the palette");
                        let names: Vec<&str> =
                            self.palette.keys().copied().chain(["white", "black", "layer"]).collect();
                        d = match names::suggest(n, names) {
                            Some(s) => d.help(format!("did you mean `{s}`?")),
                            None => d.help("use `#rrggbb`, or name it in a `palette { ... }` block"),
                        };
                        self.diags.push(d);
                        None
                    }
                },
            },
            ColorExpr::Dim(inner, pct) => {
                let rgb = self.color(inner, layer)?;
                if let Some(p) = pct {
                    if !(0..=100).contains(&p.v) {
                        self.err(&p.span, "dim takes 0% to 100%", "out of range");
                        return None;
                    }
                }
                Some(dim(rgb, pct.as_ref().map(|p| p.v)))
            }
        }
    }

    fn arg_color(&mut self, a: &Spanned<Arg>, layer: Rgb) -> Option<Rgb> {
        match &a.v {
            Arg::Color(c) => self.color(&Spanned { v: c.clone(), span: a.span.clone() }, Some(layer)),
            Arg::Num(..) => {
                self.err(&a.span, "expected a colour", "this is a number");
                None
            }
        }
    }

    fn arg_num(&mut self, a: &Spanned<Arg>) -> Option<Spanned<(i64, Unit)>> {
        match &a.v {
            Arg::Num(n, u) => Some(Spanned { v: (*n, *u), span: a.span.clone() }),
            Arg::Color(_) => {
                self.err(&a.span, "expected a number", "this is a colour");
                None
            }
        }
    }

    fn arity(&mut self, e: &EffectExpr, min: usize, max: usize, usage: &str) -> bool {
        let n = e.args.len();
        if n < min || n > max {
            let span = e.args.first().map_or(e.name.span.clone(), |a| a.span.start..e.args.last().unwrap().span.end);
            self.diags.push(
                Diag::new(
                    span,
                    format!(
                        "`{}` takes {}",
                        e.name.v,
                        if min == max { format!("{min} argument(s)") } else { format!("{min} to {max} arguments") }
                    ),
                    format!("got {n}"),
                )
                .help(format!("write `{usage}`")),
            );
            return false;
        }
        true
    }

    fn idle(&mut self, e: &EffectExpr, layer: Rgb) -> Effect {
        let mut fx = Effect { kind: idle::OFF, speed: 0, color: Rgb(0, 0, 0), param: 0 };
        match e.name.v.as_str() {
            "off" => {
                self.arity(e, 0, 0, "off");
            }
            "solid" => {
                fx.kind = idle::SOLID;
                fx.color = layer;
                if self.arity(e, 0, 1, "solid(COLOR)") {
                    if let Some(a) = e.args.first() {
                        fx.color = self.arg_color(a, layer).unwrap_or(layer);
                    }
                }
            }
            "breathe" => {
                fx.kind = idle::BREATHE;
                fx.color = layer;
                if self.arity(e, 1, 2, "breathe(3s) or breathe(3s, COLOR)") {
                    if let Some(n) = self.arg_num(&e.args[0]) {
                        if let Some(ms) = self.duration_ms(&n) {
                            if ms % 100 != 0 || !(100..=25_500).contains(&ms) {
                                self.err(
                                    &n.span,
                                    "a breathe period is 100 ms to 25.5 s, in steps of 100 ms",
                                    format!("{ms} ms"),
                                );
                            } else {
                                fx.speed = (ms / 100) as u8;
                            }
                        }
                    }
                    if let Some(a) = e.args.get(1) {
                        fx.color = self.arg_color(a, layer).unwrap_or(layer);
                    }
                }
            }
            "rainbow" => {
                fx.kind = idle::RAINBOW;
                fx.speed = 16;
                fx.param = 255;
                if self.arity(e, 0, 2, "rainbow(SPEED, BRIGHTNESS)") {
                    if let Some(n) = e.args.first().and_then(|a| self.arg_num(a)) {
                        match n.v {
                            (v @ 1..=255, Unit::None) => fx.speed = v as u8,
                            _ => self.err(&n.span, "rainbow speed is 1 to 255", "16 is one full cycle in about 5 s"),
                        }
                    }
                    if let Some(n) = e.args.get(1).and_then(|a| self.arg_num(a)) {
                        fx.param = self.level(&n, "rainbow brightness").unwrap_or(255);
                    }
                }
            }
            "gradient" => {
                fx.kind = idle::GRADIENT;
                if self.arity(e, 1, 1, "gradient(COLOR): the layer colour fades into COLOR across the keys") {
                    fx.color = self.arg_color(&e.args[0], layer).unwrap_or(layer);
                }
            }
            w => self.unknown_effect(e, w, &["off", "solid", "breathe", "rainbow", "gradient"], "idle"),
        }
        fx
    }

    fn press(&mut self, e: &EffectExpr, layer: Rgb) -> Effect {
        let mut fx = Effect { kind: press::NONE, speed: 0, color: Rgb(0, 0, 0), param: 0 };
        let kind = match e.name.v.as_str() {
            "none" => {
                self.arity(e, 0, 0, "none");
                return fx;
            }
            "flash" => press::FLASH,
            "fade" => press::FADE,
            "ripple" => press::RIPPLE,
            w => {
                self.unknown_effect(e, w, &["none", "flash", "fade", "ripple"], "press");
                return fx;
            }
        };
        fx.kind = kind;
        fx.color = layer;
        let usage = format!("{}(300ms) or {}(300ms, COLOR)", e.name.v, e.name.v);
        if self.arity(e, 1, 2, &usage) {
            if let Some(n) = self.arg_num(&e.args[0]) {
                if let Some(ms) = self.duration_ms(&n) {
                    if ms % 10 != 0 || !(10..=2550).contains(&ms) {
                        self.err(
                            &n.span,
                            "a press effect lasts 10 ms to 2.55 s, in steps of 10 ms",
                            format!("{ms} ms"),
                        );
                    } else {
                        fx.speed = (ms / 10) as u8;
                    }
                }
            }
            if let Some(a) = e.args.get(1) {
                fx.color = self.arg_color(a, layer).unwrap_or(layer);
            }
        }
        fx
    }

    fn unknown_effect(&mut self, e: &EffectExpr, w: &str, known: &[&str], what: &str) {
        let mut d = Diag::new(
            e.name.span.clone(),
            format!("unknown {what} effect `{w}`"),
            format!("not one of the {what} effects"),
        );
        d = match names::suggest(w, known.iter().copied()) {
            Some(s) => d.help(format!("did you mean `{s}`?")),
            None => d.help(format!("{what} effects: {}", known.join(", "))),
        };
        self.diags.push(d);
    }

    // ---- bindings and actions ----

    fn binding(&mut self, b: &BindingExpr) -> Option<Binding> {
        match b {
            BindingExpr::None => None,
            BindingExpr::Single { action, repeat } => {
                let (mut press, mut release) = self.single(action)?;
                let repeat_ticks = match repeat {
                    None => 0,
                    Some(r) => {
                        let ms = self.duration_ms(r)?;
                        let ticks = self.ticks(ms, &r.span, "a repeat interval", 1);
                        match &action.v {
                            // Each repeat runs the press program again. A shortcut's press
                            // counts its modifiers, so a repeated one is a tap each time:
                            // otherwise the release balances only the first press.
                            Action::Shortcut(_) => {
                                if let [Op::KeyDown { mods, usage }] = press[..] {
                                    press = vec![Op::KeyTap { mods, usage }];
                                    release = vec![];
                                }
                            }
                            Action::Layer(LayerAction::While, _) => {
                                self.err(&r.span, "`layer while` can't repeat", "remove this repeat");
                            }
                            // Same for a held note: each repeat plays it again.
                            Action::Midi(_) => {
                                if let [Op::Midi { status, data1, .. }] = press[..] {
                                    if status & 0xF0 == midi::NOTE_ON {
                                        press.push(Op::Midi { status: status ^ 0x10, data1, data2: 0 });
                                        release = vec![];
                                    }
                                }
                            }
                            _ => {}
                        }
                        ticks
                    }
                };
                Some(Binding::Simple { press, release, repeat_ticks })
            }
            BindingExpr::TapHold { tap, hold } => {
                let (tap_press, tap_release) = self.single(tap)?;
                let (hold_press, hold_release) = self.single(hold)?;
                Some(Binding::TapHold { tap_press, tap_release, hold_press, hold_release })
            }
        }
    }

    /// One action as a whole key: what happens on press, and on release.
    fn single(&mut self, a: &Spanned<Action>) -> Option<(Vec<Op>, Vec<Op>)> {
        Some(match &a.v {
            Action::Shortcut(parts) => {
                let (mods, usage) = self.shortcut(parts)?;
                (vec![Op::KeyDown { mods, usage }], vec![Op::KeyUp { mods, usage }])
            }
            Action::Media(m) => (vec![Op::MediaDown(self.media(m)?)], vec![Op::MediaUp]),
            Action::Mouse(MouseAction::Click(b)) => {
                let b = self.button(b)?;
                (vec![Op::MouseDown(b)], vec![Op::MouseUp(b)])
            }
            Action::Layer(LayerAction::While, Some(t)) => {
                let l = self.layer_ref(t)?;
                (vec![Op::Layer { op: layer_op::PUSH, layer: l }], vec![Op::Layer { op: layer_op::POP, layer: l }])
            }
            Action::Midi(m @ MidiAction { kind: MidiKind::Note(_), .. }) => {
                let (on, off) = self.midi_note(m)?;
                (vec![on], vec![off])
            }
            Action::Block(items) => (self.program(items)?, vec![]),
            _ => {
                let mut ops = Vec::new();
                self.op(a, &mut ops)?;
                (ops, vec![])
            }
        })
    }

    /// A macro body: shortcuts and clicks become taps.
    fn program(&mut self, items: &[Spanned<Action>]) -> Option<Vec<Op>> {
        let mut ops = Vec::new();
        let mut ok = true;
        for a in items {
            ok &= self.op(a, &mut ops).is_some();
        }
        ok.then_some(ops)
    }

    fn op(&mut self, a: &Spanned<Action>, ops: &mut Vec<Op>) -> Option<()> {
        match &a.v {
            Action::Shortcut(p) => {
                let (mods, usage) = self.shortcut(p)?;
                ops.push(Op::KeyTap { mods, usage });
            }
            Action::KeyDown(p) => {
                let (mods, usage) = self.shortcut(p)?;
                ops.push(Op::KeyDown { mods, usage });
            }
            Action::KeyUp(p) => {
                let (mods, usage) = self.shortcut(p)?;
                ops.push(Op::KeyUp { mods, usage });
            }
            Action::Media(m) => {
                ops.push(Op::MediaDown(self.media(m)?));
                ops.push(Op::MediaUp);
            }
            Action::Mouse(m) => match m {
                MouseAction::Click(b) => {
                    let b = self.button(b)?;
                    ops.extend([Op::MouseDown(b), Op::MouseUp(b)]);
                }
                MouseAction::Down(b) => ops.push(Op::MouseDown(self.button(b)?)),
                MouseAction::Up(b) => ops.push(Op::MouseUp(self.button(b)?)),
                MouseAction::Move(dx, dy) => ops.push(Op::MouseMove(self.i8(dx)?, self.i8(dy)?)),
                MouseAction::Scroll(n) => ops.push(Op::MouseWheel(self.i8(n)?)),
            },
            Action::Type(text) => {
                if text.len() > 255 {
                    self.err(&a.span, format!("text is {} characters; at most 255 per `type`", text.len()), "too long");
                    return None;
                }
                ops.push(Op::Type(text.clone()));
            }
            Action::Wait(d) => {
                let ms = self.duration_ms(d)?;
                let t = TICK_MS as i64;
                if ms % t != 0 || ms <= 0 {
                    self.diags.push(Diag::new(
                        d.span.clone(),
                        format!("a wait must be a positive multiple of {t} ms"),
                        format!("{ms} ms"),
                    ));
                    return None;
                }
                let mut ticks = ms / t;
                while ticks > 0 {
                    let n = ticks.min(WAIT_CHUNK);
                    ops.push(Op::Wait(n as u8));
                    ticks -= n;
                }
            }
            Action::Layer(la, target) => {
                let (op, layer) = match la {
                    LayerAction::Next => (layer_op::NEXT, 0),
                    LayerAction::Prev => (layer_op::PREV, 0),
                    LayerAction::To => (layer_op::TO, self.layer_ref(target.as_ref()?)?),
                    LayerAction::Toggle => (layer_op::TOGGLE, self.layer_ref(target.as_ref()?)?),
                    LayerAction::While => {
                        self.diags.push(
                            Diag::new(
                                a.span.clone(),
                                "`layer while` only works as a whole key's action",
                                "inside a macro",
                            )
                            .help("it switches on press and back on release; use `layer to NAME` in a macro"),
                        );
                        return None;
                    }
                };
                ops.push(Op::Layer { op, layer });
            }
            Action::Bootloader => ops.push(Op::Bootloader),
            Action::Midi(m) => match &m.kind {
                // in a macro a note is a tap: on, then off on the next tick
                MidiKind::Note(_) => {
                    let (on, off) = self.midi_note(m)?;
                    ops.extend([on, off]);
                }
                MidiKind::Cc(n, v) => {
                    let ch = self.midi_channel(m)?;
                    self.no_velocity(m)?;
                    let (n, v) = (self.midi_byte(n, "a controller number")?, self.midi_byte(v, "a controller value")?);
                    ops.push(Op::Midi { status: midi::CONTROL_CHANGE | ch, data1: n, data2: v });
                }
                MidiKind::Program(p) => {
                    let ch = self.midi_channel(m)?;
                    self.no_velocity(m)?;
                    let p = self.midi_byte(p, "a program number")?;
                    ops.push(Op::Midi { status: midi::PROGRAM_CHANGE | ch, data1: p, data2: 0 });
                }
            },
            Action::Block(items) => ops.extend(self.program(items)?),
        }
        Some(())
    }

    /// Note on and note off for `midi note ...`.
    fn midi_note(&mut self, m: &MidiAction) -> Option<(Op, Op)> {
        let MidiKind::Note(note) = &m.kind else { unreachable!() };
        let ch = self.midi_channel(m);
        let n = match &note.v {
            NoteRef::Number(n) => self.midi_byte(&Spanned { v: *n, span: note.span.clone() }, "a note number"),
            NoteRef::Name(name) => match names::midi_note(name) {
                Some(n) => Some(n),
                None => {
                    self.diags.push(
                        Diag::new(note.span.clone(), format!("unknown note `{name}`"), "not a note name")
                            .help("notes are a letter, `s` for sharp or `b` for flat, and an octave: `c4` (middle C, 60), `fs3`, `bb2`; or a number 0-127"),
                    );
                    None
                }
            },
        };
        let vel = match &m.velocity {
            None => Some(100),
            Some(v) if (1..=127).contains(&v.v) => Some(v.v as u8),
            Some(v) => {
                self.err(&v.span, "a velocity is 1 to 127", "out of range");
                None
            }
        };
        let (ch, n, vel) = (ch?, n?, vel?);
        Some((
            Op::Midi { status: midi::NOTE_ON | ch, data1: n, data2: vel },
            Op::Midi { status: midi::NOTE_OFF | ch, data1: n, data2: 0 },
        ))
    }

    /// The channel, 1-16 in the source (default 1), as the 0-15 of the status byte.
    fn midi_channel(&mut self, m: &MidiAction) -> Option<u8> {
        match &m.channel {
            None => Some(0),
            Some(c) if (1..=16).contains(&c.v) => Some(c.v as u8 - 1),
            Some(c) => {
                self.err(&c.span, "a MIDI channel is 1 to 16", "out of range");
                None
            }
        }
    }

    fn no_velocity(&mut self, m: &MidiAction) -> Option<()> {
        match &m.velocity {
            None => Some(()),
            Some(v) => {
                self.err(&v.span, "only notes have a velocity", "remove this");
                None
            }
        }
    }

    fn midi_byte(&mut self, n: &Spanned<i64>, what: &str) -> Option<u8> {
        if (0..=127).contains(&n.v) {
            Some(n.v as u8)
        } else {
            self.err(&n.span, format!("{what} is 0 to 127"), "out of range");
            None
        }
    }

    fn shortcut(&mut self, parts: &[Spanned<String>]) -> Option<(u8, u8)> {
        let mut mods = 0u8;
        let mut usage: Option<(u8, &Span)> = None;
        for p in parts {
            if let Some(m) = names::modifier(&p.v) {
                mods |= m;
            } else if let Some(u) = names::key(&p.v) {
                if let Some((_, first)) = usage {
                    let first = first.clone();
                    self.diags.push(
                        Diag::new(p.span.clone(), "a shortcut presses one key plus modifiers", "a second key")
                            .with_note(first, "the first key"),
                    );
                    return None;
                }
                usage = Some((u, &p.span));
            } else {
                let mut d = Diag::new(p.span.clone(), format!("unknown key `{}`", p.v), "not a key name");
                let whole = parts.iter().map(|p| p.v.as_str()).collect::<Vec<_>>().join("+");
                d = if let Some(h) = names::shortcut_hint(&p.v) {
                    d.help(format!("did you mean `{h}`?"))
                } else if let Some(s) = names::suggest(&p.v, names::key_names().iter().map(String::as_str)) {
                    d.help(format!("did you mean `{}`?", whole.replace(&p.v, &s)))
                } else if parts.len() == 1 && names::media(&p.v).is_some() {
                    d.help(format!("for a media key write `media {}`", p.v))
                } else {
                    d.help("keys are letters, digits, f1-f24 and names like `enter`, `space`, `left`")
                };
                self.diags.push(d);
                return None;
            }
        }
        Some((mods, usage.map_or(0, |(u, _)| u)))
    }

    fn media(&mut self, m: &Spanned<MediaName>) -> Option<u16> {
        match &m.v {
            MediaName::Usage(n) if (1..=0xFFFF).contains(n) => Some(*n as u16),
            MediaName::Usage(_) => {
                self.err(&m.span, "a consumer usage is 0x0001 to 0xFFFF", "out of range");
                None
            }
            MediaName::Name(n) => match names::media(n) {
                Some(u) => Some(u),
                None => {
                    let mut d = Diag::new(m.span.clone(), format!("unknown media key `{n}`"), "not a media key");
                    d = match names::suggest(n, names::MEDIA.iter().map(|(k, _)| *k)) {
                        Some(s) => d.help(format!("did you mean `{s}`?")),
                        None => d.help("media keys: play_pause, next, prev, mute, volume_up, volume_down, ... or a usage like `0x00cd`"),
                    };
                    self.diags.push(d);
                    None
                }
            },
        }
    }

    fn button(&mut self, b: &Spanned<String>) -> Option<u8> {
        match b.v.as_str() {
            "left" => Some(1),
            "right" => Some(2),
            "middle" => Some(4),
            w => {
                self.err(&b.span, format!("unknown mouse button `{w}`"), "expected `left`, `right` or `middle`");
                None
            }
        }
    }

    fn i8(&mut self, n: &Spanned<i64>) -> Option<i8> {
        match i8::try_from(n.v) {
            Ok(v) => Some(v),
            Err(_) => {
                self.err(&n.span, "must be between -128 and 127", "out of range");
                None
            }
        }
    }

    fn layer_ref(&mut self, t: &Spanned<String>) -> Option<u8> {
        match self.layers.get(t.v.as_str()) {
            Some(i) => Some(*i as u8),
            None => {
                let mut d = Diag::new(t.span.clone(), format!("no layer named `{}`", t.v), "unknown layer");
                let names: Vec<&str> = self.layers.keys().copied().collect();
                d = match names::suggest(&t.v, names.iter().copied()) {
                    Some(s) => d.help(format!("did you mean `{s}`?")),
                    None => d.help(format!("layers: {}", {
                        let mut n = names;
                        n.sort();
                        n.join(", ")
                    })),
                };
                self.diags.push(d);
                None
            }
        }
    }
}
