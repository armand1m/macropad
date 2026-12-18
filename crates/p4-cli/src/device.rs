//! Talks to the Push-4 engine firmware over its vendor HID interface.
//! Protocol: crates/p4-blob `proto` (feature reports, no report ID).

use anyhow::{anyhow, bail, Context, Result};
use hidapi::{HidApi, HidDevice};
use p4_blob::proto;
use std::time::{Duration, Instant};

pub const VID: u16 = 0x1209;
pub const PID: u16 = 0x0001;

pub struct Device {
    dev: HidDevice,
    seq: u8,
}

#[derive(Debug)]
pub struct Hello {
    pub proto_version: u8,
    pub blob_version: u8,
    pub fw_version: (u8, u8),
    pub max_blob: u16,
    pub live_len: u16,
    pub source: u8,
    pub saves: u16,
    pub slots: u8,
    pub layers: u8,
    pub active_layer: u8,
    pub uploading: bool,
}

impl Device {
    pub fn open() -> Result<Self> {
        let api = HidApi::new().context("initialising hidapi")?;
        let info = api
            .device_list()
            .find(|d| {
                d.vendor_id() == VID && d.product_id() == PID && d.usage_page() == proto::USAGE_PAGE
            })
            .ok_or_else(|| {
                anyhow!(
                    "no Push-4 running the engine firmware found (looking for {VID:04x}:{PID:04x}, \
                     usage page {:#06x}). Is it plugged in, and did macOS allow the accessory?",
                    proto::USAGE_PAGE
                )
            })?;
        let dev = info.open_device(&api).context("opening the config interface")?;
        Ok(Device { dev, seq: 0 })
    }

    /// Send a command and wait for its response; returns the response data bytes.
    pub fn command(&mut self, cmd: u8, args: &[u8], timeout: Duration) -> Result<Vec<u8>> {
        let (status, data) = self.command_status(cmd, args, timeout)?;
        match status {
            proto::ST_OK => Ok(data),
            proto::ST_BAD_CMD => bail!("device rejected command {cmd:#04x}"),
            proto::ST_RANGE => bail!("command {cmd:#04x}: offset or length out of range"),
            proto::ST_CRC => bail!("the device rejected the config (CRC/header check failed); it went back to the saved one"),
            proto::ST_FLASH => bail!("writing flash failed (read-back mismatch)"),
            s => bail!("unknown status {s:#04x}"),
        }
    }

    /// Send a command; return the device's status byte and response data unjudged.
    pub fn command_status(&mut self, cmd: u8, args: &[u8], timeout: Duration) -> Result<(u8, Vec<u8>)> {
        self.seq = self.seq.wrapping_add(1);
        let mut out = [0u8; proto::REPORT_SIZE + 1]; // [report id 0, payload...]
        out[1] = cmd;
        out[2] = self.seq;
        out[3..3 + args.len()].copy_from_slice(args);
        self.dev.send_feature_report(&out).context("sending command")?;

        let start = Instant::now();
        loop {
            let mut buf = [0u8; proto::REPORT_SIZE + 1];
            let n = self.dev.get_feature_report(&mut buf).context("reading response")?;
            // Some backends return the report without the leading report-id byte.
            let r = if n == proto::REPORT_SIZE { &buf[..n] } else { &buf[1..] };
            if r[0] != proto::ST_BUSY && r[1] == cmd && r[2] == self.seq {
                return Ok((r[0], r[3..].to_vec()));
            }
            if start.elapsed() > timeout {
                bail!("timed out waiting for the device to answer command {cmd:#04x}");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn hello(&mut self) -> Result<Hello> {
        let d = self.command(proto::CMD_HELLO, &[], Duration::from_secs(1))?;
        let u16at = |i: usize| u16::from_le_bytes([d[i], d[i + 1]]);
        Ok(Hello {
            proto_version: d[0],
            blob_version: d[1],
            fw_version: (d[2], d[3]),
            max_blob: u16at(4),
            live_len: u16at(6),
            source: d[8],
            saves: u16at(9),
            slots: d[11],
            layers: d[12],
            active_layer: d[13],
            uploading: d[14] != 0,
        })
    }

    /// Upload a blob into RAM and make it live (not persisted).
    pub fn upload(&mut self, blob: &[u8]) -> Result<()> {
        p4_blob::verify(blob).context("refusing to upload an invalid blob")?;
        let t = Duration::from_secs(1);
        self.command(proto::CMD_BEGIN, &(blob.len() as u16).to_le_bytes(), t)?;
        for (i, chunk) in blob.chunks(proto::CHUNK).enumerate() {
            let off = (i * proto::CHUNK) as u16;
            let mut args = off.to_le_bytes().to_vec();
            args.push(chunk.len() as u8);
            args.extend(chunk);
            self.command(proto::CMD_WRITE, &args, t)?;
        }
        self.command(proto::CMD_COMMIT, &[], t)?;
        Ok(())
    }

    /// Read back `len` bytes of the live blob.
    pub fn read(&mut self, len: usize) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(len);
        let step = proto::REPORT_SIZE - 3;
        while out.len() < len {
            let n = step.min(len - out.len());
            let mut args = (out.len() as u16).to_le_bytes().to_vec();
            args.push(n as u8);
            let d = self.command(proto::CMD_READ, &args, Duration::from_secs(1))?;
            out.extend(&d[..n]);
        }
        Ok(out)
    }

    /// Persist the live config to flash; returns the new save count. On failure the
    /// error explains what the chip reported.
    pub fn save(&mut self) -> Result<u16> {
        let (st, d) = self.command_status(proto::CMD_SAVE, &[], Duration::from_secs(10))?;
        match st {
            proto::ST_OK => Ok(u16::from_le_bytes([d[0], d[1]])),
            proto::ST_FLASH => bail!("{}", explain_save_failure(&d[2..8])),
            proto::ST_BAD_CMD => bail!("can't save while an upload is in progress"),
            s => bail!("save failed with status {s:#04x}"),
        }
    }

    /// Read raw code flash, e.g. the config slots (diagnostics).
    pub fn read_flash(&mut self, addr: u16, len: usize) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(len);
        let step = proto::REPORT_SIZE - 3;
        while out.len() < len {
            let n = step.min(len - out.len());
            let mut args = (addr + out.len() as u16).to_le_bytes().to_vec();
            args.push(n as u8);
            let d = self.command(proto::CMD_READ_FLASH, &args, Duration::from_secs(1))?;
            out.extend(&d[..n]);
        }
        Ok(out)
    }

    pub fn simple(&mut self, cmd: u8) -> Result<()> {
        self.command(cmd, &[], Duration::from_secs(1)).map(|_| ())
    }
}

/// Turn the firmware's save diagnostics [stage, ROM_STATUS, addr lo, addr hi, expected,
/// actual] into a sentence.
pub fn explain_save_failure(diag: &[u8]) -> String {
    let addr = u16::from_le_bytes([diag[2], diag[3]]);
    match diag[0] {
        1 => format!(
            "the chip refused to write flash at {addr:#06x} (ROM_STATUS {:#04x}). \
             Code-flash writes need the CH552 on a 5 V supply.",
            diag[1]
        ),
        2 => format!(
            "flash at {addr:#06x} reads {:#04x} after writing {:#04x} (ROM_STATUS {:#04x}). \
             Inspect the slot with `push4 peek`.",
            diag[5], diag[4], diag[1]
        ),
        s => format!("writing flash failed (diagnostic stage {s})"),
    }
}

#[cfg(test)]
mod tests {
    use super::explain_save_failure;

    #[test]
    fn explains_refused_and_mismatched_writes() {
        assert!(explain_save_failure(&[1, 0x00, 0x04, 0x30, 0x50, 0x34]).contains("refused to write flash at 0x3004"));
        let m = explain_save_failure(&[2, 0x40, 0x05, 0x30, 0x34, 0x50]);
        assert!(m.contains("0x3005 reads 0x50 after writing 0x34"), "{m}");
    }
}
