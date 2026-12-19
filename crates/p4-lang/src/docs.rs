//! Human documentation for every word of `.p4`.
//!
//! The language server, completion cards and hovers all read these entries, so an
//! editor explains the same rules the compiler enforces. Tests check that every word
//! the parser and lowering pass know has an entry here.

use crate::names;

/// A documented word or construct, rendered as Markdown in editors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    /// The short name, e.g. `breathe`.
    pub name: String,
    /// The full form, e.g. `breathe(period[, colour])`.
    pub signature: String,
    /// A short category label, e.g. `idle LED effect`.
    pub kind: &'static str,
    pub summary: String,
    pub details: Vec<String>,
    pub example: Option<String>,
}

impl Doc {
    fn new(name: &str, signature: &str, kind: &'static str, summary: &str) -> Self {
        Doc {
            name: name.to_string(),
            signature: signature.to_string(),
            kind,
            summary: summary.to_string(),
            details: Vec::new(),
            example: None,
        }
    }

    fn detail(mut self, text: impl Into<String>) -> Self {
        self.details.push(text.into());
        self
    }

    fn example(mut self, text: &str) -> Self {
        self.example = Some(text.to_string());
        self
    }

    /// Markdown for hover popups and completion cards.
    pub fn markdown(&self) -> String {
        let mut out = format!("**`{}`** — *{}*\n\n{}\n", self.signature, self.kind, self.summary);
        for d in &self.details {
            out.push_str("\n• ");
            out.push_str(d);
            out.push('\n');
        }
        if let Some(example) = &self.example {
            out.push_str("\n```p4\n");
            out.push_str(example);
            out.push_str("\n```\n");
        }
        out
    }
}

fn doc(name: &str, signature: &str, kind: &'static str, summary: &str, detail: &str, example: &str) -> Doc {
    Doc::new(name, signature, kind, summary).detail(detail).example(example)
}

// ---------------------------------------------------------------------------------------
// Top-level blocks and settings

pub fn top_level(word: &str) -> Option<Doc> {
    Some(match word {
        "device" => Doc::new("device", "device { ... }", "block", "Timing and brightness shared by the whole macropad.")
            .detail("Every setting inside is optional. There can be at most one `device` block.")
            .detail("Defaults: `tapping_term 200ms`, `combo_term 50ms`, `brightness 160`.")
            .example("device {\n  tapping_term 200ms\n  combo_term 50ms\n  brightness 63%\n}"),
        "palette" => Doc::new("palette", "palette { name #rrggbb ... }", "block", "Name colours once and reuse them anywhere a colour fits.")
            .detail("Palette names can be used in `color`, in LED effects, and in `dim(...)`.")
            .example("palette {\n  ocean #0050ff\n  amber #ffc800\n}\n\nlayer media color ocean { k1 media play_pause }"),
        "layer" => Doc::new("layer", "layer NAME [color COLOUR] [idle EFFECT] [press EFFECT] { ... }", "block", "One LED mood and four key bindings. The first layer is active at boot.")
            .detail("A config needs 1 to 16 layers. `k1` to `k4` are the four keys, left to right.")
            .detail("Without `idle` and `press`, a layer gets `solid(dim(layer))` and `fade(300ms)`.")
            .example("layer media color #0050ff idle breathe(3s) press ripple(300ms, white) {\n  k1 media prev\n  k2 media play_pause\n  k3 media next\n  k4 tap layer next | hold { wait 3s  bootloader }\n}"),
        "combo" => Doc::new("combo", "combo k1+k2 -> ACTION", "block", "Run one action when its keys are pressed together, on any layer.")
            .detail("Up to 8 combos. Keys must land within `combo_term`. A combo needs at least two different keys.")
            .detail("A key that belongs to a combo waits for the combo window before its own action starts.")
            .example("combo k1+k3 -> media mute"),
        _ => return None,
    })
}

pub fn setting(word: &str) -> Option<Doc> {
    Some(match word {
        "tapping_term" => Doc::new(
            "tapping_term",
            "tapping_term 200ms",
            "device setting",
            "How long a press may last and still count as a tap instead of a hold.",
        )
        .detail("A multiple of 5 ms, from 5 ms to 1275 ms. Default: 200 ms.")
        .detail("Used by `tap ACTION | hold ACTION`: shorter presses run the tap, longer ones start the hold.")
        .example("device {\n  tapping_term 200ms\n}"),
        "combo_term" => Doc::new(
            "combo_term",
            "combo_term 50ms",
            "device setting",
            "How closely the keys of a combo must be pressed together.",
        )
        .detail("A multiple of 5 ms, from 5 ms to 1275 ms. Default: 50 ms.")
        .example("device {\n  combo_term 50ms\n}"),
        "brightness" => Doc::new(
            "brightness",
            "brightness 160",
            "device setting",
            "Overall LED brightness, from 0 to 255 or as a percentage.",
        )
        .detail("Write `160` or `63%`. 0 turns the LEDs off; 255 is full brightness. Default: 160 (about 63%).")
        .example("device {\n  brightness 63%\n}"),
        _ => return None,
    })
}

pub fn layer_field(word: &str) -> Option<Doc> {
    Some(match word {
        "color" => Doc::new("color", "color COLOUR", "layer field", "The layer's own colour, used by `layer` and as the default for its LED effects.")
            .detail("Accepts `#rrggbb`, a palette name, `white`, `black`, or `dim(COLOUR)`. If omitted, the layer colour is white.")
            .detail("`layer` itself is not valid here: it is only meaningful inside the layer's effects.")
            .example("layer media color #0050ff { k1 media play_pause }"),
        "idle" => Doc::new("idle", "idle EFFECT", "layer field", "The resting LED effect while no key is pressed.")
            .detail("Defaults to `solid(dim(layer))`: a subtle glow in the layer colour.")
            .detail("Idle effects: `off`, `solid`, `breathe`, `rainbow`, `gradient`.")
            .example("layer chill color #00ff3c idle breathe(3s) { k1 none }"),
        "press" => Doc::new("press", "press EFFECT", "layer field", "The LED effect drawn on top when a key goes down.")
            .detail("Defaults to `fade(300ms)` in the layer colour.")
            .detail("Press effects: `none`, `flash`, `fade`, `ripple`.")
            .example("layer keys color #ffc800 press ripple(300ms, white) { k1 none }"),
        _ => return None,
    })
}

// ---------------------------------------------------------------------------------------
// Triggers, bindings and actions

pub fn trigger(word: &str) -> Option<Doc> {
    let summary = match word {
        "k1" => "Key 1, the leftmost key (P1.1 on the Push-4).",
        "k2" => "Key 2, second from the left (P1.7 on the Push-4).",
        "k3" => "Key 3, third from the left (P1.6 on the Push-4).",
        "k4" => "Key 4, the rightmost key (P1.5 on the Push-4).",
        _ => return None,
    };
    Some(
        Doc::new(word, &format!("{word} ACTION"), "key binding", summary)
            .detail(
                "Starts one binding line inside a `layer { ... }` block. Each key can be bound at most once per layer.",
            )
            .example(&format!("layer main color #0050ff {{\n  {word} media play_pause\n}}")),
    )
}

pub fn binding_keyword(word: &str) -> Option<Doc> {
    Some(match word {
        "tap" => Doc::new("tap", "tap ACTION | hold ACTION", "binding", "Give one key two actions: one for a short press and one for a long press.")
            .detail("The switch happens at `tapping_term`. Release before it runs the tap; hold longer to start the hold.")
            .detail("Releasing while the hold is still running cancels it, which keeps `hold { wait 3s  bootloader }` safe.")
            .example("k4 tap layer next | hold { wait 3s  bootloader }"),
        "hold" => Doc::new("hold", "tap ACTION | hold ACTION", "binding", "The long-press half of a tap-hold binding.")
            .detail("Starts only after the key has been down longer than `tapping_term`.")
            .example("k1 tap type \"push4 \" | hold shift"),
        "none" => Doc::new("none", "none", "binding", "Do nothing when this key is pressed.")
            .detail("Useful as a placeholder. Inside a layer, `none` is also a press LED effect when written after `press`.")
            .example("k4 none"),
        "repeat" => Doc::new("repeat", "ACTION repeat INTERVAL", "binding modifier", "Run the action again and again while the key is held down.")
            .detail("The interval is a multiple of 5 ms, from 5 ms to 1275 ms. Applies to a simple key action, not to tap-hold.")
            .detail("A repeated shortcut becomes a series of taps; `layer while` cannot repeat.")
            .example("k2 mouse scroll -2 repeat 40ms"),
        "macro" => Doc::new("macro", "macro { ... }", "action", "Run several actions in order. Same as writing `{ ... }`.")
            .detail("Inside a macro, shortcuts and mouse clicks become taps and `wait` pauses are allowed.")
            .example("k2 macro { type \"hello\"  wait 300ms  type \" world\" }"),
        _ => return None,
    })
}

pub fn action(word: &str) -> Option<Doc> {
    Some(match word {
        "media" => Doc::new("media", "media KEY", "action", "Send a consumer-control key such as play/pause or volume.")
            .detail("The key is held while the physical key is held, and released when it comes back up.")
            .detail("Named media keys: `play_pause`, `next`, `prev`, `stop`, `eject`, `fast_forward`, `rewind`, `mute`, `volume_up`, `volume_down`, `brightness_up`, `brightness_down`.")
            .detail("You can also pass a raw consumer-page usage, such as `media 0x00cd`.")
            .example("k2 media play_pause"),
        "mouse" => Doc::new("mouse", "mouse VERB ...", "action", "Click, hold, release, move or scroll the mouse.")
            .detail("`click`, `down` and `up` take a button: `left`, `right` or `middle`. `move DX,DY` and `scroll AMOUNT` take numbers from -128 to 127.")
            .detail("Add `repeat 10ms` to keep moving or scrolling while the key is held.")
            .example("k2 mouse scroll -2 repeat 40ms"),
        "type" => Doc::new("type", "type \"text\"", "action", "Type ASCII text, one character after another.")
            .detail("Up to 255 characters per `type`. Use a US keyboard layout; `\\n`, `\\t`, `\\\"` and `\\\\` are the available escapes.")
            .detail("Inside `{ ... }` the text is typed once when the macro runs, not held while the key is down.")
            .example("k3 type \"hello\\n\""),
        "wait" => Doc::new("wait", "wait DURATION", "action", "Pause inside a macro before running the next action.")
            .detail("A positive multiple of 5 ms. Long waits are split into 250 ms chunks by the compiler.")
            .example("k4 tap layer next | hold { wait 3s  bootloader }"),
        "layer" => Doc::new("layer", "layer OP [NAME]", "action", "Change the active layer.")
            .detail("`layer next` and `layer prev` cycle through the layers in order. `layer to NAME` jumps to a layer, `layer toggle NAME` flips it on and off.")
            .detail("`layer while NAME` activates the layer only while the key is held, and only works as a key's whole action or a tap-hold half.")
            .example("k4 tap layer next | hold { wait 3s  bootloader }"),
        "bootloader" => Doc::new("bootloader", "bootloader", "action", "Reboot the macropad into the CH552 USB bootloader for a firmware update.")
            .detail("Saved configs and the current config in RAM are left alone. The board restarts when flashing finishes or after about 10 seconds without a host.")
            .detail("Put it on a long hold so it cannot happen by accident.")
            .example("k4 tap layer next | hold { wait 3s  bootloader }"),
        "keydown" => Doc::new("keydown", "keydown SHORTCUT", "action", "Press a key or shortcut without releasing it, for use in a macro.")
            .detail("Pair it with `keyup` for the same shortcut to avoid leaving a key stuck. Shortcuts outside macros are normally held by the physical key.")
            .example("macro { keydown shift  type \"abc\"  keyup shift }"),
        "keyup" => Doc::new("keyup", "keyup SHORTCUT", "action", "Release a key or shortcut pressed with `keydown`.")
            .detail("Use the same shortcut as the matching `keydown`.")
            .example("macro { keydown shift  type \"abc\"  keyup shift }"),
        "midi" => Doc::new("midi", "midi note|cc|program ... [velocity N] [channel N]", "action", "Send a MIDI message to the computer over USB-MIDI.")
            .detail("`midi note NOTE` plays a note while the key is held, `midi cc NUMBER VALUE` sends a control change and `midi program NUMBER` a program change.")
            .detail("The Push-4 shows up as a MIDI input named Push-4 in any music app. Needs firmware 0.3 or later.")
            .detail("`channel 1`-`16` picks the channel (default 1); notes take `velocity 1`-`127` (default 100).")
            .example("layer synth {\n  k1 midi note c4\n  k2 midi note e4 velocity 80\n  k3 midi cc 64 127\n  k4 midi program 5 channel 2\n}"),
        _ => return None,
    })
}

/// The words after `midi`: message kinds and their options.
pub fn midi_word(word: &str) -> Option<Doc> {
    Some(match word {
        "note" => Doc::new("note", "midi note NOTE [velocity N] [channel N]", "MIDI message", "Play a note: note on when the key goes down, note off when it comes up.")
            .detail("NOTE is a number 0-127 or a name: a letter, `s` for sharp or `b` for flat, and an octave, with `c4` = 60 (middle C). For example `c4`, `fs3`, `bb2`.")
            .detail("Inside a macro, or with `repeat`, the note is tapped: on, then off on the next tick.")
            .example("k1 midi note c4 velocity 90"),
        "cc" => doc("cc", "midi cc NUMBER VALUE [channel N]", "MIDI message", "Send a control change, once, when the key goes down.", "NUMBER and VALUE are 0-127. For example `midi cc 64 127` presses the sustain pedal and `midi cc 64 0` lifts it.", "k3 tap midi cc 64 127 | hold midi cc 64 0"),
        "program" => doc("program", "midi program NUMBER [channel N]", "MIDI message", "Send a program change (switch the sound or preset), once, when the key goes down.", "NUMBER is 0-127, as sent; apps that count presets from 1 show it as NUMBER + 1.", "k4 midi program 5"),
        "velocity" => doc("velocity", "velocity N", "MIDI option", "How hard a `midi note` is played: 1-127.", "Defaults to 100. Only notes have a velocity.", "k1 midi note c4 velocity 64"),
        "channel" => doc("channel", "channel N", "MIDI option", "The MIDI channel a message goes to: 1-16.", "Defaults to channel 1.", "k2 midi note d4 channel 10"),
        _ => return None,
    })
}

pub fn layer_op(word: &str) -> Option<Doc> {
    Some(match word {
        "next" => Doc::new("next", "layer next", "layer operation", "Make the next layer active, wrapping from the last layer to the first.")
            .detail("Takes no layer name.")
            .example("k4 layer next"),
        "prev" | "previous" => Doc::new(word, "layer prev", "layer operation", "Make the previous layer active, wrapping from the first layer to the last.")
            .detail("`previous` is an alias for `prev`. Takes no layer name.")
            .example("k1 layer prev"),
        "to" => Doc::new("to", "layer to NAME", "layer operation", "Make the named layer active immediately.")
            .detail("NAME must match a `layer` declared in the same file.")
            .example("layer to edit"),
        "toggle" => Doc::new("toggle", "layer toggle NAME", "layer operation", "Switch to the named layer if it is not active; if it is already active, go back to the layer that was active before.")
            .detail("NAME must match a layer declared in the same file.")
            .example("k2 layer toggle edit"),
        "while" => Doc::new("while", "layer while NAME", "layer operation", "Activate a layer only while the key is held, then return to the previous layer on release.")
            .detail("Only valid as a key's whole action or one half of `tap ... | hold ...`; it cannot be used inside a macro or with `repeat`.")
            .example("k1 tap media play_pause | hold layer while fn"),
        _ => return None,
    })
}

// ---------------------------------------------------------------------------------------
// LEDs, colours and effects

pub fn idle_effect(word: &str) -> Option<Doc> {
    Some(match word {
        "off" => doc("off", "off", "idle LED effect", "Keep the LEDs dark until a key is pressed.", "Takes no arguments.", "idle off"),
        "solid" => doc("solid", "solid[(COLOR)]", "idle LED effect", "A steady glow, in the layer colour by default.", "The optional colour is `#rrggbb`, a palette name, `white`, `black`, `layer`, or `dim(...)`.", "idle solid(dim(layer))"),
        "breathe" => doc("breathe", "breathe(PERIOD[, COLOR])", "idle LED effect", "Slowly swell the LEDs in and out.", "PERIOD is 100 ms to 25.5 s in steps of 100 ms. The optional colour defaults to the layer colour.", "idle breathe(3s)"),
        "rainbow" => doc("rainbow", "rainbow[(SPEED[, BRIGHTNESS])]", "idle LED effect", "Walk hues across the four keys.", "SPEED is 1 to 255 (16 is roughly a five-second cycle); BRIGHTNESS is 0 to 255 or a percentage. With no arguments it is `rainbow(16, 255)`.", "idle rainbow(24, 60)"),
        "gradient" => doc("gradient", "gradient(COLOR)", "idle LED effect", "Blend the layer colour into COLOR across the keys.", "The first key is the layer colour and the last key is COLOR.", "idle gradient(#0078ff)"),
        _ => return None,
    })
}

pub fn press_effect(word: &str) -> Option<Doc> {
    Some(match word {
        "none" => doc("none", "none", "press LED effect", "Do not draw a press effect.", "Takes no arguments. The idle effect stays unchanged.", "press none"),
        "flash" => doc("flash", "flash(DURATION[, COLOR])", "press LED effect", "Light the key at full colour for a fixed time.", "DURATION is 10 ms to 2.55 s in steps of 10 ms. COLOR defaults to the layer colour.", "press flash(150ms, white)"),
        "fade" => doc("fade", "fade(DURATION[, COLOR])", "press LED effect", "Jump to full colour on press, then fade back to idle.", "DURATION is 10 ms to 2.55 s in steps of 10 ms. COLOR defaults to the layer colour.", "press fade(300ms)"),
        "ripple" => doc("ripple", "ripple(DURATION[, COLOR])", "press LED effect", "Send a wave from the pressed key to its neighbours.", "DURATION is 10 ms to 2.55 s in steps of 10 ms. Neighbours light more dimly the further they are from the pressed key. COLOR defaults to the layer colour.", "press ripple(300ms, white)"),
        _ => return None,
    })
}

pub fn color_fn(word: &str) -> Option<Doc> {
    if word != "dim" {
        return None;
    }
    Some(doc(
        "dim",
        "dim(COLOR[, PERCENT])",
        "colour function",
        "Make a colour darker.",
        "With one argument the colour is divided by six. The optional PERCENT is 0% to 100% and scales the colour instead.",
        "solid(dim(layer))\npress fade(300ms, dim(white, 50%))",
    ))
}

pub fn color_hex() -> Doc {
    doc(
        "#rrggbb",
        "#rrggbb",
        "colour literal",
        "A true-colour value with red, green and blue bytes in hexadecimal.",
        "The `#` is only a comment when it is not followed by exactly six hex digits.",
        "layer media color #0050ff { k1 media play_pause }",
    )
}

pub fn color_name(word: &str, allow_layer: bool) -> Option<Doc> {
    Some(match word {
        "white" => doc("white", "white", "colour", "Pure white: `#ffffff`.", "Works anywhere a colour is accepted.", "press fade(300ms, white)"),
        "black" => doc("black", "black", "colour", "Black: `#000000`, which turns an LED off.", "`off` is accepted as an alias for black in colour positions.", "idle solid(black)"),
        "layer" if allow_layer => doc("layer", "layer", "colour", "The layer's own colour, as written in its `color` field.", "Only available inside the layer's LED effects; it cannot be used in the layer's `color` field or in `palette`.", "press fade(300ms, layer)"),
        _ => return None,
    })
}

fn effect_arg_doc(effect: &str, idle: bool, index: usize) -> Option<Doc> {
    let (name, signature, summary, detail, example) = match (idle, effect, index) {
        (true, "breathe", 0) => ("period", "PERIOD", "How long one in-and-out breath takes.", "100 ms to 25.5 s in steps of 100 ms. Try `3s` or `5s`.", "breathe(3s)"),
        (true, "rainbow", 0) => ("speed", "SPEED", "How quickly the hues move across the keys.", "1 to 255. `16` takes about five seconds per cycle; larger is faster.", "rainbow(24, 60)"),
        (true, "rainbow", 1) => ("brightness", "BRIGHTNESS", "How bright the rainbow is.", "0 to 255, or a percentage from 0% to 100%. Lower values keep the rainbow subtler beside the rest of the layer.", "rainbow(24, 60)"),
        (false, "flash" | "fade" | "ripple", 0) => ("duration", "DURATION", "How long the press effect lasts.", "10 ms to 2.55 s in steps of 10 ms. The engine ticks every 5 ms and stores this in 10 ms units.", if effect == "ripple" { "ripple(300ms, white)" } else { "fade(300ms)" }),
        _ => return None,
    };
    Some(doc(name, signature, "LED effect argument", summary, detail, example))
}

pub fn color_arg_doc(effect: &str, index: usize) -> Doc {
    let signature = if effect == "rainbow" { "BRIGHTNESS" } else { "COLOR" };
    Doc::new("colour", signature, "LED effect argument", "An optional colour for this effect.")
        .detail("Accepts `#rrggbb`, a palette name, `white`, `black`, `layer`, or `dim(...)`. If omitted, the effect uses the layer's colour.")
        .detail(format!("This is argument {} of `{effect}`. Leave it out and close the parentheses to keep the default.", index + 1))
        .example("breathe(3s, white)\nripple(300ms, dim(#ffc800, 50%))")
}

// ---------------------------------------------------------------------------------------
// Media, mouse, modifiers and keys

fn media_summary(usage: u16) -> (&'static str, &'static str) {
    match usage {
        0xCD => ("Play / pause", "Toggle playback. Aliases: `play` and `pause` map to the same consumer usage."),
        0xB5 => ("Next track", "Skip to the next media track."),
        0xB6 => ("Previous track", "Go back to the previous track. `previous` is an alias."),
        0xB7 => ("Stop", "Stop playback."),
        0xB8 => ("Eject", "Eject the current medium."),
        0xB3 => ("Fast forward", "Fast-forward through the current media."),
        0xB4 => ("Rewind", "Rewind the current media."),
        0xE2 => ("Mute", "Toggle the system audio mute."),
        0xE9 => ("Volume up", "Turn the system volume up."),
        0xEA => ("Volume down", "Turn the system volume down."),
        0x6F => ("Brightness up", "Raise the display brightness."),
        0x70 => ("Brightness down", "Lower the display brightness."),
        _ => ("Consumer control", "A USB consumer-page media usage."),
    }
}

pub fn media(word: &str) -> Option<Doc> {
    let (_, usage) = names::MEDIA.iter().find(|(name, _)| *name == word)?;
    let (summary, detail) = media_summary(*usage);
    Some(
        Doc::new(word, &format!("media {word}"), "media key", summary)
            .detail(detail)
            .detail(format!("Consumer-page usage `{usage:#06x}`. Raw usages are also accepted: `media 0x{usage:04x}`."))
            .example(&format!("k2 media {word}")),
    )
}

pub fn mouse_verb(word: &str) -> Option<Doc> {
    Some(match word {
        "click" => doc("click", "mouse click BUTTON", "mouse action", "Click a mouse button: press on key-down and release on key-up.", "BUTTON is `left`, `right` or `middle`. Inside a macro the click becomes a full tap.", "k1 mouse click left"),
        "down" => doc("down", "mouse down BUTTON", "mouse action", "Press a mouse button and leave it held.", "Pair with `mouse up BUTTON`. In a normal binding the button is released automatically when the key comes back up.", "k1 mouse down left"),
        "up" => doc("up", "mouse up BUTTON", "mouse action", "Release a mouse button held with `mouse down`.", "Useful in macros.", "macro { mouse down left  wait 100ms  mouse up left }"),
        "move" => doc("move", "mouse move DX,DY", "mouse action", "Move the pointer by DX horizontally and DY vertically.", "Each value is -128 to 127; negative moves left or up. Add `repeat 10ms` to keep moving while held.", "k3 mouse move 0,-6 repeat 10ms"),
        "scroll" => doc("scroll", "mouse scroll AMOUNT", "mouse action", "Scroll the wheel by AMOUNT, positive scrolling up.", "AMOUNT is -128 to 127. Add `repeat 40ms` to keep scrolling while held.", "k2 mouse scroll -2 repeat 40ms"),
        _ => return None,
    })
}

pub fn mouse_button(word: &str) -> Option<Doc> {
    let (name, summary) = match word {
        "left" => ("Left", "The primary mouse button."),
        "right" => ("Right", "The secondary mouse button, usually the context menu."),
        "middle" => ("Middle", "The middle mouse button, usually the scroll-wheel click."),
        _ => return None,
    };
    Some(
        Doc::new(word, word, "mouse button", summary)
            .detail(format!("{name} button for `mouse click`, `mouse down` and `mouse up`."))
            .example(&format!("k1 mouse click {word}")),
    )
}

pub fn modifier(word: &str) -> Option<Doc> {
    let bits = names::modifier(word)?;
    let (signature, summary, detail, example) = if bits == p4_blob::mods::GUI {
        (
            "cmd",
            "The Command key on macOS, or the Windows/Super key elsewhere.",
            "Aliases: `command`, `gui`, `win`, `meta`, `super`.",
            "k1 cmd+c",
        )
    } else if bits == p4_blob::mods::CTRL {
        ("ctrl", "The Control key.", "Alias: `control`.", "k1 ctrl+alt+delete")
    } else if bits == p4_blob::mods::ALT {
        ("alt", "The Option key on macOS, or Alt elsewhere.", "Aliases: `opt`, `option`.", "k1 alt+tab")
    } else if bits == p4_blob::mods::SHIFT {
        (
            "shift",
            "The Shift key.",
            "Usable on its own (for example as a hold action) or in a shortcut.",
            "k1 tap type \"push4 \" | hold shift",
        )
    } else if bits == p4_blob::mods::RGUI {
        ("rcmd", "The right-hand Command/Windows key.", "Alias: `rgui`.", "k1 rcmd+space")
    } else if bits == p4_blob::mods::RCTRL {
        ("rctrl", "The right-hand Control key.", "No aliases.", "k1 rctrl+space")
    } else if bits == p4_blob::mods::RALT {
        ("ralt", "The right-hand Alt/Option key.", "Alias: `ropt`.", "k1 ralt+space")
    } else {
        ("rshift", "The right-hand Shift key.", "No aliases.", "k1 rshift+space")
    };
    let canonical_doc = Doc::new(signature, signature, "modifier", summary)
        .detail(detail)
        .detail(format!("Join modifiers and one key with `+`: `cmd+shift+4`. The word `{word}` is accepted anywhere `{signature}` is."))
        .example(example);
    if word == signature {
        Some(canonical_doc)
    } else {
        let mut d = canonical_doc;
        d.name = word.to_string();
        d.signature = word.to_string();
        d.details.insert(0, format!("Alias for `{signature}`."));
        Some(d)
    }
}

fn key_summary(usage: u8) -> String {
    let text = match usage {
        0x28 => "Enter / Return",
        0x29 => "Escape",
        0x2A => "Backspace",
        0x2B => "Tab",
        0x2C => "Space bar",
        0x2D => "Minus / underscore key",
        0x2E => "Equals / plus key",
        0x2F => "Left bracket / brace key",
        0x30 => "Right bracket / brace key",
        0x31 => "Backslash / pipe key",
        0x33 => "Semicolon / colon key",
        0x34 => "Quote key",
        0x35 => "Grave / backtick key",
        0x36 => "Comma / less-than key",
        0x37 => "Period / greater-than key",
        0x38 => "Slash / question-mark key",
        0x39 => "Caps Lock",
        0x46 => "Print Screen",
        0x47 => "Scroll Lock",
        0x48 => "Pause",
        0x49 => "Insert",
        0x4A => "Home",
        0x4B => "Page Up",
        0x4C => "Delete",
        0x4D => "End",
        0x4E => "Page Down",
        0x4F => "Right arrow",
        0x50 => "Left arrow",
        0x51 => "Down arrow",
        0x52 => "Up arrow",
        0x04..=0x1D => "Letter key",
        0x1E..=0x27 => "Digit key",
        0x3A..=0x45 | 0x68..=0x73 => "Function key",
        _ => "Keyboard key",
    };
    text.to_string()
}

pub fn key(word: &str) -> Option<Doc> {
    let usage = names::key(word)?;
    let canonical = names::key_name(usage).unwrap_or_else(|| word.to_string());
    let named = names::named_keys().iter().find(|(_, u)| *u == usage).map(|(k, _)| *k);
    let is_alias = named.is_some_and(|k| k != word);
    let primary = named.unwrap_or(&canonical);
    let mut d = Doc::new(word, word, "key", &key_summary(usage))
        .detail(format!("HID keyboard usage `{usage:#04x}`. Put it in a shortcut as `cmd+{primary}` or bind it alone."))
        .example(&format!("k1 cmd+{primary}"));
    if is_alias {
        d.details.insert(0, format!("Alias for `{primary}`."));
    }
    Some(d)
}

// ---------------------------------------------------------------------------------------
// Generic lookup and coverage helpers

/// Every media name worth offering in completion, without the alias duplicates.
pub fn primary_media_names() -> Vec<&'static str> {
    [
        "play_pause",
        "next",
        "prev",
        "stop",
        "eject",
        "fast_forward",
        "rewind",
        "mute",
        "volume_up",
        "volume_down",
        "brightness_up",
        "brightness_down",
    ]
    .to_vec()
}

/// The preferred spelling of every named keyboard key, in documentation order.
pub fn primary_key_names() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for (name, usage) in names::named_keys() {
        if *usage == 0x28 && *name == "return"
            || *usage == 0x29 && *name == "escape"
            || *usage == 0x37 && *name == "dot"
        {
            continue;
        }
        out.push(name);
    }
    out
}

/// Every modifier name, primary spellings first, then aliases.
pub fn modifier_names() -> Vec<&'static str> {
    vec![
        "cmd", "ctrl", "alt", "shift", "rcmd", "rctrl", "ralt", "rshift", "command", "gui", "win", "meta", "super",
        "control", "opt", "option", "rgui", "ropt",
    ]
}

/// All primary modifiers (what completion offers).
pub fn primary_modifier_names() -> Vec<&'static str> {
    vec!["cmd", "ctrl", "alt", "shift", "rcmd", "rctrl", "ralt", "rshift"]
}

/// Find a doc for a word without any context. Context-aware callers try the
/// specific category first; this is the fallback for hovers.
pub fn any_doc(word: &str) -> Option<Doc> {
    if let Some(d) = top_level(word)
        .or_else(|| setting(word))
        .or_else(|| layer_field(word))
        .or_else(|| trigger(word))
        .or_else(|| binding_keyword(word))
        .or_else(|| action(word))
        .or_else(|| midi_word(word))
        .or_else(|| layer_op(word))
        .or_else(|| idle_effect(word))
        .or_else(|| press_effect(word))
        .or_else(|| color_fn(word))
        .or_else(|| color_name(word, true))
    {
        return Some(d);
    }
    // `next` and `prev` belong to both media keys and layer operations; the generic
    // fallback prefers the media meaning only when asked directly, callers with a
    // context get the right one.
    media(word)
        .or_else(|| mouse_verb(word))
        .or_else(|| mouse_button(word))
        .or_else(|| modifier(word))
        .or_else(|| key(word))
}

pub fn effect_arg(effect: &str, idle: bool, index: usize) -> Option<Doc> {
    if is_color_arg(effect, idle, index) {
        Some(color_arg_doc(effect, index))
    } else {
        effect_arg_doc(effect, idle, index)
    }
}

pub fn is_color_arg(effect: &str, idle: bool, index: usize) -> bool {
    matches!(
        (idle, effect, index),
        (true, "solid", 0) | (true, "breathe", 1) | (true, "gradient", 0) | (false, "flash" | "fade" | "ripple", 1)
    )
}

pub fn arg_is_duration(effect: &str, idle: bool, index: usize) -> bool {
    matches!((idle, effect, index), (true, "breathe", 0) | (false, "flash" | "fade" | "ripple", 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_has_signature_summary_and_example() {
        let d = idle_effect("breathe").unwrap();
        let md = d.markdown();
        assert!(md.contains("**`breathe(PERIOD[, COLOR])`**"));
        assert!(md.contains("Slowly swell"));
        assert!(md.contains("```p4"));
    }

    #[test]
    fn every_keyboard_key_and_modifier_alias_has_docs() {
        for (name, _) in names::named_keys() {
            assert!(key(name).is_some(), "no doc for key {name}");
        }
        for name in [
            "cmd", "command", "gui", "win", "meta", "super", "ctrl", "control", "alt", "opt", "option", "shift",
            "rcmd", "rgui", "rctrl", "ralt", "ropt", "rshift",
        ] {
            assert!(modifier(name).is_some(), "no doc for modifier {name}");
        }
        for (name, _) in names::MEDIA {
            assert!(media(name).is_some(), "no doc for media key {name}");
        }
    }
}
