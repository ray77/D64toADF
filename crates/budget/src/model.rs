//! Bildlast und Speicherplan für eine übersetzte Amiga-Fassung.

use crate::clock::{c64_usable, A500_FRAME};
use crate::m68k::{blit, listing, Cost};

/// Annahme: Zuschlag für Hardwarezugriffe, ausgelagerte Register und Blockübergänge.
pub const TRANSLATION_OVERHEAD: f64 = 1.35;
/// Annahme: drei SID-Stimmen pro Bild auf Paula umsetzen.
pub const SOUND: u32 = 4_000;
/// Annahme: Copperliste und Grundverwaltung pro Bild.
pub const FRAME_BASE: u32 = 1_500;
/// Annahme: ein Raster-Interrupt samt Protokoll der VIC-Zugriffe.
pub const RASTER_IRQ: u32 = 700;
/// Annahme: vier C64-Sprites auf acht Amiga-Hardwaresprites abbilden.
pub const HARDWARE_SPRITES: u32 = 1_000;
/// C64-Sprites, die nebeneinander in die Amiga-Hardwaresprites passen.
pub const SPRITE_PAIRS: u32 = 4;
/// Waagerechtes Scrollen braucht ein zusätzliches Bildwort. Dessen DMA verdrängt Sprite 7.
pub const SPRITE_PAIRS_SCROLLING: u32 = 3;
/// Zwei getrennt scrollende Spielfelder mit je drei Bitplanes statt eines Bildes mit vier.
/// Sechs Bitplanes belegen je 16 Pixel zwei der vier CPU-Speicherfenster zu vier Takten,
/// in 200 Zeilen mit 20 Wörtern und dem Scrollwort.
pub const DUAL_PLAYFIELD: u32 = 200 * 21 * 2 * 4;

const WAIT_FOR_BLITTER: &str = "
warten:   btst   #6,2(a5)
          bne.s  warten             ; fällt durch";

/// Eine 8×8-Zelle per CPU in vier verschachtelte Bitplanes schreiben.
pub fn cell_cpu() -> Cost {
    listing("move.b (a0)+,44(a1)") * 32
}

/// Dieselbe Zelle per Blitter: 32 Zeilen zu einem Wort, Kanäle A, C und D.
pub fn cell_blitter() -> u32 {
    let setup = "
          moveq  #0,d3
          move.b (a2)+,d3           ; Zeichencode
          lsl.w  #6,d3
          lea    (a3,d3.w),a0
          move.l a0,80(a5)
          move.l a1,72(a5)
          move.l a1,84(a5)
          move.w d4,68(a5)          ; linke oder rechte Worthälfte
          move.w d4,114(a5)
          move.w d5,88(a5)          ; Größe, startet den Blit";
    listing(WAIT_FOR_BLITTER).bus_cycles + listing(setup).bus_cycles + blit(32, false, true, true)
}

/// Ein Sprite als Blitterobjekt: Hintergrund zurückholen, dann maskiert zeichnen.
///
/// `wide` und `tall` stehen für die verdoppelte Breite und Höhe des VIC-II.
pub fn blitter_object(wide: bool, tall: bool) -> u32 {
    // 24 oder 48 Pixel plus bis zu 15 Pixel Verschiebung, 21 oder 42 Zeilen, vier Bitplanes.
    let words = if wide { 4 } else { 3 } * if tall { 42 } else { 21 } * 4;
    let restore = "
          move.l (a3)+,84(a5)       ; alte Position im Bild
          move.l (a3)+,80(a5)       ; gleiche Stelle im sauberen Hintergrund
          move.l d7,64(a5)
          move.w d5,88(a5)";
    let position = "
          move.w (a3)+,d0
          move.w (a3)+,d1
          add.w  d1,d1
          move.w (a4,d1.w),d1
          move.w d0,d2
          lsr.w  #4,d2
          add.w  d2,d2
          add.w  d2,d1
          lea    (a6,d1.w),a1
          and.w  #15,d0
          add.w  d0,d0
          add.w  d0,d0
          move.l schieben(pc,d0.w),d6";
    let draw = "
          move.l d6,64(a5)
          move.l a0,80(a5)
          move.l a2,76(a5)
          move.l a1,72(a5)
          move.l a1,84(a5)
          move.w d5,88(a5)";
    let setup = [WAIT_FOR_BLITTER, restore, position, WAIT_FOR_BLITTER, draw];
    setup.iter().map(|part| listing(part).bus_cycles).sum::<u32>()
        + blit(words, false, false, true)
        + blit(words, true, true, true)
}

/// Bildschirm- und Farbspeicher (je 1.000 Bytes) mit dem letzten Bild vergleichen,
/// um Scrolling und geänderte Zellen zu erkennen.
pub fn screen_diff() -> u32 {
    let compare = "
          cmpm.l (a0)+,(a1)+
          bne.s  anders             ; fällt durch";
    listing(compare).bus_cycles * 2 * 1_000 / 4
}

/// Zelle schreiben, wie rustc 1.99.1 (LLVM 23.1.1) es für `-C target-cpu=M68000` erzeugt.
/// Quelltext und Aufruf: `experimente/rust-68000`.
pub struct RustCell {
    pub speed: Cost,
    pub size: Cost,
    /// Handgeschriebene Schleife als Gegenstück zu `size`.
    pub hand_loop: Cost,
}

pub fn rust_cell() -> RustCell {
    RustCell {
        speed: listing("move.b (a0),(a1)")
            + listing("move.b 1(a0),44(a1)") * 2
            + listing("moveq #123,d0\n not.b d0\n move.b 3(a0),0(a1,d0.l)") * 3
            + listing("move.l #264,d0\n move.b 6(a0),0(a1,d0.l)") * 26,
        size: listing(
            "
schleife: move.b (a0),(a1)
          move.l a1,d1
          add.l  #44,d1
          move.l a0,d2
          add.l  #1,d2
          add.w  #1,d0
          move.l d2,a0
          move.l d1,a1
          bcc.s  schleife",
        ) * 32,
        hand_loop: listing(
            "
schleife: move.b (a0)+,(a1)
          lea    44(a1),a1
          dbra   d0,schleife",
        ) * 32,
    }
}

/// Spielklasse mit der Last in ihrer anspruchsvollsten Szene.
pub struct Scenario {
    pub class: &'static str,
    pub description: &'static str,
    /// Anteil der verfügbaren 6510-Zeit, die das Spiel wirklich nutzt.
    pub cpu_load: f64,
    /// Wie oft alle acht Sprites untereinander wiederverwendet werden.
    pub sprite_rows: u32,
    /// Neu zu zeichnende Zellen pro Bild.
    pub cells: u32,
    /// Sprites, für die keine Hardwaresprites übrig sind.
    pub blitter_objects: u32,
    pub scrolls: bool,
    pub raster_irqs: u32,
}

pub const SCENARIOS: &[Scenario] = &[
    Scenario {
        class: "A",
        description: "Feste Bildschirme, bis 8 Sprites",
        cpu_load: 0.50,
        sprite_rows: 1,
        cells: 30,
        blitter_objects: 4,
        scrolls: false,
        raster_irqs: 1,
    },
    Scenario {
        class: "B",
        description: "Scrolling, bis 8 Sprites",
        cpu_load: 0.75,
        sprite_rows: 1,
        cells: 70,
        blitter_objects: 5,
        scrolls: true,
        raster_irqs: 3,
    },
    Scenario {
        class: "C",
        description: "Scrolling mit Sprite-Multiplexer",
        cpu_load: 0.90,
        sprite_rows: 3,
        cells: 120,
        blitter_objects: 16,
        scrolls: true,
        raster_irqs: 6,
    },
    Scenario {
        class: "D",
        description: "Animierter Vollbild-Zeichensatz, Parallaxe",
        cpu_load: 0.90,
        sprite_rows: 1,
        cells: 400,
        blitter_objects: 5,
        scrolls: true,
        raster_irqs: 4,
    },
];

/// Bildlast in Takten, getrennt nach Spielcode und Amiga-Diensten.
pub struct Load {
    pub game_code: f64,
    pub graphics: u32,
    pub sound: u32,
    pub management: u32,
}

impl Load {
    /// Anteil eines A500-Bildes in Prozent. Über 100 läuft das Spiel zu langsam.
    pub fn percent(&self) -> f64 {
        let services = f64::from(self.graphics + self.sound + self.management);
        (self.game_code + services) / f64::from(A500_FRAME) * 100.0
    }
}

impl Scenario {
    /// Bildlast, wenn ein 6510-Takt im Mittel `factor` 68000-Takte kostet.
    pub fn load(&self, factor: f64) -> Load {
        let used = f64::from(c64_usable(self.sprite_rows)) * self.cpu_load;
        Load {
            game_code: used * factor,
            graphics: self.cells * cell_blitter()
                + self.blitter_objects * blitter_object(false, false)
                + self.sprite_rows * HARDWARE_SPRITES
                + u32::from(self.scrolls) * screen_diff(),
            sound: SOUND,
            management: FRAME_BASE + self.raster_irqs * RASTER_IRQ,
        }
    }
}

pub const CHIP_RAM: u32 = 512 * 1024;

/// Speicherplan für ein Spiel mit 24 KiB 6510-Code und 128 Sprite-Bildern.
pub fn memory_plan() -> Vec<(&'static str, u32)> {
    const KIB: u32 = 1024;
    // 320 Pixel plus 32 Pixel Rand, 200 Zeilen plus 8 Zeilen Rand, vier Bitplanes.
    const BITMAP: u32 = 44 * 208 * 4;
    // Hardwaresprite-Paar plus Blitterobjekt mit Maske je Bitplane.
    const SPRITE_IMAGE: u32 = 2 * 92 + 2 * (21 * 4 * 4);
    vec![
        ("Vektoren und Systembereich", KIB),
        ("C64-Speicherabbild", 64 * KIB),
        ("Übersetzter Spielcode (24 KiB × 3)", 72 * KIB),
        ("Laufzeit für Grafik, Ton und Laden", 28 * KIB),
        ("Zwei Bildspeicher und sauberer Hintergrund", 3 * BITMAP),
        ("Zwei Zeichensätze, blitterfertig", 2 * 256 * 64),
        ("128 Sprite-Bilder in beiden Formaten", 128 * SPRITE_IMAGE),
        ("Copper- und Spritelisten", 8 * KIB),
        ("Paula-Wellenformen", 12 * KIB),
        ("Spurpuffer für das Laufwerk", 13 * KIB),
        ("Stapel und Tabellen", 8 * KIB),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_plan_fits_into_chip_ram() {
        let used: u32 = memory_plan().iter().map(|(_, bytes)| bytes).sum();
        assert!(used < CHIP_RAM, "{used} Bytes");
    }

    #[test]
    fn load_grows_with_translation_factor() {
        for scenario in SCENARIOS {
            assert!(scenario.load(3.0).percent() < scenario.load(6.0).percent());
        }
    }
}
