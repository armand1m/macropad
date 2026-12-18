//! `push4`: talk to the Push-4 macropad running the engine firmware.

mod device;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use device::Device;
use p4_blob::*;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "push4", version, about = "Configure the Push-4 macropad")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show what the connected macropad is running
    Info,
    /// Upload a compiled config blob (.bin) live (RAM only; add --save to keep it)
    Upload {
        file: PathBuf,
        #[arg(long)]
        save: bool,
    },
    /// Upload a built-in demo config that exercises every LED effect (RAM only)
    Demo,
    /// Persist the live config to flash (uses one of ~800 flash writes)
    Save,
    /// Read the live config back and check it
    Read {
        /// Write the blob to this file
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Go back to the built-in default config (RAM only)
    LoadDefault,
    /// Blink the LEDs
    Identify,
    /// Reboot into the USB bootloader for a firmware update
    Bootloader,
    /// Write the built-in default config as a blob file
    DumpDefault { out: PathBuf },
}

fn source_name(s: u8) -> &'static str {
    match s {
        proto::SRC_BUILTIN => "built-in default",
        proto::SRC_FLASH => "saved in flash",
        proto::SRC_RAM => "live upload (not saved)",
        _ => "unknown",
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::DumpDefault { out } => {
            std::fs::write(&out, builtin_default().encode()?)?;
            println!("wrote {}", out.display());
        }
        Cmd::Info => {
            let mut d = Device::open()?;
            let h = d.hello()?;
            println!("Push-4 engine firmware {}.{}", h.fw_version.0, h.fw_version.1);
            println!("  protocol v{}, blob format v{}", h.proto_version, h.blob_version);
            println!("  config: {} bytes of {} ({})", h.live_len, h.max_blob, source_name(h.source));
            println!("  layers: {} (active: {})", h.layers, h.active_layer);
            println!(
                "  flash saves: {} so far, rotating over {} slots (~{} total before wear)",
                h.saves,
                h.slots,
                h.slots as u32 * 200
            );
            if h.uploading {
                println!("  an upload is in progress");
            }
        }
        Cmd::Upload { file, save } => {
            let blob = std::fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
            let mut d = Device::open()?;
            d.upload(&blob)?;
            println!("uploaded {} bytes (live)", blob.len());
            if save {
                println!("saved to flash (save #{})", d.save()?);
            }
        }
        Cmd::Demo => {
            let blob = demo_config().encode()?;
            let mut d = Device::open()?;
            d.upload(&blob)?;
            println!(
                "demo uploaded ({} bytes, live only): key 4 cycles rainbow/ripple, breathe/flash, \
                 gradient/fade, mouse. Unplug or `push4 load-default` to undo.",
                blob.len()
            );
        }
        Cmd::Save => {
            let mut d = Device::open()?;
            println!("saved to flash (save #{})", d.save()?);
        }
        Cmd::Read { out } => {
            let mut d = Device::open()?;
            let h = d.hello()?;
            let blob = d.read(h.live_len as usize)?;
            match verify(&blob) {
                Ok(()) => println!("read {} bytes: valid config, CRC ok", blob.len()),
                Err(e) => println!("read {} bytes: {e}", blob.len()),
            }
            if let Some(out) = out {
                std::fs::write(&out, &blob)?;
                println!("wrote {}", out.display());
            }
        }
        Cmd::LoadDefault => {
            Device::open()?.simple(proto::CMD_LOAD_DEFAULT)?;
            println!("built-in default is live (the saved config loads again after a replug)");
        }
        Cmd::Identify => Device::open()?.simple(proto::CMD_IDENTIFY)?,
        Cmd::Bootloader => {
            Device::open()?.simple(proto::CMD_BOOTLOADER)?;
            println!("rebooting into the bootloader");
        }
    }
    Ok(())
}

/// A config that exercises the engine: every idle and press effect, a typed macro,
/// tap/hold, repeat-while-held mouse movement, and a combo.
fn demo_config() -> Config {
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

#[cfg(test)]
mod tests {
    #[test]
    fn demo_config_fits_and_verifies() {
        let blob = super::demo_config().encode().unwrap();
        assert!(blob.len() <= p4_blob::MAX_BLOB);
        p4_blob::verify(&blob).unwrap();
    }
}
