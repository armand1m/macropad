//! Flashing the CH552 through WCH's factory USB bootloader (v2.x, USB 4348:55e0).
//!
//! The protocol is undocumented; this follows ch55xtool (github.com/MarsTechHAN/ch552tool),
//! which flashed this board first, and its tests pin our packets and key derivation to
//! the bytes ch55xtool produces. Every request and reply is one bulk packet:
//!   request  [cmd, len lo, len hi, payload...]          on EP 0x02
//!   reply    [cmd, status, len lo, len hi, payload...]  on EP 0x82
//! Data written or verified is XOR-ed with an 8-byte key derived from a random "key
//! base" we send first and a checksum of the chip's unique ID.

use anyhow::{bail, ensure, Context, Result};
use std::time::Duration;

pub const VID: u16 = 0x4348;
pub const PID: u16 = 0x55e0;
pub const EP_OUT: u8 = 0x02;
pub const EP_IN: u8 = 0x82;
const PACKET: usize = 64;

pub const CH552_ID: u8 = 0x52;
/// The engine's code must end below the config slots (firmware/Makefile CODE_SIZE),
/// and only that much is erased, so saved configs survive a firmware update.
pub const CODE_SIZE: usize = 0x3000;

mod cmd {
    pub const DETECT: u8 = 0xA1;
    pub const END: u8 = 0xA2;
    pub const SET_KEY: u8 = 0xA3;
    pub const ERASE: u8 = 0xA4;
    pub const WRITE: u8 = 0xA5;
    pub const VERIFY: u8 = 0xA6;
    pub const READ_CONFIG: u8 = 0xA7;
}
const DETECT_PAYLOAD: &[u8] = b"\x42\x10MCU ISP & WCH.CN";
const CFG_BOOTVER: u16 = 0x08;
const CFG_UID: u16 = 0x10;

/// One request, one reply.
pub trait Transport {
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>>;
}

impl<T: Transport> Transport for &mut T {
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>> {
        (**self).exchange(request)
    }
}

pub fn request(cmd: u8, payload: &[u8]) -> Vec<u8> {
    let mut p = vec![cmd];
    p.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    p.extend_from_slice(payload);
    p
}

/// The 8-byte XOR key for a key base (30-61 random bytes), as the bootloader derives it.
pub fn derive_key(chip_id: u8, uid_sum: u8, base: &[u8]) -> [u8; 8] {
    let n = base.len();
    let at = |i: usize| uid_sum ^ base[i];
    let mut k =
        [at(4 * (n / 7)), at(n / 5), at(n / 7), at(6 * (n / 7)), at(3 * (n / 7)), at(3 * (n / 5)), at(5 * (n / 7)), 0];
    k[7] = chip_id.wrapping_add(k[0]);
    k
}

/// WRITE/VERIFY payloads: [addr u32, filler byte, data XOR key]. Each carries up to
/// 56 bytes (a 64-byte packet less 3 header and 5 address bytes); the last is
/// zero-padded to a multiple of 8.
pub fn data_payloads(image: &[u8], key: &[u8; 8], filler: &mut impl FnMut() -> u8) -> Vec<Vec<u8>> {
    const CHUNK: usize = PACKET - 3 - 5;
    image
        .chunks(CHUNK)
        .enumerate()
        .map(|(i, chunk)| {
            let mut data = chunk.to_vec();
            data.resize(chunk.len().div_ceil(8) * 8, 0);
            for (j, b) in data.iter_mut().enumerate() {
                *b ^= key[j & 7];
            }
            let mut p = ((i * CHUNK) as u32).to_le_bytes().to_vec();
            p.push(filler());
            p.extend(data);
            p
        })
        .collect()
}

/// A small PRNG for key bases and filler bytes: these only obfuscate the transfer,
/// they protect nothing, so a time-seeded xorshift is plenty.
pub struct Rng(u64);
impl Rng {
    pub fn from_time() -> Self {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        Rng(t | 1)
    }
    pub fn byte(&mut self) -> u8 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 32) as u8
    }
}

pub struct ChipInfo {
    pub chip_id: u8,
    pub bootloader: String,
    pub uid: [u8; 8],
}

pub struct Bootloader<T: Transport> {
    t: T,
    rng: Rng,
    info: Option<ChipInfo>,
}

impl<T: Transport> Bootloader<T> {
    pub fn new(t: T, rng: Rng) -> Self {
        Bootloader { t, rng, info: None }
    }

    /// Send a command; returns (status, payload).
    fn call(&mut self, c: u8, payload: &[u8]) -> Result<(u8, Vec<u8>)> {
        let r = self.t.exchange(&request(c, payload))?;
        ensure!(r.len() >= 4 && r[0] == c, "bootloader gave a malformed reply to {c:#04x}: {r:02x?}");
        let len = u16::from_le_bytes([r[2], r[3]]) as usize;
        ensure!(r.len() >= 4 + len, "bootloader reply to {c:#04x} is truncated");
        Ok((r[1], r[4..4 + len].to_vec()))
    }

    /// Commands that answer with a payload whose first byte is 0 on success.
    fn call_ok(&mut self, c: u8, payload: &[u8], what: &str) -> Result<()> {
        let (_, p) = self.call(c, payload)?;
        ensure!(p.first() == Some(&0), "{what} failed (bootloader answered {p:02x?})");
        Ok(())
    }

    pub fn identify(&mut self) -> Result<&ChipInfo> {
        let (_, p) = self.call(cmd::DETECT, DETECT_PAYLOAD)?;
        ensure!(p.len() == 2, "no answer to the bootloader's detect command");
        let (chip_id, sub_id) = (p[0], p[1]);
        ensure!(chip_id == CH552_ID, "this is a CH5{chip_id:02x}, not the CH552 the Push-4 uses");
        let (_, p) = self.call(cmd::READ_CONFIG, &(CFG_BOOTVER | CFG_UID).to_le_bytes())?;
        ensure!(p.len() >= 2 + 4 + 8, "short config reply from the bootloader: {p:02x?}");
        let v = &p[2..6];
        let mut uid = [0u8; 8];
        // subid 0x11 chips report a 4-byte UID; the rest of the field is junk
        let n = if sub_id == 0x11 { 4 } else { 8 };
        uid[..n].copy_from_slice(&p[6..6 + n]);
        let bootloader = format!("{}.{}{}", v[1], v[2], v[3]);
        self.info = Some(ChipInfo { chip_id, bootloader, uid });
        Ok(self.info.as_ref().unwrap())
    }

    fn info(&self) -> &ChipInfo {
        self.info.as_ref().expect("identify() first")
    }

    /// Send a fresh key base; returns the key data must be XOR-ed with.
    fn new_key(&mut self) -> Result<[u8; 8]> {
        let len = 30 + (self.rng.byte() as usize % 32);
        let base: Vec<u8> = (0..len).map(|_| self.rng.byte()).collect();
        let info = self.info();
        let uid_sum = info.uid.iter().fold(0u8, |a, b| a.wrapping_add(*b));
        let key = derive_key(info.chip_id, uid_sum, &base);
        // The bootloader answers with the sum of the key it derived (seen on bootloader
        // 2.50; ch55xtool ignores it). A sum misses some differences, so this only fails
        // early on the obvious ones: the verify pass after a write is the real check.
        let (_, p) = self.call(cmd::SET_KEY, &base)?;
        let sum = key.iter().fold(0u8, |a, b| a.wrapping_add(*b));
        ensure!(
            p.first() == Some(&sum),
            "the bootloader derived a different transfer key (its checksum {p:02x?}, ours {sum:02x})"
        );
        Ok(key)
    }

    /// Erase the first `bytes` of flash (rounded up to 1 KB pages).
    pub fn erase(&mut self, bytes: usize) -> Result<()> {
        let pages = bytes.div_ceil(1024) as u32;
        self.call_ok(cmd::ERASE, &pages.to_le_bytes(), "erasing flash")
    }

    fn transfer(&mut self, c: u8, image: &[u8], failure: &str, progress: &mut dyn FnMut(usize)) -> Result<()> {
        let key = self.new_key()?;
        let mut rng = Rng(self.rng.0);
        let payloads = data_payloads(image, &key, &mut || rng.byte());
        for (i, p) in payloads.iter().enumerate() {
            let addr = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
            let (_, r) = self.call(c, p)?;
            if r.first() != Some(&0) {
                bail!("{failure} at {addr:#06x}");
            }
            progress(((i + 1) * 56).min(image.len()));
        }
        Ok(())
    }

    pub fn write(&mut self, image: &[u8], progress: &mut dyn FnMut(usize)) -> Result<()> {
        self.transfer(cmd::WRITE, image, "the bootloader refused a write", progress)
    }

    /// Ask the bootloader to compare flash with `image`. Reads nothing back: the
    /// CH552 never lets flash out, it only answers "same" or "different".
    pub fn verify(&mut self, image: &[u8], progress: &mut dyn FnMut(usize)) -> Result<()> {
        self.transfer(cmd::VERIFY, image, "flash differs from the image", progress)
    }

    /// Leave the bootloader and start the application. The chip resets before it can
    /// reply, so a missing answer is the expected outcome.
    pub fn reset(mut self) {
        let _ = self.t.exchange(&request(cmd::END, &[1]));
    }
}

/// Firmware image from a .bin, or an Intel HEX (.ihx/.hex) as SDCC writes it.
pub fn load_image(path: &std::path::Path) -> Result<Vec<u8>> {
    let data = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let image = if ext == "ihx" || ext == "hex" { parse_ihex(std::str::from_utf8(&data)?)? } else { data };
    ensure!(!image.is_empty(), "{} is empty", path.display());
    ensure!(
        image.len() <= CODE_SIZE,
        "firmware is {} bytes; it must end below the config slots at {CODE_SIZE:#06x}",
        image.len()
    );
    Ok(image)
}

pub fn parse_ihex(text: &str) -> Result<Vec<u8>> {
    let mut image = Vec::new();
    for (n, line) in text.lines().map(str::trim).enumerate().filter(|(_, l)| !l.is_empty()) {
        let bad = || format!("line {}: not Intel HEX", n + 1);
        let hex = line.strip_prefix(':').with_context(bad)?;
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|i| hex.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()))
            .collect::<Option<Vec<u8>>>()
            .with_context(bad)?;
        ensure!(bytes.len() >= 5 && bytes.len() == 5 + bytes[0] as usize, "{}", bad());
        ensure!(bytes.iter().fold(0u8, |a, b| a.wrapping_add(*b)) == 0, "line {}: checksum mismatch", n + 1);
        let addr = u16::from_be_bytes([bytes[1], bytes[2]]) as usize;
        match bytes[3] {
            0 => {
                let data = &bytes[4..bytes.len() - 1];
                if image.len() < addr + data.len() {
                    image.resize(addr + data.len(), 0xFF); // gaps read as erased flash, as with makebin
                }
                image[addr..addr + data.len()].copy_from_slice(data);
            }
            1 => break,
            t => bail!("line {}: record type {t:02x} is not supported", n + 1),
        }
    }
    Ok(image)
}

/// The real bootloader over USB.
pub struct Usb {
    out: nusb::Endpoint<nusb::transfer::Bulk, nusb::transfer::Out>,
    inp: nusb::Endpoint<nusb::transfer::Bulk, nusb::transfer::In>,
}

impl Usb {
    /// Wait up to `wait` for the bootloader to appear and open it. macOS lists it
    /// (with vendor 0000) while the "Allow accessory" prompt is pending, so match the
    /// product ID and retry until the open succeeds.
    pub fn wait_and_open(wait: Duration) -> Result<Self> {
        use nusb::MaybeFuture;
        let deadline = std::time::Instant::now() + wait;
        let mut last_err = None;
        loop {
            let found =
                nusb::list_devices().wait()?.find(|d| d.product_id() == PID && matches!(d.vendor_id(), VID | 0));
            if let Some(info) = found {
                match Self::open(&info) {
                    Ok(u) => return Ok(u),
                    Err(e) => {
                        if std::env::var_os("P4_DEBUG").is_some() {
                            eprintln!(
                                "[{:?}] {:04x}:{:04x} open failed: {e:#}",
                                std::time::Instant::now(),
                                info.vendor_id(),
                                info.product_id()
                            );
                        }
                        last_err = Some(e)
                    }
                }
            }
            if std::time::Instant::now() > deadline {
                return Err(match last_err {
                    Some(e) => e.context("the bootloader appeared but couldn't be opened (did macOS allow the accessory?)"),
                    None => anyhow::anyhow!(
                        "the bootloader didn't appear. Unplug the Push-4, hold key 1 while plugging it back in, and run this again"
                    ),
                });
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn open(info: &nusb::DeviceInfo) -> Result<Self> {
        use nusb::MaybeFuture;
        let dev = info.open().wait()?;
        // macOS leaves a device without a driver unconfigured: no interfaces to claim
        // until a configuration is selected (ch55xtool does the same via libusb).
        if dev.active_configuration().is_err() {
            let value = dev.configurations().next().map_or(1, |c| c.configuration_value());
            dev.set_configuration(value).wait().context("selecting the bootloader's USB configuration")?;
        }
        let intf = dev.claim_interface(0).wait()?;
        let out = intf.endpoint::<nusb::transfer::Bulk, nusb::transfer::Out>(EP_OUT)?;
        let inp = intf.endpoint::<nusb::transfer::Bulk, nusb::transfer::In>(EP_IN)?;
        Ok(Usb { out, inp })
    }
}

impl Transport for Usb {
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>> {
        let timeout = Duration::from_secs(5);
        self.out
            .transfer_blocking(request.to_vec().into(), timeout)
            .into_result()
            .context("sending to the bootloader")?;
        let buf = self
            .inp
            .transfer_blocking(nusb::transfer::Buffer::new(PACKET), timeout)
            .into_result()
            .context("reading the bootloader's reply")?;
        Ok(buf.into_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CH552: 14 KB of application flash below the bootloader at 0x3800.
    const FLASH_SIZE: usize = 14 * 1024;

    /// A bootloader that keeps flash in memory and decrypts with its own copy of the
    /// key derivation, so a mismatch between the two shows up as wrong flash contents.
    struct Fake {
        flash: Vec<u8>,
        key: Option<[u8; 8]>,
        uid: [u8; 8],
        log: Vec<u8>,
    }

    impl Fake {
        fn new() -> Self {
            Fake {
                flash: vec![0xFF; FLASH_SIZE],
                key: None,
                uid: [0x5A, 0x11, 0x02, 0xC3, 0xAA, 0xAA, 0xAA, 0xAA],
                log: vec![],
            }
        }
    }

    impl Transport for Fake {
        fn exchange(&mut self, r: &[u8]) -> Result<Vec<u8>> {
            let (c, p) = (r[0], &r[3..]);
            assert_eq!(u16::from_le_bytes([r[1], r[2]]) as usize, p.len());
            assert!(r.len() <= PACKET, "packet too long: {}", r.len());
            self.log.push(c);
            let reply = |payload: &[u8]| {
                let mut v = vec![c, 0];
                v.extend((payload.len() as u16).to_le_bytes());
                v.extend(payload);
                v
            };
            Ok(match c {
                cmd::DETECT => {
                    assert_eq!(p, DETECT_PAYLOAD);
                    reply(&[CH552_ID, 0x11])
                }
                cmd::READ_CONFIG => {
                    let mut v = vec![0x18, 0, 0, 2, 5, 0];
                    v.extend(self.uid);
                    reply(&v)
                }
                cmd::SET_KEY => {
                    let sum = self.uid[..4].iter().fold(0u8, |a, b| a.wrapping_add(*b));
                    let key = derive_key(CH552_ID, sum, p);
                    self.key = Some(key);
                    reply(&[key.iter().fold(0u8, |a, b| a.wrapping_add(*b)), 0])
                }
                cmd::ERASE => {
                    let pages = u32::from_le_bytes(p[..4].try_into().unwrap()) as usize;
                    self.flash[..pages * 1024].fill(0);
                    reply(&[0])
                }
                cmd::WRITE | cmd::VERIFY => {
                    let addr = u32::from_le_bytes(p[..4].try_into().unwrap()) as usize;
                    let key = self.key.unwrap();
                    let data: Vec<u8> = p[5..].iter().enumerate().map(|(i, b)| b ^ key[i & 7]).collect();
                    assert_eq!(data.len() % 8, 0);
                    let region = &mut self.flash[addr..addr + data.len()];
                    if c == cmd::WRITE {
                        region.copy_from_slice(&data);
                        reply(&[0])
                    } else {
                        reply(&[(region != data.as_slice()) as u8])
                    }
                }
                _ => panic!("unexpected command {c:#04x}"),
            })
        }
    }

    fn image(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i * 7 + 3) as u8).collect()
    }

    #[test]
    fn writes_verifies_and_keeps_the_config_slots() {
        let mut fake = Fake::new();
        fake.flash[CODE_SIZE..CODE_SIZE + 4].copy_from_slice(b"P4\x01\x04");
        let img = image(11_817);
        let mut bl = Bootloader::new(fake, Rng(42));
        let info = bl.identify().unwrap();
        assert_eq!((info.chip_id, info.bootloader.as_str()), (CH552_ID, "2.50"));
        assert_eq!(info.uid[4..], [0; 4], "subid 0x11 has a 4-byte UID");
        bl.erase(CODE_SIZE).unwrap();
        bl.write(&img, &mut |_| {}).unwrap();
        bl.verify(&img, &mut |_| {}).unwrap();
        let f = &bl.t.flash;
        assert_eq!(&f[..img.len()], img.as_slice());
        assert_eq!(&f[CODE_SIZE..CODE_SIZE + 4], b"P4\x01\x04", "the saved config survived");
    }

    #[test]
    fn verify_reports_a_difference() {
        let mut bl = Bootloader::new(Fake::new(), Rng(7));
        bl.identify().unwrap();
        bl.write(&image(300), &mut |_| {}).unwrap();
        let mut other = image(300);
        other[200] ^= 1;
        let e = bl.verify(&other, &mut |_| {}).unwrap_err();
        assert!(e.to_string().contains("at 0x00a8"), "{e}");
    }

    #[test]
    fn a_key_the_bootloader_derives_differently_is_caught() {
        let mut fake = Fake::new();
        let mut bl = Bootloader::new(&mut fake, Rng(3));
        bl.identify().unwrap();
        bl.info.as_mut().unwrap().chip_id ^= 1; // the key's last byte would differ
        let e = bl.write(&image(10), &mut |_| {}).unwrap_err();
        assert!(e.to_string().contains("different transfer key"), "{e}");
    }

    #[test]
    fn every_transfer_gets_a_fresh_key() {
        let mut bl = Bootloader::new(Fake::new(), Rng(1));
        bl.identify().unwrap();
        bl.write(&image(10), &mut |_| {}).unwrap();
        bl.verify(&image(10), &mut |_| {}).unwrap();
        assert_eq!(bl.t.log, [cmd::DETECT, cmd::READ_CONFIG, cmd::SET_KEY, cmd::WRITE, cmd::SET_KEY, cmd::VERIFY]);
    }

    #[test]
    fn rejects_other_chips_and_oversized_images() {
        struct Other;
        impl Transport for Other {
            fn exchange(&mut self, r: &[u8]) -> Result<Vec<u8>> {
                Ok(vec![r[0], 0, 2, 0, 0x54, 0x11])
            }
        }
        let e = Bootloader::new(Other, Rng(1)).identify().err().unwrap();
        assert!(e.to_string().contains("CH554"), "{e}");
        let dir = std::env::temp_dir().join(format!("p4-wch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let big = dir.join("big.bin");
        std::fs::write(&big, vec![0u8; CODE_SIZE + 1]).unwrap();
        assert!(load_image(&big).unwrap_err().to_string().contains("below the config slots"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Bytes produced by ch55xtool's own __gen_key_values and __flash_ops_write_verify
    /// for a fixed key base, UID checksum and filler byte (see tools/wch_vectors.py).
    #[test]
    fn matches_ch55xtool_byte_for_byte() {
        let base: Vec<u8> = (0..37u8).map(|i| i.wrapping_mul(29).wrapping_add(11)).collect();
        let key = derive_key(0x52, 0x30, &base);
        assert_eq!(key, include!("../tests/wch_key.txt"));
        let img: Vec<u8> = (0..61u8).collect();
        let payloads = data_payloads(&img, &key, &mut || 0x77);
        let expected: Vec<Vec<u8>> = include!("../tests/wch_payloads.txt");
        assert_eq!(payloads, expected);
    }

    #[test]
    fn parses_sdcc_intel_hex() {
        let ihx = ":03000000020006F5\n:0300060012000CD9\n:00000001FF\n";
        assert_eq!(parse_ihex(ihx).unwrap(), [0x02, 0x00, 0x06, 0xFF, 0xFF, 0xFF, 0x12, 0x00, 0x0C]);
        assert!(parse_ihex(":03000000020006F6\n").unwrap_err().to_string().contains("checksum"));
    }

    /// The .ihx SDCC writes and the .bin makebin packs from it are the same image.
    #[test]
    fn ihx_and_bin_builds_agree() {
        let build = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../firmware/build");
        let (ihx, bin) = (build.join("push4.ihx"), build.join("push4.bin"));
        if !(ihx.exists() && bin.exists()) {
            eprintln!("skipped: no firmware build (run `make -C firmware`)");
            return;
        }
        assert_eq!(load_image(&ihx).unwrap(), std::fs::read(bin).unwrap());
    }
}
