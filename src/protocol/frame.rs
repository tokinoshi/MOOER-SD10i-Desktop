// The SD10i's frames over Bluetooth: AA 55, the payload's length (u16, little-endian), the payload, and a
// CRC-16/GSM of the length and payload (high byte first). A frame from the amp can come in several notifications.

/// Commands this app never sends: factory reset, renaming the Bluetooth device, entering the firmware updater.
pub const FORBIDDEN: [u8; 3] = [0xb2, 0xb3, 0xc4];

/// The amp's frames are a few hundred bytes at most; a larger length means a start was not one.
const MAX_PAYLOAD: usize = 1024;

/// CRC-16/GSM: polynomial 0x1021, starting at 0, not reflected, the result inverted.
pub fn crc16(bytes: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &byte in bytes {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc ^ 0xffff
}

/// A payload in a frame, ready to write. Refuses an empty payload and the forbidden commands.
pub fn frame(payload: &[u8]) -> Option<Vec<u8>> {
    let (&command, _) = payload.split_first()?;
    if FORBIDDEN.contains(&command) || payload.len() > MAX_PAYLOAD {
        return None;
    }
    let length = payload.len() as u16;
    let mut out = Vec::with_capacity(payload.len() + 6);
    out.extend_from_slice(&[0xaa, 0x55]);
    out.extend_from_slice(&length.to_le_bytes());
    out.extend_from_slice(payload);
    let crc = crc16(&out[2..]);
    out.extend_from_slice(&crc.to_be_bytes());
    Some(out)
}

/// Puts the frames from the amp back together from its notifications; frames that fail the check are dropped.
#[derive(Default)]
pub struct Deframer {
    buffer: Vec<u8>,
}

impl Deframer {
    /// Adds what a notification brought; returns the payloads of the frames now complete.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        self.buffer.extend_from_slice(bytes);
        let mut payloads = Vec::new();
        let mut at = 0;
        loop {
            while at + 1 < self.buffer.len() && !(self.buffer[at] == 0xaa && self.buffer[at + 1] == 0x55) {
                at += 1;
            }
            let data = &self.buffer[at..];
            if data.len() < 6 {
                break;
            }
            let length = usize::from(u16::from_le_bytes([data[2], data[3]]));
            if length > MAX_PAYLOAD {
                at += 1;
                continue;
            }
            if data.len() < length + 6 {
                break;
            }
            let crc = u16::from_be_bytes([data[4 + length], data[5 + length]]);
            if crc == crc16(&data[2..4 + length]) {
                payloads.push(data[4..4 + length].to_vec());
                at += 6 + length;
            } else {
                // Not a frame after all: look for the next start.
                at += 1;
            }
        }
        self.buffer.drain(..at);
        payloads
    }
}
