//! The built-in config compiled into the firmware: the original 4-layer layout.
//! Used when no valid config is saved on the device. Replaced by compiling
//! `examples/default.p4` once the language exists.

use crate::*;

fn tap_key(mods: u8, usage: u8) -> Option<Binding> {
    Some(Binding::Simple {
        press: vec![Op::KeyDown { mods, usage }],
        release: vec![Op::KeyUp { mods, usage }],
        repeat_ticks: 0,
    })
}

fn media(usage: u16) -> Option<Binding> {
    Some(Binding::Simple { press: vec![Op::MediaDown(usage)], release: vec![Op::MediaUp], repeat_ticks: 0 })
}

/// Key 4: tap = next layer, hold 3 s = bootloader (as in the C firmware).
fn layer_key() -> Option<Binding> {
    Some(Binding::TapHold {
        tap_press: vec![Op::Layer { op: layer_op::NEXT, layer: 0 }],
        tap_release: vec![],
        hold_press: vec![Op::Wait(250), Op::Wait(250), Op::Wait(100), Op::Bootloader],
        hold_release: vec![],
    })
}

fn layer(color: Rgb, keys: [Option<Binding>; NUM_KEYS]) -> Layer {
    Layer {
        color,
        // dim layer color at rest, full layer color on press fading out over 300 ms
        idle: Effect { kind: idle::SOLID, speed: 0, color: Rgb(color.0 / 6, color.1 / 6, color.2 / 6), param: 0 },
        press: Effect { kind: press::FADE, speed: 30, color, param: 0 },
        flags: 0,
        keys,
    }
}

pub fn builtin_default() -> Config {
    const H_C: u8 = 0x06;
    const H_V: u8 = 0x19;
    const H_Z: u8 = 0x1D;
    const H_Q: u8 = 0x14;
    const H_4: u8 = 0x21;
    const H_SPACE: u8 = 0x2C;
    Config {
        tapping_term_ticks: 40, // 200 ms
        combo_term_ticks: 10,   // 50 ms
        brightness: 160, // global cap: 4 LEDs at full white would exceed the 150 mA USB budget
        layers: vec![
            layer(Rgb(0, 80, 255), [media(0xB6), media(0xCD), media(0xB5), layer_key()]),
            layer(Rgb(0, 255, 60), [media(0xEA), media(0xE2), media(0xE9), layer_key()]),
            layer(
                Rgb(255, 200, 0),
                [tap_key(mods::GUI, H_C), tap_key(mods::GUI, H_V), tap_key(mods::GUI, H_Z), layer_key()],
            ),
            layer(
                Rgb(180, 0, 255),
                [
                    tap_key(mods::GUI, H_SPACE),
                    tap_key(mods::GUI | mods::SHIFT, H_4),
                    tap_key(mods::CTRL | mods::GUI, H_Q),
                    layer_key(),
                ],
            ),
        ],
        combos: vec![],
    }
}

/// The demo config `push4 demo` uploads: every LED effect, macros, tap-hold, mouse
/// and a combo. Also compiled into the engine tests (`firmware/test/demo_blob.c`).
pub fn builtin_demo() -> Config {
    let white = Rgb(255, 255, 255);
    let next = Some(Binding::TapHold {
        tap_press: vec![Op::Layer { op: layer_op::NEXT, layer: 0 }],
        tap_release: vec![],
        hold_press: vec![Op::Wait(250), Op::Wait(250), Op::Wait(100), Op::Bootloader],
        hold_release: vec![],
    });
    let media = |u: u16| Some(Binding::Simple { press: vec![Op::MediaDown(u)], release: vec![Op::MediaUp], repeat_ticks: 0 });
    let fx = |kind, speed, color, param| Effect { kind, speed, color, param };
    Config {
        tapping_term_ticks: 50,
        combo_term_ticks: 10,
        brightness: 160,
        layers: vec![
            Layer {
                color: Rgb(255, 0, 0),
                idle: fx(idle::RAINBOW, 24, Rgb(0, 0, 0), 60),
                press: fx(press::RIPPLE, 40, white, 0),
                flags: 0,
                keys: [media(0xEA), media(0xCD), media(0xE9), next.clone()],
            },
            Layer {
                color: Rgb(0, 80, 255),
                idle: fx(idle::BREATHE, 30, Rgb(0, 80, 255), 0),
                press: fx(press::FLASH, 15, white, 0),
                flags: 0,
                keys: [
                    // tap: type text, hold: shift held down
                    Some(Binding::TapHold {
                        tap_press: vec![Op::Type(b"push4 ".to_vec())],
                        tap_release: vec![],
                        hold_press: vec![Op::KeyDown { mods: mods::SHIFT, usage: 0 }],
                        hold_release: vec![Op::KeyUp { mods: mods::SHIFT, usage: 0 }],
                    }),
                    Some(Binding::Simple {
                        // macro: type, pause 300 ms, type more (no Enter, so nothing gets submitted)
                        press: vec![Op::Type(b"hello".to_vec()), Op::Wait(60), Op::Type(b" world".to_vec())],
                        release: vec![],
                        repeat_ticks: 0,
                    }),
                    media(0xCD),
                    next.clone(),
                ],
            },
            Layer {
                color: Rgb(255, 0, 120),
                idle: fx(idle::GRADIENT, 0, Rgb(0, 120, 255), 0),
                press: fx(press::FADE, 50, Rgb(255, 200, 0), 0),
                flags: 0,
                keys: [media(0xB6), media(0xCD), media(0xB5), next.clone()],
            },
            Layer {
                color: Rgb(0, 255, 60),
                idle: fx(idle::SOLID, 0, Rgb(0, 60, 15), 0),
                press: fx(press::FADE, 20, Rgb(0, 255, 60), 0),
                flags: 0,
                keys: [
                    Some(Binding::Simple { press: vec![Op::MouseDown(1)], release: vec![Op::MouseUp(1)], repeat_ticks: 0 }),
                    Some(Binding::Simple { press: vec![Op::MouseWheel(-2)], release: vec![], repeat_ticks: 8 }),
                    Some(Binding::Simple { press: vec![Op::MouseMove(0, -6)], release: vec![], repeat_ticks: 2 }),
                    next,
                ],
            },
        ],
        combos: vec![Combo {
            mask: 0b0101, // keys 1 + 3
            binding: Binding::Simple { press: vec![Op::MediaDown(0xE2)], release: vec![Op::MediaUp], repeat_ticks: 0 },
        }],
    }
}
