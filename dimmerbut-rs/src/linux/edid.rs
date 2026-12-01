//! Minimal EDID parsing: just enough to give each display a friendly name.

pub const EDID_LEN: usize = 128;

/// True if `edid` starts with the fixed 8-byte EDID header and its 128-byte block checksums to zero.
pub fn is_valid(edid: &[u8]) -> bool {
    edid.len() >= EDID_LEN && edid[..8] == [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00] && edid[..EDID_LEN].iter().fold(0u8, |a, b| a.wrapping_add(*b)) == 0
}

/// The monitor's product name (descriptor 0xFC), falling back to the three-letter PNP manufacturer id.
pub fn display_name(edid: &[u8]) -> Option<String> {
    if edid.len() < EDID_LEN {
        return None;
    }
    // Four 18-byte descriptors start at offset 54.
    for i in 0..4 {
        let d = &edid[54 + i * 18..54 + (i + 1) * 18];
        if d[0] == 0 && d[1] == 0 && d[2] == 0 && d[3] == 0xFC {
            let text: String = d[5..18].iter().take_while(|&&b| b != 0x0A && b != 0).map(|&b| b as char).collect();
            let text = text.trim().to_string();
            if !text.is_empty() {
                return Some(text);
            }
        }
    }
    let id = u16::from_be_bytes([edid[8], edid[9]]);
    let letter = |v: u16| (b'A' - 1 + (v & 0x1F) as u8) as char;
    let maker: String = [letter(id >> 10), letter(id >> 5), letter(id)].iter().collect();
    if maker.chars().all(|c| c.is_ascii_uppercase()) { Some(format!("{maker} display")) } else { None }
}

/// A short stable tag from the manufacturer/product/serial bytes, used to tell identical monitors apart.
pub fn tag(edid: &[u8]) -> String {
    if edid.len() < 16 {
        return String::new();
    }
    let serial = u32::from_le_bytes([edid[12], edid[13], edid[14], edid[15]]);
    format!("{:02X}{:02X}-{:02X}{:02X}-{serial:08X}", edid[8], edid[9], edid[11], edid[10])
}

#[cfg(test)]
pub fn sample(name: &str) -> Vec<u8> {
    let mut e = vec![0u8; EDID_LEN];
    e[..8].copy_from_slice(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]);
    // manufacturer "DEL": D=4, E=5, L=12
    let id: u16 = (4 << 10) | (5 << 5) | 12;
    e[8..10].copy_from_slice(&id.to_be_bytes());
    e[12..16].copy_from_slice(&0x1234_5678u32.to_le_bytes());
    if !name.is_empty() {
        let d = &mut e[54..72];
        d[3] = 0xFC;
        let bytes = name.as_bytes();
        d[5..5 + bytes.len()].copy_from_slice(bytes);
        d[5 + bytes.len()] = 0x0A;
    }
    let sum = e[..127].iter().fold(0u8, |a, b| a.wrapping_add(*b));
    e[127] = 0u8.wrapping_sub(sum);
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_name_and_validates() {
        let e = sample("DELL U2720Q");
        assert!(is_valid(&e));
        assert_eq!(display_name(&e).as_deref(), Some("DELL U2720Q"));
    }

    #[test]
    fn falls_back_to_manufacturer() {
        let e = sample("");
        assert_eq!(display_name(&e).as_deref(), Some("DEL display"));
    }

    #[test]
    fn rejects_garbage() {
        assert!(!is_valid(&[0u8; 128]));
        let mut e = sample("X");
        e[20] ^= 1;
        assert!(!is_valid(&e));
    }

    #[test]
    fn tag_is_stable() {
        assert_eq!(tag(&sample("A")), tag(&sample("B")));
    }
}
