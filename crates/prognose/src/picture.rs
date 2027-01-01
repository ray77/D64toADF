//! Speichert ein C64-Bild als BMP.

use std::fs;
use std::io;
use std::path::Path;

use c64::vic::{HEIGHT, WIDTH};

/// Palette nach Messungen an PAL-Geräten (Philip „Pepto“ Timmermann).
const PALETTE: [[u8; 3]; 16] = [
    [0x00, 0x00, 0x00],
    [0xFF, 0xFF, 0xFF],
    [0x68, 0x37, 0x2B],
    [0x70, 0xA4, 0xB2],
    [0x6F, 0x3D, 0x86],
    [0x58, 0x8D, 0x43],
    [0x35, 0x28, 0x79],
    [0xB8, 0xC7, 0x6F],
    [0x6F, 0x4F, 0x25],
    [0x43, 0x39, 0x00],
    [0x9A, 0x67, 0x59],
    [0x44, 0x44, 0x44],
    [0x6C, 0x6C, 0x6C],
    [0x9A, 0xD2, 0x84],
    [0x6C, 0x5E, 0xB5],
    [0x95, 0x95, 0x95],
];

pub fn save(path: &Path, frame: &[u8; WIDTH * HEIGHT]) -> io::Result<()> {
    const HEADER: u32 = 54;
    let size = (WIDTH * HEIGHT * 3) as u32;
    let mut bytes = Vec::with_capacity((HEADER + size) as usize);
    bytes.extend_from_slice(b"BM");
    for value in [HEADER + size, 0, HEADER, 40, WIDTH as u32, HEIGHT as u32] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[1, 0, 24, 0]);
    for value in [0, size, 2835, 2835, 0, 0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    // BMP speichert von unten nach oben und in der Reihenfolge Blau, Grün, Rot.
    for row in frame.as_chunks::<WIDTH>().0.iter().rev() {
        for &color in row {
            let [red, green, blue] = PALETTE[usize::from(color & 0x0F)];
            bytes.extend_from_slice(&[blue, green, red]);
        }
    }
    fs::write(path, bytes)
}
