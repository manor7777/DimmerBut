//! DDC/CI over the Linux i2c-dev interface (`/dev/i2c-N`), talking straight to the monitor at address 0x37.
//! This is the same protocol `ddcutil` speaks; implementing it here keeps the app dependency-free.
//!
//! The bytes on the wire are small and well specified (VESA DDC/CI + MCCS), so the packet building and
//! parsing is separated from the I/O and unit tested.

use super::edid;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::Duration;

const I2C_SLAVE_FORCE: libc::c_ulong = 0x0706;
const DDC_ADDR: libc::c_ulong = 0x37;
const EDID_ADDR: libc::c_ulong = 0x50;

pub const VCP_BRIGHTNESS: u8 = 0x10;
pub const VCP_POWER_MODE: u8 = 0xD6;

/// DDC/CI mandates a pause of at least 40 ms between a request and reading its reply.
const REPLY_DELAY: Duration = Duration::from_millis(50);
/// ...and between consecutive commands.
const COMMAND_DELAY: Duration = Duration::from_millis(50);
const RETRIES: usize = 3;

// ---------------------------------------------------------------------------------------------------
// Packets
// ---------------------------------------------------------------------------------------------------

/// "Get VCP feature" request: source 0x51, length, opcode 0x01, feature code, checksum (seeded with 0x6E).
pub fn get_request(code: u8) -> [u8; 5] {
    let mut p = [0x51, 0x82, 0x01, code, 0];
    p[4] = checksum(0x6E, &p[..4]);
    p
}

/// "Set VCP feature" request.
pub fn set_request(code: u8, value: u16) -> [u8; 7] {
    let mut p = [0x51, 0x84, 0x03, code, (value >> 8) as u8, value as u8, 0];
    p[6] = checksum(0x6E, &p[..6]);
    p
}

fn checksum(seed: u8, bytes: &[u8]) -> u8 {
    bytes.iter().fold(seed, |a, b| a ^ b)
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct VcpValue {
    pub current: u16,
    pub max: u16,
}

/// Parses a "Get VCP feature reply" (11 bytes: 0x6E, len, 0x02, result, code, type, max, cur, checksum).
pub fn parse_reply(buf: &[u8], code: u8) -> Result<VcpValue, String> {
    if buf.len() < 11 {
        return Err("short reply".into());
    }
    if buf[0] != 0x6E {
        return Err(format!("unexpected source address {:#04x}", buf[0]));
    }
    let len = (buf[1] & 0x7F) as usize;
    if len != 8 || buf[2] != 0x02 {
        return Err("not a VCP feature reply".into());
    }
    if checksum(0x50, &buf[..10]) != buf[10] {
        return Err("bad checksum".into());
    }
    if buf[3] != 0 {
        return Err(format!("monitor reports result code {}", buf[3]));
    }
    if buf[4] != code {
        return Err(format!("reply is for feature {:#04x}", buf[4]));
    }
    Ok(VcpValue { max: u16::from_be_bytes([buf[6], buf[7]]), current: u16::from_be_bytes([buf[8], buf[9]]) })
}

// ---------------------------------------------------------------------------------------------------
// Bus access
// ---------------------------------------------------------------------------------------------------

pub struct Bus {
    file: File,
}

impl Bus {
    pub fn open(path: &Path) -> std::io::Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        Ok(Self { file })
    }

    fn set_addr(&self, addr: libc::c_ulong) -> std::io::Result<()> {
        // SAFETY: plain ioctl on an fd we own; I2C_SLAVE_FORCE takes the address by value.
        let r = unsafe { libc::ioctl(self.file.as_raw_fd(), I2C_SLAVE_FORCE as _, addr) };
        if r < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
    }

    /// Reads the first EDID block over DDC (address 0x50). `None` if nothing answers there.
    pub fn read_edid(&mut self) -> Option<Vec<u8>> {
        self.set_addr(EDID_ADDR).ok()?;
        self.file.write_all(&[0]).ok()?;
        let mut buf = vec![0u8; edid::EDID_LEN];
        self.file.read_exact(&mut buf).ok()?;
        edid::is_valid(&buf).then_some(buf)
    }

    fn get_once(&mut self, code: u8) -> Result<VcpValue, String> {
        self.set_addr(DDC_ADDR).map_err(|e| e.to_string())?;
        self.file.write_all(&get_request(code)).map_err(|e| e.to_string())?;
        std::thread::sleep(REPLY_DELAY);
        let mut buf = [0u8; 12];
        let n = self.file.read(&mut buf).map_err(|e| e.to_string())?;
        parse_reply(&buf[..n], code)
    }

    fn set_once(&mut self, code: u8, value: u16) -> Result<(), String> {
        self.set_addr(DDC_ADDR).map_err(|e| e.to_string())?;
        self.file.write_all(&set_request(code, value)).map_err(|e| e.to_string())?;
        std::thread::sleep(COMMAND_DELAY);
        Ok(())
    }

    /// Reads a VCP feature, retrying: DDC/CI is flaky, especially right after a mode change.
    pub fn get_vcp(&mut self, code: u8) -> Result<VcpValue, String> {
        let mut last = String::new();
        for _ in 0..RETRIES {
            match self.get_once(code) {
                Ok(v) => return Ok(v),
                Err(e) => last = e,
            }
            std::thread::sleep(COMMAND_DELAY);
        }
        Err(last)
    }

    pub fn set_vcp(&mut self, code: u8, value: u16) -> Result<(), String> {
        let mut last = String::new();
        for _ in 0..RETRIES {
            match self.set_once(code, value) {
                Ok(()) => return Ok(()),
                Err(e) => last = e,
            }
            std::thread::sleep(COMMAND_DELAY);
        }
        Err(last)
    }
}

/// True for i2c adapters that are not display buses. Probing those could poke at SMBus devices (RAM SPD
/// EEPROMs, sensors), so they are skipped outright, as ddcutil does.
pub fn is_non_display_adapter(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["smbus", "i801", "piix4", "nvidia gpu i2c", "synopsys designware", "amdgpu smu", "i2c-hid"].iter().any(|s| n.contains(s))
}

/// `/dev/i2c-N` nodes worth probing, sorted by bus number.
pub fn candidate_buses() -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir("/sys/class/i2c-dev") else { return Vec::new() };
    let mut found: Vec<(u32, PathBuf)> = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(n) = name.strip_prefix("i2c-").and_then(|n| n.parse::<u32>().ok()) else { continue };
        let adapter = std::fs::read_to_string(e.path().join("name")).unwrap_or_default();
        if is_non_display_adapter(adapter.trim()) {
            continue;
        }
        found.push((n, PathBuf::from(format!("/dev/i2c-{n}"))));
    }
    found.sort();
    found.into_iter().map(|(_, p)| p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_request_matches_spec_example() {
        // Get brightness: 51 82 01 10 and checksum 6E^51^82^01^10 = AC
        assert_eq!(get_request(0x10), [0x51, 0x82, 0x01, 0x10, 0xAC]);
    }

    #[test]
    fn set_request_matches_spec_example() {
        // Set brightness to 50 (0x32): 51 84 03 10 00 32 + checksum
        let p = set_request(0x10, 50);
        assert_eq!(&p[..6], &[0x51, 0x84, 0x03, 0x10, 0x00, 0x32]);
        assert_eq!(p[6], 0x6E ^ 0x51 ^ 0x84 ^ 0x03 ^ 0x10 ^ 0x32);
    }

    fn reply(code: u8, max: u16, cur: u16, result: u8) -> Vec<u8> {
        let mut r = vec![0x6E, 0x88, 0x02, result, code, 0x00, (max >> 8) as u8, max as u8, (cur >> 8) as u8, cur as u8, 0];
        r[10] = checksum(0x50, &r[..10]);
        r
    }

    #[test]
    fn parses_reply() {
        assert_eq!(parse_reply(&reply(0x10, 100, 37, 0), 0x10), Ok(VcpValue { current: 37, max: 100 }));
    }

    #[test]
    fn rejects_bad_replies() {
        let mut bad = reply(0x10, 100, 37, 0);
        bad[10] ^= 0xFF;
        assert!(parse_reply(&bad, 0x10).is_err());
        assert!(parse_reply(&reply(0x10, 100, 37, 1), 0x10).is_err());
        assert!(parse_reply(&reply(0x12, 100, 37, 0), 0x10).is_err());
        assert!(parse_reply(&[0x6E, 0x88], 0x10).is_err());
    }

    #[test]
    fn skips_smbus_adapters() {
        assert!(is_non_display_adapter("SMBus I801 adapter at f040"));
        assert!(!is_non_display_adapter("NVIDIA i2c adapter 1 at 1:00.0"));
        assert!(!is_non_display_adapter("AMDGPU DM i2c hw bus 0"));
    }
}
