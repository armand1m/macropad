//! Push-4 config blob, format version 1.
//!
//! The blob is the whole runtime configuration of the macropad: layers, key bindings,
//! macro programs and LED effects. The Rust compiler (`p4-lang`) produces it, the CLI
//! uploads it over USB, and the C engine in `firmware/` interprets it from xRAM.
//!
//! This crate is the single source of truth for the format: [`c_header`] generates
//! `firmware/src/blob_format.h` from the constants below, and a test fails if the
//! checked-in header is stale.
//!
//! # Layout (all multi-byte values little-endian, offsets relative to blob start)
//!
//! ```text
//! header   12 B   magic "P4", version, n_layers, length u16, crc16 u16,
//!                 tapping_term (ticks), brightness, n_combos, combo_term (ticks)
//! layers   n_layers x 24 B
//!                 color rgb, idle effect (6 B), press effect (6 B), flags,
//!                 4 x binding offset u16 (0 = key does nothing)
//! combos   n_combos x 3 B   key mask, binding offset u16
//! heap     bindings and programs, referenced by offset
//! ```
//!
//! A *binding* says what a key does when pressed and released:
//! - `SIMPLE`  press program, release program, repeat ticks (re-run press while held)
//! - `TAPHOLD` tap press/release programs and hold press/release programs
//!
//! A *program* is a byte-code sequence of [`Op`]s ending in `END`. Programs run as
//! cooperative tasks on the engine's 5 ms tick, so `WAIT` never blocks USB.

mod header;
pub use header::{c_blob, c_default_blob, c_header};

use thiserror::Error;

// ---------------------------------------------------------------------------------
// Constants (exported to C)
// ---------------------------------------------------------------------------------

pub const MAGIC: [u8; 2] = *b"P4";
pub const VERSION: u8 = 1;
/// Engine tick in milliseconds; all `*_ticks` fields count these.
pub const TICK_MS: u32 = 5;
/// Largest blob the engine accepts (its xRAM buffer); a flash slot is this + the slot header.
pub const MAX_BLOB: usize = 508;
pub const NUM_KEYS: usize = 4;
pub const MAX_LAYERS: usize = 16;
pub const MAX_COMBOS: usize = 8;

pub const HEADER_SIZE: usize = 12;
pub const LAYER_SIZE: usize = 24;
pub const COMBO_SIZE: usize = 3;
pub const EFFECT_SIZE: usize = 6;
/// The CRC covers bytes `CRC_START..length`.
pub const CRC_START: usize = 8;

/// Persistent storage: a ring of slots in code flash, below the bootloader (0x3800).
/// Code flash survives only ~200 program cycles (CH552 datasheet 6.2), so saves rotate
/// through the slots and only happen on explicit request.
pub mod store {
    /// 4 slots x 512 B at 0x3000-0x37FF; the firmware gets the 12 KB below.
    /// 4 slots x ~200 cycles = roughly 800 saves.
    pub const FLASH_BASE: u16 = 0x3000;
    pub const SLOT_SIZE: u16 = 512;
    pub const SLOT_COUNT: u8 = 4;
    /// Slot header: sequence number u16, then its bitwise complement u16.
    pub const SLOT_HEADER: u16 = 4;
    /// Application code must stay below this address.
    pub const CODE_LIMIT: u16 = FLASH_BASE;
}

/// Config protocol over HID feature reports on the vendor interface (interface 1).
/// The host sends a command with SET_REPORT and polls GET_REPORT for the response.
pub mod proto {
    pub const VERSION: u8 = 1;
    /// Feature report payload size (no report ID).
    pub const REPORT_SIZE: usize = 64;
    /// Vendor usage page / usage of the config interface.
    pub const USAGE_PAGE: u16 = 0xFF50;
    pub const USAGE: u8 = 0x34;

    // command: [cmd, seq, args..., data...]
    pub const CMD_HELLO: u8 = 0x01;
    /// total length u16: pause the engine and start writing a blob into RAM
    pub const CMD_BEGIN: u8 = 0x02;
    /// offset u16, count u8, data: write a chunk
    pub const CMD_WRITE: u8 = 0x03;
    /// verify the written blob and make it live (RAM only)
    pub const CMD_COMMIT: u8 = 0x04;
    /// persist the live blob to the next flash slot
    pub const CMD_SAVE: u8 = 0x05;
    /// offset u16, count u8: read back the live blob
    pub const CMD_READ: u8 = 0x06;
    pub const CMD_BOOTLOADER: u8 = 0x07;
    /// blink the LEDs
    pub const CMD_IDENTIFY: u8 = 0x08;
    /// make the built-in default config live (RAM only)
    pub const CMD_LOAD_DEFAULT: u8 = 0x09;
    /// address u16, count u8: read raw code flash (diagnostics, e.g. the config slots)
    pub const CMD_READ_FLASH: u8 = 0x0A;
    /// Largest chunk in a WRITE/READ: report minus [cmd, seq, off_lo, off_hi, count].
    pub const CHUNK: usize = REPORT_SIZE - 5;

    // response: [status, cmd, seq, data...]
    pub const ST_OK: u8 = 0x00;
    pub const ST_BUSY: u8 = 0x01;
    pub const ST_BAD_CMD: u8 = 0x02;
    pub const ST_RANGE: u8 = 0x03;
    pub const ST_CRC: u8 = 0x04;
    pub const ST_FLASH: u8 = 0x05;

    /// Where the live config came from (HELLO response).
    pub const SRC_BUILTIN: u8 = 0;
    pub const SRC_FLASH: u8 = 1;
    pub const SRC_RAM: u8 = 2;
}

/// Header field offsets.
pub mod hdr {
    pub const MAGIC0: usize = 0;
    pub const MAGIC1: usize = 1;
    pub const VERSION: usize = 2;
    pub const N_LAYERS: usize = 3;
    pub const LENGTH: usize = 4;
    pub const CRC: usize = 6;
    pub const TAPPING_TERM: usize = 8;
    pub const BRIGHTNESS: usize = 9;
    pub const N_COMBOS: usize = 10;
    pub const COMBO_TERM: usize = 11;
}

/// Layer record field offsets.
pub mod lyr {
    pub const COLOR: usize = 0;
    pub const IDLE: usize = 3;
    pub const PRESS: usize = 9;
    pub const FLAGS: usize = 15;
    pub const BINDINGS: usize = 16;
}

/// Effect record field offsets.
pub mod fx {
    pub const KIND: usize = 0;
    pub const SPEED: usize = 1;
    pub const COLOR: usize = 2;
    pub const PARAM: usize = 5;
}

/// Binding record types.
pub mod bind {
    pub const SIMPLE: u8 = 1;
    pub const TAPHOLD: u8 = 2;
    pub const SIMPLE_SIZE: usize = 6;
    pub const TAPHOLD_SIZE: usize = 9;
}

/// Program opcodes.
pub mod op {
    pub const END: u8 = 0x00;
    /// mods, usage: hold a keyboard key (with modifiers) down
    pub const KEY_DOWN: u8 = 0x01;
    /// mods, usage: release it
    pub const KEY_UP: u8 = 0x02;
    /// mods, usage: press and release on consecutive ticks
    pub const KEY_TAP: u8 = 0x03;
    /// usage u16: hold a consumer (media) key down
    pub const MEDIA_DOWN: u8 = 0x04;
    /// release the consumer key
    pub const MEDIA_UP: u8 = 0x05;
    /// buttons mask
    pub const MOUSE_DOWN: u8 = 0x06;
    /// buttons mask
    pub const MOUSE_UP: u8 = 0x07;
    /// dx i8, dy i8
    pub const MOUSE_MOVE: u8 = 0x08;
    /// amount i8 (positive = up)
    pub const MOUSE_WHEEL: u8 = 0x09;
    /// ticks u8
    pub const WAIT: u8 = 0x0A;
    /// len u8, ASCII bytes: type text (US layout)
    pub const TYPE: u8 = 0x0B;
    /// sub-op u8, layer u8
    pub const LAYER: u8 = 0x0C;
    /// jump to the USB bootloader
    pub const BOOTLOADER: u8 = 0x0D;
    /// status, data1, data2: send a MIDI channel message on the USB-MIDI interface
    /// (firmware 0.3 and later; older firmware stops the program here)
    pub const MIDI: u8 = 0x0E;
}

/// MIDI channel message status bytes (high nibble; the low nibble is the channel 0-15).
pub mod midi {
    pub const NOTE_OFF: u8 = 0x80;
    pub const NOTE_ON: u8 = 0x90;
    pub const CONTROL_CHANGE: u8 = 0xB0;
    pub const PROGRAM_CHANGE: u8 = 0xC0;
}

/// `LAYER` sub-operations.
pub mod layer_op {
    pub const NEXT: u8 = 0;
    pub const PREV: u8 = 1;
    pub const TO: u8 = 2;
    /// Momentary: push on press, pop on release (`layer while X`).
    pub const PUSH: u8 = 3;
    pub const POP: u8 = 4;
    pub const TOGGLE: u8 = 5;
}

/// Idle (background) LED effects.
pub mod idle {
    pub const OFF: u8 = 0;
    pub const SOLID: u8 = 1;
    /// speed = period in 100 ms units
    pub const BREATHE: u8 = 2;
    /// speed = hue step per tick (x/16)
    pub const RAINBOW: u8 = 3;
    /// layer color -> effect color across the keys
    pub const GRADIENT: u8 = 4;
}

/// Press (reactive) LED effects, drawn over the idle effect.
pub mod press {
    pub const NONE: u8 = 0;
    /// speed = duration in 10 ms units
    pub const FLASH: u8 = 1;
    /// speed = duration in 10 ms units: fades back to idle
    pub const FADE: u8 = 2;
    /// speed = duration in 10 ms units: spreads to neighbouring keys
    pub const RIPPLE: u8 = 3;
}

/// Keyboard modifier bits (HID boot keyboard byte 0).
pub mod mods {
    pub const CTRL: u8 = 0x01;
    pub const SHIFT: u8 = 0x02;
    pub const ALT: u8 = 0x04;
    pub const GUI: u8 = 0x08;
    pub const RCTRL: u8 = 0x10;
    pub const RSHIFT: u8 = 0x20;
    pub const RALT: u8 = 0x40;
    pub const RGUI: u8 = 0x80;
}

// ---------------------------------------------------------------------------------
// Data model
// ---------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgb(pub u8, pub u8, pub u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Effect {
    pub kind: u8,
    pub speed: u8,
    pub color: Rgb,
    pub param: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    KeyDown {
        mods: u8,
        usage: u8,
    },
    KeyUp {
        mods: u8,
        usage: u8,
    },
    KeyTap {
        mods: u8,
        usage: u8,
    },
    MediaDown(u16),
    MediaUp,
    MouseDown(u8),
    MouseUp(u8),
    MouseMove(i8, i8),
    MouseWheel(i8),
    Wait(u8),
    Type(Vec<u8>),
    Layer {
        op: u8,
        layer: u8,
    },
    Bootloader,
    /// A MIDI channel message: status (kind | channel), then its one or two data bytes
    /// (an unused second byte is 0).
    Midi {
        status: u8,
        data1: u8,
        data2: u8,
    },
}

pub type Program = Vec<Op>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Binding {
    Simple { press: Program, release: Program, repeat_ticks: u8 },
    TapHold { tap_press: Program, tap_release: Program, hold_press: Program, hold_release: Program },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    pub color: Rgb,
    pub idle: Effect,
    pub press: Effect,
    pub flags: u8,
    pub keys: [Option<Binding>; NUM_KEYS],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Combo {
    pub mask: u8,
    pub binding: Binding,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub tapping_term_ticks: u8,
    pub combo_term_ticks: u8,
    pub brightness: u8,
    pub layers: Vec<Layer>,
    pub combos: Vec<Combo>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum BlobError {
    #[error("config is {size} bytes, the macropad holds at most {max}")]
    TooLarge { size: usize, max: usize },
    #[error("a config needs between 1 and {max} layers, got {got}")]
    LayerCount { got: usize, max: usize },
    #[error("at most {max} combos are supported, got {got}")]
    ComboCount { got: usize, max: usize },
    #[error("text in a `type` op is {0} bytes; at most 255 per op")]
    TextTooLong(usize),
    #[error("blob is truncated or malformed at offset {0}")]
    Malformed(usize),
    #[error("bad magic or unsupported version")]
    BadHeader,
    #[error("CRC mismatch: stored {stored:#06x}, computed {computed:#06x}")]
    Crc { stored: u16, computed: u16 },
}

// ---------------------------------------------------------------------------------
// CRC-16/CCITT-FALSE (poly 0x1021, init 0xFFFF): cheap enough for an 8051
// ---------------------------------------------------------------------------------

pub fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

// ---------------------------------------------------------------------------------
// Encoder
// ---------------------------------------------------------------------------------

/// Holds bindings and programs. Identical records are stored once (interned), so a
/// binding repeated on every layer costs its bytes only once.
struct Heap {
    bytes: Vec<u8>,
    base: usize,
    interned: std::collections::HashMap<Vec<u8>, u16>,
}

impl Heap {
    fn offset(&self) -> u16 {
        (self.base + self.bytes.len()) as u16
    }

    /// Store `record` (or find an identical one) and return its offset.
    fn intern(&mut self, record: Vec<u8>) -> u16 {
        if let Some(&at) = self.interned.get(&record) {
            return at;
        }
        let at = self.offset();
        self.bytes.extend(&record);
        self.interned.insert(record, at);
        at
    }

    fn program(&mut self, prog: &Program) -> Result<u16, BlobError> {
        if prog.is_empty() {
            return Ok(0);
        }
        let mut rec = Vec::new();
        for op in prog {
            encode_op(op, &mut rec)?;
        }
        rec.push(op::END);
        Ok(self.intern(rec))
    }

    fn binding(&mut self, b: &Binding) -> Result<u16, BlobError> {
        // Programs first, so the binding record can point at them.
        let mut rec = Vec::new();
        match b {
            Binding::Simple { press, release, repeat_ticks } => {
                let p = self.program(press)?;
                let r = self.program(release)?;
                rec.push(bind::SIMPLE);
                rec.extend(p.to_le_bytes());
                rec.extend(r.to_le_bytes());
                rec.push(*repeat_ticks);
            }
            Binding::TapHold { tap_press, tap_release, hold_press, hold_release } => {
                let offs = [
                    self.program(tap_press)?,
                    self.program(tap_release)?,
                    self.program(hold_press)?,
                    self.program(hold_release)?,
                ];
                rec.push(bind::TAPHOLD);
                for o in offs {
                    rec.extend(o.to_le_bytes());
                }
            }
        }
        Ok(self.intern(rec))
    }
}

fn encode_op(op: &Op, out: &mut Vec<u8>) -> Result<(), BlobError> {
    match op {
        Op::KeyDown { mods, usage } => out.extend([op::KEY_DOWN, *mods, *usage]),
        Op::KeyUp { mods, usage } => out.extend([op::KEY_UP, *mods, *usage]),
        Op::KeyTap { mods, usage } => out.extend([op::KEY_TAP, *mods, *usage]),
        Op::MediaDown(u) => {
            out.push(op::MEDIA_DOWN);
            out.extend(u.to_le_bytes());
        }
        Op::MediaUp => out.push(op::MEDIA_UP),
        Op::MouseDown(b) => out.extend([op::MOUSE_DOWN, *b]),
        Op::MouseUp(b) => out.extend([op::MOUSE_UP, *b]),
        Op::MouseMove(dx, dy) => out.extend([op::MOUSE_MOVE, *dx as u8, *dy as u8]),
        Op::MouseWheel(d) => out.extend([op::MOUSE_WHEEL, *d as u8]),
        Op::Wait(t) => out.extend([op::WAIT, *t]),
        Op::Type(text) => {
            if text.len() > 255 {
                return Err(BlobError::TextTooLong(text.len()));
            }
            out.extend([op::TYPE, text.len() as u8]);
            out.extend(text);
        }
        Op::Layer { op: sub, layer } => out.extend([op::LAYER, *sub, *layer]),
        Op::Bootloader => out.push(op::BOOTLOADER),
        Op::Midi { status, data1, data2 } => out.extend([op::MIDI, *status, *data1, *data2]),
    }
    Ok(())
}

fn encode_effect(e: &Effect, out: &mut Vec<u8>) {
    out.extend([e.kind, e.speed, e.color.0, e.color.1, e.color.2, e.param]);
}

impl Config {
    /// Encode to the binary blob the engine runs, with header, length and CRC filled in.
    pub fn encode(&self) -> Result<Vec<u8>, BlobError> {
        if self.layers.is_empty() || self.layers.len() > MAX_LAYERS {
            return Err(BlobError::LayerCount { got: self.layers.len(), max: MAX_LAYERS });
        }
        if self.combos.len() > MAX_COMBOS {
            return Err(BlobError::ComboCount { got: self.combos.len(), max: MAX_COMBOS });
        }

        let tables = HEADER_SIZE + self.layers.len() * LAYER_SIZE + self.combos.len() * COMBO_SIZE;
        let mut heap = Heap { bytes: Vec::new(), base: tables, interned: Default::default() };

        let mut layer_bytes = Vec::with_capacity(self.layers.len() * LAYER_SIZE);
        for l in &self.layers {
            layer_bytes.extend([l.color.0, l.color.1, l.color.2]);
            encode_effect(&l.idle, &mut layer_bytes);
            encode_effect(&l.press, &mut layer_bytes);
            layer_bytes.push(l.flags);
            for k in &l.keys {
                let off = match k {
                    Some(b) => heap.binding(b)?,
                    None => 0,
                };
                layer_bytes.extend(off.to_le_bytes());
            }
        }

        let mut combo_bytes = Vec::with_capacity(self.combos.len() * COMBO_SIZE);
        for c in &self.combos {
            let off = heap.binding(&c.binding)?;
            combo_bytes.push(c.mask);
            combo_bytes.extend(off.to_le_bytes());
        }

        let size = tables + heap.bytes.len();
        if size > MAX_BLOB {
            return Err(BlobError::TooLarge { size, max: MAX_BLOB });
        }

        let mut out = Vec::with_capacity(size);
        out.extend(MAGIC);
        out.push(VERSION);
        out.push(self.layers.len() as u8);
        out.extend((size as u16).to_le_bytes());
        out.extend([0, 0]); // CRC placeholder
        out.push(self.tapping_term_ticks);
        out.push(self.brightness);
        out.push(self.combos.len() as u8);
        out.push(self.combo_term_ticks);
        debug_assert_eq!(out.len(), HEADER_SIZE);
        out.extend(layer_bytes);
        out.extend(combo_bytes);
        out.extend(heap.bytes);

        let crc = crc16(&out[CRC_START..]);
        out[hdr::CRC..hdr::CRC + 2].copy_from_slice(&crc.to_le_bytes());
        Ok(out)
    }
}

// ---------------------------------------------------------------------------------
// Validation (what the engine checks before accepting a blob)
// ---------------------------------------------------------------------------------

/// Check magic, version, length and CRC: the same checks the firmware performs.
pub fn verify(blob: &[u8]) -> Result<(), BlobError> {
    if blob.len() < HEADER_SIZE || blob[0..2] != MAGIC || blob[hdr::VERSION] != VERSION {
        return Err(BlobError::BadHeader);
    }
    let len = u16::from_le_bytes([blob[hdr::LENGTH], blob[hdr::LENGTH + 1]]) as usize;
    if len > blob.len() || !(HEADER_SIZE..=MAX_BLOB).contains(&len) {
        return Err(BlobError::Malformed(hdr::LENGTH));
    }
    let stored = u16::from_le_bytes([blob[hdr::CRC], blob[hdr::CRC + 1]]);
    let computed = crc16(&blob[CRC_START..len]);
    if stored != computed {
        return Err(BlobError::Crc { stored, computed });
    }
    Ok(())
}

/// Bytes in each opcode, as the engine steps past it (`TYPE` is 2 + its length).
fn op_len(code: &[u8]) -> Option<usize> {
    Some(match code.first()? {
        &op::END | &op::MEDIA_UP | &op::BOOTLOADER => 1,
        &op::MOUSE_DOWN | &op::MOUSE_UP | &op::MOUSE_WHEEL | &op::WAIT => 2,
        &op::KEY_DOWN | &op::KEY_UP | &op::KEY_TAP | &op::MEDIA_DOWN | &op::MOUSE_MOVE | &op::LAYER => 3,
        &op::MIDI => 4,
        &op::TYPE => 2 + *code.get(1)? as usize,
        _ => return None,
    })
}

/// Every opcode the programs of a (verified) blob use. Lets a tool tell whether a
/// config needs a newer firmware, e.g. for [`op::MIDI`].
pub fn opcodes(blob: &[u8]) -> Result<std::collections::BTreeSet<u8>, BlobError> {
    let byte = |i: usize| blob.get(i).copied().ok_or(BlobError::Malformed(i));
    let u16at = |i: usize| -> Result<usize, BlobError> { Ok(u16::from_le_bytes([byte(i)?, byte(i + 1)?]) as usize) };
    let layers = byte(hdr::N_LAYERS)? as usize;
    let combos = HEADER_SIZE + layers * LAYER_SIZE;
    let mut bindings = Vec::new();
    for l in 0..layers {
        for k in 0..NUM_KEYS {
            bindings.push(u16at(HEADER_SIZE + l * LAYER_SIZE + lyr::BINDINGS + 2 * k)?);
        }
    }
    for c in 0..byte(hdr::N_COMBOS)? as usize {
        bindings.push(u16at(combos + c * COMBO_SIZE + 1)?);
    }
    let mut out = std::collections::BTreeSet::new();
    for b in bindings.into_iter().filter(|&b| b != 0) {
        let programs = match byte(b)? {
            bind::SIMPLE => 2,
            bind::TAPHOLD => 4,
            _ => return Err(BlobError::Malformed(b)),
        };
        for p in 0..programs {
            let mut pc = u16at(b + 1 + 2 * p)?;
            while pc != 0 {
                let code = blob.get(pc..).ok_or(BlobError::Malformed(pc))?;
                let n = op_len(code).ok_or(BlobError::Malformed(pc))?;
                if code[0] == op::END {
                    break;
                }
                out.insert(code[0]);
                pc += n;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
