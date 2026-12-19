//! `push4`: talk to the Push-4 macropad running the engine firmware.

mod device;
mod sim;
mod wch;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use device::Device;
use p4_blob::*;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::time::Duration;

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
    /// Check a .p4 config for errors without touching the macropad
    Check { file: PathBuf },
    /// Compile a .p4 config to the binary blob the firmware loads
    Build {
        file: PathBuf,
        /// Output file (default: the input with a .bin extension)
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Upload a config (.p4, or a compiled .bin) live: RAM only, unless --save
    Upload {
        file: PathBuf,
        /// Also save it to flash, so it survives unplugging (uses one of ~800 flash writes)
        #[arg(long)]
        save: bool,
    },
    /// Upload examples/demo.p4, which exercises every LED effect (RAM only)
    Demo,
    /// Try a config on the real engine in the terminal, no macropad needed
    Sim {
        file: PathBuf,
        /// Run steps instead and print a timeline, e.g. "tap 4; hold 1 300ms; tap 1+3"
        #[arg(long)]
        script: Option<String>,
    },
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
    /// Update the firmware: reboots the board into its bootloader, then erases,
    /// writes and verifies. Saved configs are kept. Uses one flash write.
    FlashFirmware {
        /// Firmware image, .bin or .ihx (default: firmware/build/push4.bin)
        file: Option<PathBuf>,
        /// Only check whether the board already runs this image (writes nothing)
        #[arg(long)]
        verify_only: bool,
    },
    /// Hex-dump raw code flash, e.g. a config slot at 0x3000 (diagnostics)
    Peek {
        /// Address, e.g. 0x3000
        #[arg(value_parser = parse_addr)]
        addr: u16,
        /// Number of bytes
        #[arg(default_value_t = 64)]
        len: usize,
    },
    /// Write the built-in default config (examples/default.p4) as a blob file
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
            std::fs::write(&out, p4_lang::default_config().encode()?)?;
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
        Cmd::Sim { file, script: None } => sim::interactive(&file, &load_config)?,
        Cmd::Sim { file, script: Some(script) } => {
            let blob = load_config(&file)?;
            let names = std::fs::read_to_string(&file).map(|s| p4_lang::layer_names(&s)).unwrap_or_default();
            let steps = sim::parse_script(&script)?;
            print!("{}", sim::run_script(&blob, &names, &steps, std::io::stdout().is_terminal())?);
        }
        Cmd::Check { file } => {
            let blob = load_config(&file)?;
            println!("{}: ok, {}", file.display(), summary(&blob));
        }
        Cmd::Build { file, out } => {
            let blob = load_config(&file)?;
            let out = out.unwrap_or_else(|| file.with_extension("bin"));
            std::fs::write(&out, &blob).with_context(|| format!("writing {}", out.display()))?;
            println!("wrote {}: {}", out.display(), summary(&blob));
        }
        Cmd::Upload { file, save } => {
            let blob = load_config(&file)?;
            let mut d = Device::open()?;
            d.upload(&blob)?;
            println!("uploaded {}: {} (live)", file.display(), summary(&blob));
            if save {
                println!("saved to flash (save #{})", d.save()?);
            }
        }
        Cmd::Demo => {
            let blob = p4_lang::demo_config().encode()?;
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
        Cmd::Peek { addr, len } => {
            let bytes = Device::open()?.read_flash(addr, len)?;
            for (i, row) in bytes.chunks(16).enumerate() {
                let hex: Vec<String> = row.iter().map(|b| format!("{b:02x}")).collect();
                println!("{:04x}  {}", addr as usize + i * 16, hex.join(" "));
            }
        }
        Cmd::Bootloader => {
            Device::open()?.simple(proto::CMD_BOOTLOADER)?;
            println!("rebooting into the bootloader");
        }
        Cmd::FlashFirmware { file, verify_only } => flash_firmware(file, verify_only)?,
    }
    Ok(())
}

/// A config from a .p4 source (compiled, with errors rendered against the source)
/// or an already compiled .bin (verified).
fn load_config(path: &Path) -> Result<Vec<u8>> {
    let data = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    if path.extension().is_some_and(|e| e == "bin") {
        verify(&data).with_context(|| format!("{} is not a valid config blob", path.display()))?;
        return Ok(data);
    }
    let src = String::from_utf8(data).with_context(|| format!("{} is not UTF-8 text", path.display()))?;
    p4_lang::compile_blob(&src).map_err(|diags| {
        let name = path.display().to_string();
        eprint!("{}", p4_lang::render(&diags, &name, &src, std::io::stderr().is_terminal()));
        let n = diags.len();
        anyhow::anyhow!("{name}: {n} error{}", if n == 1 { "" } else { "s" })
    })
}

fn summary(blob: &[u8]) -> String {
    let combos = blob[hdr::N_COMBOS];
    format!(
        "{} layer{}, {} combo{}, {} of {} bytes",
        blob[hdr::N_LAYERS],
        if blob[hdr::N_LAYERS] == 1 { "" } else { "s" },
        combos,
        if combos == 1 { "" } else { "s" },
        blob.len(),
        MAX_BLOB
    )
}

fn flash_firmware(file: Option<PathBuf>, verify_only: bool) -> Result<()> {
    use std::io::Write;
    let path = file.unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../firmware/build/push4.bin"));
    let image = wch::load_image(&path)?;
    println!("{}: {} bytes", path.display(), image.len());

    match Device::open() {
        Ok(mut d) => {
            d.simple(proto::CMD_BOOTLOADER)?;
            println!("asked the Push-4 to reboot into its bootloader");
        }
        Err(_) => println!(
            "no Push-4 running the engine firmware; waiting for the bootloader.\n\
             (Unplug it, hold key 1 while plugging it back in, and accept macOS's \"Allow accessory\" prompt.)"
        ),
    }
    let mut bl = wch::Bootloader::new(wch::Usb::wait_and_open(Duration::from_secs(60))?, wch::Rng::from_time());
    let info = bl.identify()?;
    println!("found CH552 (bootloader {})", info.bootloader);

    let total = image.len();
    let tty = std::io::stdout().is_terminal();
    let bar = |what: &'static str| {
        let mut last = usize::MAX;
        move |done: usize| {
            let pct = done * 100 / total;
            if tty && pct != last {
                last = pct;
                print!("\r  {what} {pct:>3}%");
                let _ = std::io::stdout().flush();
            } else if !tty && done == total {
                print!("  {what} done");
            }
        }
    };
    let result = (|| -> Result<()> {
        if !verify_only {
            bl.erase(wch::CODE_SIZE)?;
            bl.write(&image, &mut bar("writing  "))?;
            println!();
        }
        bl.verify(&image, &mut bar("verifying"))?;
        println!();
        Ok(())
    })();
    bl.reset();
    match (result, verify_only) {
        (Ok(()), true) => println!("the board runs exactly this image; restarted it"),
        (Ok(()), false) => println!("flashed and verified; restarted into the new firmware"),
        (Err(e), true) => {
            println!();
            println!("the board's firmware differs from this image ({e:#}); restarted it unchanged");
        }
        (Err(e), false) => {
            println!();
            return Err(e.context(
                "flashing failed. The bootloader is still on the chip: hold key 1 while plugging in and run this again",
            ));
        }
    }
    Ok(())
}

fn parse_addr(s: &str) -> std::result::Result<u16, String> {
    let r = match s.strip_prefix("0x") {
        Some(h) => u16::from_str_radix(h, 16),
        None => s.parse(),
    };
    r.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn demo_config_fits_and_verifies() {
        let blob = p4_lang::demo_config().encode().unwrap();
        assert!(blob.len() <= p4_blob::MAX_BLOB);
        p4_blob::verify(&blob).unwrap();
    }
}
