//! `push4`: talk to the Push-4 macropad running the engine firmware.

mod device;
mod sim;
mod update;
mod wch;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use device::Device;
use p4_blob::*;
use std::io::{BufRead, IsTerminal, Write};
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
    /// Install the newest push4 and p4-lsp release (the board's firmware is not touched)
    Update {
        /// Only say whether a newer release exists
        #[arg(long)]
        check: bool,
    },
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
        /// Also save it to config flash, so it survives unplugging (uses one of ~800 saves)
        #[arg(long)]
        save: bool,
        /// Accept the flash-write warning without asking (for scripts)
        #[arg(short = 'y', long)]
        yes: bool,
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
    /// Save the live config to config flash, so it survives unplugging (uses one of ~800 saves)
    Save {
        /// Accept the flash-write warning without asking (for scripts)
        #[arg(short = 'y', long)]
        yes: bool,
    },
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
    /// writes and verifies. Saved configs are kept. Uses one code-flash program cycle.
    FlashFirmware {
        /// Firmware image, .bin or .ihx (default: firmware/build/push4.bin in a source checkout)
        file: Option<PathBuf>,
        /// Only check whether the board already runs this image (writes nothing, never prompts)
        #[arg(long)]
        verify_only: bool,
        /// Accept the flash-write warning without asking (for scripts)
        #[arg(short = 'y', long)]
        yes: bool,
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
    // The daily look for a newer release runs while the command does, and its
    // notice comes after the command's own output (and errors).
    let check = match cli.cmd {
        Cmd::Update { .. } | Cmd::DumpDefault { .. } => update::Background::none(),
        _ => update::start_check(),
    };
    let result = run(cli.cmd);
    check.finish();
    result
}

fn run(cmd: Cmd) -> Result<()> {
    match cmd {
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
        Cmd::Upload { file, save, yes } => {
            let blob = load_config(&file)?;
            let mut d = Device::open()?;
            let h = d.hello()?;
            if let Some(w) = firmware_too_old(&blob, h.fw_version) {
                eprintln!("warning: {w}");
            }
            if save {
                print!("{}", config_save_warning(h.saves, h.slots, true));
                confirm_flash(yes)?;
            }
            d.upload(&blob)?;
            println!("uploaded {}: {} (live)", file.display(), summary(&blob));
            if save {
                println!("saved to config flash (save #{})", d.save()?);
            } else {
                println!(
                    "RAM only: the flash was not touched. Unplug the board or run `push4 load-default` to undo it."
                );
                println!("To keep it, run `push4 save` (writes one config-flash slot; asks first).");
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
        Cmd::Save { yes } => {
            let mut d = Device::open()?;
            let h = d.hello()?;
            print!("{}", config_save_warning(h.saves, h.slots, false));
            confirm_flash(yes)?;
            println!("saved to config flash (save #{})", d.save()?);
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
        Cmd::FlashFirmware { file, verify_only, yes } => flash_firmware(file, verify_only, yes)?,
        Cmd::Update { check } => update::run(check)?,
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

/// Engine firmware older than 0.3 has no USB-MIDI: it stops a program at a MIDI op.
const MIDI_FIRMWARE: (u8, u8) = (0, 3);

/// Why this config won't fully work on the board's firmware, if it won't.
fn firmware_too_old(blob: &[u8], fw: (u8, u8)) -> Option<String> {
    let midi = p4_blob::opcodes(blob).is_ok_and(|ops| ops.contains(&op::MIDI));
    (midi && fw < MIDI_FIRMWARE).then(|| {
        format!(
            "this config sends MIDI, which needs engine firmware {}.{} or later; the board runs {}.{}, \
             so its MIDI keys will do nothing. Update it with `push4 flash-firmware`.",
            MIDI_FIRMWARE.0, MIDI_FIRMWARE.1, fw.0, fw.1
        )
    })
}

/// Explain a config-flash save in plain words: what is written, what it costs and
/// what the alternative is. Printed before the confirmation prompt.
fn config_save_warning(saves: u16, slots: u8, upload_too: bool) -> String {
    let slots = if slots == 0 { 4 } else { slots };
    let total = u32::from(slots) * 200;
    let mut out = String::from("About to write to config flash (not a firmware update):\n");
    if upload_too {
        out.push_str("  • First uploads the config to RAM so it becomes live now.\n");
    }
    out.push_str(&format!("  • Saves the live config into the next of {slots} config-flash slots at 0x3000-0x37FF.\n"));
    out.push_str("  • It will survive unplugging and firmware updates; this is not the engine firmware.\n");
    out.push_str(&format!(
        "  • Wear: one config-flash save. The board has saved {saves} times so far; {slots} slots at the rated ~200 cycles each give about {total} saves.\n"
    ));
    out.push_str(
        "  • Want no flash wear at all? Use `push4 upload FILE` without `--save` (RAM only, undone by unplugging).\n",
    );
    out
}

fn firmware_update_warning(path: &Path, bytes: usize) -> String {
    format!(
        "About to update the engine firmware: {}\n\
         \x20 • Image: {bytes} bytes, written to code flash at 0x0000-0x2FFF (the 12 KB code area).\n\
         \x20 • Wear: one code-flash program cycle. The CH552 is rated for about 200 program cycles.\n\
         \x20 • Saved configs in the 4 config-flash slots at 0x3000-0x37FF are kept. The bootloader at 0x3800 is untouched.\n\
         \x20 • The board reboots into its bootloader, writes, verifies and restarts. Layout changes never need this.\n\
         \x20 • To check what is installed without writing, use `push4 flash-firmware --verify-only`.\n",
        path.display()
    )
}

/// Ask before a flash write. `--yes` skips the prompt; a non-interactive shell
/// refuses instead of hanging or silently writing.
fn confirm_flash_with(
    assume_yes: bool,
    interactive: bool,
    reader: &mut impl BufRead,
    writer: &mut impl Write,
) -> Result<()> {
    if assume_yes {
        return Ok(());
    }
    if !interactive {
        bail!("refusing to write flash from a non-interactive shell; nothing was written. Re-run with --yes if this is intended.");
    }
    write!(writer, "Continue and write to flash? [y/N] ")?;
    writer.flush()?;
    let mut answer = String::new();
    reader.read_line(&mut answer)?;
    match answer.trim().to_ascii_lowercase().as_str() {
        "y" | "yes" => Ok(()),
        _ => bail!("cancelled; nothing was written to flash."),
    }
}

fn confirm_flash(assume_yes: bool) -> Result<()> {
    let stdin = std::io::stdin();
    let interactive = stdin.is_terminal();
    confirm_flash_with(assume_yes, interactive, &mut stdin.lock(), &mut std::io::stdout())
}

fn flash_firmware(file: Option<PathBuf>, verify_only: bool, yes: bool) -> Result<()> {
    let path = match file {
        Some(path) => path,
        None => {
            let local = PathBuf::from("firmware/build/push4.bin");
            if local.is_file() {
                local
            } else {
                bail!(
                    "no firmware image given and firmware/build/push4.bin was not found.\n\
                     Download push4-firmware.bin from https://github.com/armand1m/macropad/releases/latest, \
                     or build it with `make -C firmware`, then run `push4 flash-firmware PATH`."
                );
            }
        }
    };
    let image = wch::load_image(&path)?;
    if verify_only {
        println!("{}: {} bytes (verify only; nothing will be written)", path.display(), image.len());
    } else {
        print!("{}", firmware_update_warning(&path, image.len()));
        confirm_flash(yes)?;
    }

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
    use super::*;
    use std::io::Cursor;

    #[test]
    fn demo_config_fits_and_verifies() {
        let blob = p4_lang::demo_config().encode().unwrap();
        assert!(blob.len() <= p4_blob::MAX_BLOB);
        p4_blob::verify(&blob).unwrap();
    }

    #[test]
    fn confirm_accepts_only_yes_on_an_interactive_prompt() {
        for answer in ["y\n", "yes\n", " Y \n"] {
            let mut out = Vec::new();
            confirm_flash_with(false, true, &mut Cursor::new(answer), &mut out).unwrap();
            assert_eq!(String::from_utf8(out).unwrap(), "Continue and write to flash? [y/N] ");
        }
        for answer in ["", "\n", "n\n", "no\n", "maybe\n"] {
            let mut out = Vec::new();
            let err = confirm_flash_with(false, true, &mut Cursor::new(answer), &mut out).unwrap_err().to_string();
            assert!(err.contains("cancelled"), "{err}");
            assert!(String::from_utf8(out).unwrap().contains("[y/N]"));
        }
    }

    #[test]
    fn confirm_refuses_noninteractive_without_yes_and_yes_skips_the_prompt() {
        let mut out = Vec::new();
        let err = confirm_flash_with(false, false, &mut Cursor::new("y\n"), &mut out).unwrap_err().to_string();
        assert!(err.contains("non-interactive") && err.contains("--yes"), "{err}");
        assert!(out.is_empty(), "no prompt is printed when stdin is not a terminal");

        let mut out = Vec::new();
        confirm_flash_with(true, false, &mut Cursor::new(""), &mut out).unwrap();
        assert!(out.is_empty());
        confirm_flash_with(true, true, &mut Cursor::new("n\n"), &mut out).unwrap();
        assert!(out.is_empty(), "--yes neither prompts nor reads an answer");
    }

    #[test]
    fn warns_when_a_midi_config_meets_older_firmware() {
        let midi = p4_lang::compile_blob("layer a { k1 midi note c4 }").unwrap();
        let plain = p4_lang::compile_blob("layer a { k1 a }").unwrap();
        let w = firmware_too_old(&midi, (0, 2)).expect("0.2 has no MIDI");
        assert!(w.contains("needs engine firmware 0.3 or later; the board runs 0.2"), "{w}");
        assert_eq!(firmware_too_old(&midi, (0, 3)), None);
        assert_eq!(firmware_too_old(&plain, (0, 2)), None);
    }

    #[test]
    fn config_save_warning_names_the_region_wear_and_ram_alternative() {
        let text = config_save_warning(17, 4, true);
        assert!(text.contains("not a firmware update"));
        assert!(text.contains("First uploads the config to RAM"));
        assert!(text.contains("0x3000-0x37FF"));
        assert!(text.contains("about 800 saves"));
        assert!(text.contains("saved 17 times"));
        assert!(text.contains("RAM only"));
        assert!(!config_save_warning(0, 0, false).contains("First uploads"));
    }

    #[test]
    fn firmware_warning_names_code_flash_wear_and_preserved_configs() {
        let text = firmware_update_warning(Path::new("firmware/build/push4.bin"), 10_761);
        assert!(text.contains("firmware/build/push4.bin"));
        assert!(text.contains("10761 bytes"));
        assert!(text.contains("0x0000-0x2FFF"));
        assert!(text.contains("one code-flash program cycle"));
        assert!(text.contains("about 200 program cycles"));
        assert!(text.contains("0x3000-0x37FF are kept"));
        assert!(text.contains("0x3800 is untouched"));
        assert!(text.contains("--verify-only"));
    }

    #[test]
    fn missing_firmware_default_is_actionable_and_never_guesses_the_build_machine_path() {
        let err = flash_firmware(None, true, true).unwrap_err().to_string();
        assert!(err.contains("no firmware image given"), "{err}");
        assert!(err.contains("releases/latest"), "{err}");
        assert!(!err.contains("/Users/"), "must not mention the build machine's source tree: {err}");
    }
}
