//! The Push-4 engine (firmware/src/engine.c) compiled for the host.
//!
//! The engine only touches hardware through the six `hal_*` hooks in firmware/src/hal.h;
//! here they're Rust functions that record what the host would receive and what the
//! LEDs would show. The engine keeps its state in C globals, so one [`Sim`] exists at a
//! time: creating a second waits for the first to be dropped.

use std::sync::{Mutex, MutexGuard};

pub use p4_blob::{MAX_BLOB, NUM_KEYS, TICK_MS};

mod ffi {
    extern "C" {
        pub static mut cfg: [u8; p4_blob::MAX_BLOB];
        pub fn engine_verify() -> u8;
        pub fn engine_start();
        pub fn engine_tick(keys: u8);
        pub fn engine_layer() -> u8;
    }
}

/// What the macropad sends the computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    /// Keyboard report: modifier bits and up to six held keys (all zero = released).
    Keyboard {
        mods: u8,
        keys: [u8; 6],
    },
    /// Consumer (media) usage held, 0 = released.
    Consumer(u16),
    Mouse {
        buttons: u8,
        dx: i8,
        dy: i8,
        wheel: i8,
    },
    /// A MIDI channel message on the USB-MIDI interface: status (kind | channel) and its
    /// data bytes (the second is 0 for one-byte messages such as program change).
    Midi {
        status: u8,
        data1: u8,
        data2: u8,
    },
    /// The engine asked to reboot into the USB bootloader.
    Bootloader,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub ms: u64,
    pub report: Report,
}

pub type Leds = [[u8; 3]; NUM_KEYS];

struct Hal {
    reports: Vec<Report>,
    leds: Leds,
}

static HAL: Mutex<Hal> = Mutex::new(Hal { reports: Vec::new(), leds: [[0; 3]; NUM_KEYS] });
static ENGINE: Mutex<()> = Mutex::new(());

fn hal() -> MutexGuard<'static, Hal> {
    HAL.lock().unwrap_or_else(|e| e.into_inner())
}

#[no_mangle]
extern "C" fn hal_send_keyboard(mods: u8, keys6: *const u8) {
    let mut keys = [0u8; 6];
    // SAFETY: the engine always passes its 6-byte key array.
    keys.copy_from_slice(unsafe { std::slice::from_raw_parts(keys6, 6) });
    hal().reports.push(Report::Keyboard { mods, keys });
}

#[no_mangle]
extern "C" fn hal_send_consumer(usage: u16) {
    hal().reports.push(Report::Consumer(usage));
}

#[no_mangle]
extern "C" fn hal_send_mouse(buttons: u8, dx: i8, dy: i8, wheel: i8) {
    hal().reports.push(Report::Mouse { buttons, dx, dy, wheel });
}

#[no_mangle]
extern "C" fn hal_midi(status: u8, data1: u8, data2: u8) {
    hal().reports.push(Report::Midi { status, data1, data2 });
}

#[no_mangle]
extern "C" fn hal_leds(rgb12: *const u8) {
    // SAFETY: the engine always passes its 12-byte frame.
    let rgb = unsafe { std::slice::from_raw_parts(rgb12, 12) };
    let mut h = hal();
    for (i, led) in h.leds.iter_mut().enumerate() {
        led.copy_from_slice(&rgb[i * 3..i * 3 + 3]);
    }
}

#[no_mangle]
extern "C" fn hal_bootloader() {
    hal().reports.push(Report::Bootloader);
}

/// The engine running one config. Time only moves when you call [`Sim::tick`].
pub struct Sim {
    _engine: MutexGuard<'static, ()>,
    ms: u64,
    keys: u8,
}

impl Sim {
    /// Load a compiled config, checked by the engine's own verification (as on the chip).
    pub fn new(blob: &[u8]) -> Result<Sim, String> {
        let guard = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
        if blob.len() > MAX_BLOB {
            return Err(format!("config is {} bytes; at most {MAX_BLOB}", blob.len()));
        }
        // SAFETY: the engine globals are only touched while ENGINE is held.
        unsafe {
            let cfg = &mut *std::ptr::addr_of_mut!(ffi::cfg);
            cfg.fill(0);
            cfg[..blob.len()].copy_from_slice(blob);
            if ffi::engine_verify() == 0 {
                return Err("the engine rejected this config (bad header or CRC)".into());
            }
        }
        *hal() = Hal { reports: Vec::new(), leds: [[0; 3]; NUM_KEYS] };
        unsafe { ffi::engine_start() };
        Ok(Sim { _engine: guard, ms: 0, keys: 0 })
    }

    /// Milliseconds since start.
    pub fn ms(&self) -> u64 {
        self.ms
    }

    /// Which keys are held: bit i = key i+1.
    pub fn keys(&self) -> u8 {
        self.keys
    }

    pub fn set_keys(&mut self, keys: u8) {
        self.keys = keys & 0x0F;
    }

    /// Advance one engine tick (5 ms) with the current keys; returns what the host received.
    pub fn tick(&mut self) -> Vec<Event> {
        unsafe { ffi::engine_tick(self.keys) };
        self.ms += TICK_MS as u64;
        let ms = self.ms;
        hal().reports.drain(..).map(|report| Event { ms, report }).collect()
    }

    /// Advance `ms` milliseconds (rounded up to whole ticks).
    pub fn run(&mut self, ms: u64) -> Vec<Event> {
        let ticks = ms.div_ceil(TICK_MS as u64);
        (0..ticks).flat_map(|_| self.tick()).collect()
    }

    pub fn layer(&self) -> u8 {
        unsafe { ffi::engine_layer() }
    }

    /// The LED colours the engine last drew (brightness already applied).
    pub fn leds(&self) -> Leds {
        hal().leds
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sim(src: &str) -> Sim {
        Sim::new(&p4_lang::compile_blob(src).unwrap()).unwrap()
    }

    fn tap(s: &mut Sim, keys: u8) -> Vec<Event> {
        s.set_keys(keys);
        let mut ev = s.run(50);
        s.set_keys(0);
        ev.extend(s.run(100));
        ev
    }

    fn reports(ev: &[Event]) -> Vec<Report> {
        ev.iter().map(|e| e.report.clone()).collect()
    }

    #[test]
    fn default_layout_media_key_and_layer_cycle() {
        let mut s = sim(p4_lang::DEFAULT_SOURCE);
        s.run(20);
        assert_eq!(s.layer(), 0);
        let led = s.leds()[0];
        assert!(led[2] > 0 && led[0] == 0, "dim blue at rest: {led:?}");
        assert_eq!(reports(&tap(&mut s, 0b0010)), [Report::Consumer(0xCD), Report::Consumer(0)]);
        tap(&mut s, 0b1000);
        assert_eq!(s.layer(), 1);
    }

    #[test]
    fn shortcuts_and_holding_into_the_bootloader() {
        let mut s = sim(p4_lang::DEFAULT_SOURCE);
        tap(&mut s, 0b1000);
        tap(&mut s, 0b1000); // -> edit
        let ev = tap(&mut s, 0b0001);
        assert_eq!(ev[0].report, Report::Keyboard { mods: 0x08, keys: [0x06, 0, 0, 0, 0, 0] });
        let pressed = s.ms();
        s.set_keys(0b1000);
        let ev = s.run(3500);
        let boot = ev.iter().find(|e| e.report == Report::Bootloader).expect("bootloader after holding k4");
        // tapping_term (200 ms) decides it's a hold, then `wait 3s`
        assert!((3200..=3210).contains(&(boot.ms - pressed)), "{} ms", boot.ms - pressed);
    }

    #[test]
    fn rejects_a_corrupted_config() {
        let mut blob = p4_lang::compile_blob(p4_lang::DEFAULT_SOURCE).unwrap();
        let n = blob.len();
        blob[n - 1] ^= 0xFF;
        assert!(Sim::new(&blob).err().unwrap().contains("CRC"));
    }

    // Regression (PR #1 review): `layer while` released with POP of layer 0, which isn't on
    // the stack, so the pad stayed on the momentary layer.
    #[test]
    fn layer_while_returns_to_the_base_layer_on_release() {
        let mut s = sim("layer main { k1 layer while fn } layer fn { k2 a }");
        s.set_keys(1);
        s.run(50);
        assert_eq!(s.layer(), 1);
        s.set_keys(0);
        s.run(50);
        assert_eq!(s.layer(), 0);
    }

    // Regression (PR #1 review): a combo held for a single tick ran its release beside its
    // press in the same tick, so the host only ever saw the release.
    #[test]
    fn a_one_tick_combo_reaches_the_host() {
        let mut s = sim(p4_lang::DEMO_SOURCE); // k1+k3 -> media mute
        s.run(20);
        s.set_keys(0b0101);
        let mut ev = s.run(5);
        s.set_keys(0);
        ev.extend(s.run(100));
        assert_eq!(reports(&ev), [Report::Consumer(0xE2), Report::Consumer(0)], "{ev:#?}");
    }

    // Regression (PR #1 review): each repeat of a shortcut pressed its modifiers again but
    // the release lifted them once, so Cmd stayed held for every key after.
    #[test]
    fn a_repeating_shortcut_leaves_no_modifier_held() {
        let mut s = sim("layer a { k1 cmd+c repeat 20ms  k2 a }");
        s.set_keys(1);
        let mut ev = s.run(100);
        let taps = ev.iter().filter(|e| matches!(e.report, Report::Keyboard { keys, .. } if keys[0] == 0x06)).count();
        assert!(taps >= 4, "it repeats: {ev:#?}");
        s.set_keys(0);
        ev.extend(s.run(50));
        let last = ev.iter().rev().find(|e| matches!(e.report, Report::Keyboard { .. })).unwrap();
        assert_eq!(last.report, Report::Keyboard { mods: 0, keys: [0; 6] }, "{ev:#?}");
        let ev = tap(&mut s, 0b0010);
        assert_eq!(ev[0].report, Report::Keyboard { mods: 0, keys: [0x04, 0, 0, 0, 0, 0] });
    }

    #[test]
    fn midi_messages_reach_the_host_one_per_tick() {
        let mut s = sim("layer a { k1 midi note c4 velocity 90  k2 { midi note e4  midi cc 1 64 channel 3 } }");
        let midi = |ev: &[Event]| -> Vec<(u64, [u8; 3])> {
            ev.iter()
                .filter_map(|e| match e.report {
                    Report::Midi { status, data1, data2 } => Some((e.ms, [status, data1, data2])),
                    _ => None,
                })
                .collect()
        };
        s.set_keys(1);
        let on = midi(&s.run(100));
        s.set_keys(0);
        let off = midi(&s.run(20));
        assert_eq!(on.iter().map(|m| m.1).collect::<Vec<_>>(), [[0x90, 60, 90]], "held, no repeat");
        assert_eq!(off.iter().map(|m| m.1).collect::<Vec<_>>(), [[0x80, 60, 0]]);

        let ev = midi(&tap(&mut s, 0b0010));
        assert_eq!(ev.iter().map(|m| m.1).collect::<Vec<_>>(), [[0x90, 64, 100], [0x80, 64, 0], [0xB2, 1, 64]]);
        assert!(ev.windows(2).all(|w| w[1].0 - w[0].0 == 5), "one message per tick: {ev:?}");

        // pressed and released within one tick: the note still goes on, then off
        s.set_keys(1);
        let mut ev = s.run(5);
        s.set_keys(0);
        ev.extend(s.run(20));
        assert_eq!(midi(&ev).iter().map(|m| m.1).collect::<Vec<_>>(), [[0x90, 60, 90], [0x80, 60, 0]]);
    }

    #[test]
    fn macros_type_text_over_time() {
        let mut s = sim("layer a { k1 { type \"hi\"  wait 100ms  cmd+v } }");
        s.set_keys(1);
        let ev = s.run(400);
        let kb: Vec<&Event> =
            ev.iter().filter(|e| matches!(e.report, Report::Keyboard { keys, .. } if keys[0] != 0)).collect();
        assert_eq!(kb.len(), 3, "{ev:#?}");
        assert!(kb[2].ms - kb[1].ms >= 100, "the wait happened");
    }
}
