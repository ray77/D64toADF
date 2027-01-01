//! Takt und Bildfrequenz beider Rechner (PAL).

/// Farbträgerquarz 17,734475 MHz geteilt durch 18.
pub const C64_HZ: f64 = 17_734_475.0 / 18.0;
/// 63 Takte je Zeile, 312 Zeilen.
pub const C64_FRAME: u32 = 63 * 312;

/// Hauptquarz 28,37516 MHz geteilt durch 4.
pub const A500_HZ: f64 = 28_375_160.0 / 4.0;
/// 227 Speicherfenster je Zeile, jedes zwei CPU-Takte lang.
pub const A500_LINE: u32 = 227 * 2;
/// Bild mit 312 Zeilen. Das kommt der Bildfrequenz des C64 am nächsten.
pub const A500_FRAME: u32 = A500_LINE * 312;

pub fn c64_fps() -> f64 {
    C64_HZ / f64::from(C64_FRAME)
}

/// Bildfrequenz des A500 bei 312 oder 313 Zeilen (Bit LOF in VPOSW).
pub fn a500_fps(lines: u32) -> f64 {
    A500_HZ / f64::from(A500_LINE * lines)
}

/// Takte, die dem 6510 pro Bild bleiben, nachdem der VIC-II seinen Anteil genommen hat.
///
/// `sprite_rows` zählt, wie oft alle acht Sprites untereinander dargestellt werden.
pub fn c64_usable(sprite_rows: u32) -> u32 {
    const BADLINES: u32 = 25 * 40;
    const SPRITE_ROW: u32 = 21 * (3 + 8 * 2);
    C64_FRAME - BADLINES - sprite_rows * SPRITE_ROW
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_match_the_hardware_documentation() {
        assert_eq!(C64_FRAME, 19_656);
        assert_eq!(A500_FRAME, 141_648);
        assert!((C64_HZ - 985_248.6).abs() < 0.1);
        assert!((A500_HZ - 7_093_790.0).abs() < 0.1);
    }

    #[test]
    fn short_amiga_frames_come_closest_to_the_c64() {
        assert!((c64_fps() - 50.1245).abs() < 0.001);
        assert!((a500_fps(312) - 50.0804).abs() < 0.001);
        assert!((a500_fps(313) - 49.9204).abs() < 0.001);
    }
}
