//! VIC-II (6569, PAL): Busbelegung taktgenau, Bildaufbau zeilenweise.

/// Breite und Höhe des erzeugten Bildes einschließlich Rand.
pub const WIDTH: usize = 384;
pub const HEIGHT: usize = 272;

const CYCLES_PER_LINE: u8 = 63;
const LINES: u16 = 312;
/// Erste Rasterzeile im Bild.
const FIRST_LINE: u16 = 15;
/// Linke Kante des 320 Pixel breiten Fensters im Bild.
const WINDOW: usize = 32;
/// Sprite-X 24 entspricht der linken Fensterkante.
const SPRITE_OFFSET: usize = 8;

const IRQ_RASTER: u8 = 0x01;
const IRQ_BACKGROUND: u8 = 0x02;
const IRQ_SPRITES: u8 = 0x04;

/// Speicher aus Sicht des VIC-II.
pub struct Memory<'a> {
    pub ram: &'a [u8; 0x10000],
    pub color: &'a [u8; 0x400],
    pub chargen: &'a [u8; 0x1000],
    /// Startadresse der gewählten 16-KiB-Bank.
    pub bank: u16,
}

impl Memory<'_> {
    fn read(&self, address: u16) -> u8 {
        let address = address & 0x3FFF;
        if address & 0x7000 == 0x1000 && self.bank & 0x4000 == 0 {
            self.chargen[usize::from(address & 0x0FFF)]
        } else {
            self.ram[usize::from(self.bank | address)]
        }
    }
}

/// Ein Sprite, so wie es an einer Stelle des Bildes erscheint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpriteShape {
    pub number: u8,
    pub x: u16,
    pub y: u8,
    pub multicolor: bool,
    pub wide: bool,
    pub tall: bool,
}

/// Inhalt einer 8×8-Zelle, wie er auf dem Bildschirm erschien.
///
/// Die gemeinsamen Hintergrundfarben fehlen absichtlich: Der Amiga ändert sie in der Palette.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// Zeichen, Farbe und Grafikmodus.
    pub source: u32,
    /// Fingerabdruck der acht Musterzeilen.
    pub pattern: u64,
}

impl Cell {
    pub fn is_bitmap(&self) -> bool {
        self.source >> 16 & 1 != 0
    }
}

pub type Cells = [[Cell; 40]; 25];

pub const BLANK: Cells = [[Cell { source: 0, pattern: 0 }; 40]; 25];

/// Was ein Bild gezeigt hat. Grundlage für die Lastprognose.
#[derive(Clone, Debug)]
pub struct FrameLog {
    pub cells: Cells,
    pub sprites: Vec<SpriteShape>,
    pub raster_irqs: u32,
    /// Badlines mitten in der Zeile, die das Bild verschieben (VSP) oder aus einem anderen
    /// Bildspeicher lesen (FLI). Der Bildaufbau hier folgt ihnen nicht.
    pub late_badlines: u32,
    /// Ein Teil des Bildes hatte 38 Spalten. Spiele nutzen das zum waagerechten Scrollen.
    pub narrow: bool,
}

impl Default for FrameLog {
    fn default() -> FrameLog {
        FrameLog {
            cells: BLANK,
            sprites: Vec::new(),
            raster_irqs: 0,
            late_badlines: 0,
            narrow: false,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Sprite {
    /// Der VIC-II holt für dieses Sprite noch Daten.
    dma: bool,
    row: u8,
    /// Bei doppelter Höhe: Die aktuelle Zeile wurde schon einmal gezeigt.
    repeated: bool,
    /// 24 Bit für die nächste Rasterzeile.
    data: Option<u32>,
}

#[derive(Clone)]
pub struct Vic {
    registers: [u8; 0x40],
    line: u16,
    cycle: u8,
    irq_flags: u8,
    /// DEN war in Rasterzeile $30 gesetzt.
    display_enabled: bool,
    display: bool,
    badline: bool,
    row_counter: u8,
    video_base: u16,
    /// Bildspeicher, aus dem `matrix` stammt.
    matrix_source: u16,
    matrix: [u8; 40],
    colors: [u8; 40],
    sprites: [Sprite; 8],
    /// Sprites, die in dieser Zeile den Bus belegen.
    sprite_bus: u8,
    border: bool,
    bus_taken: bool,
    frame: Box<[u8; WIDTH * HEIGHT]>,
    log: FrameLog,
    finished: Option<FrameLog>,
}

impl Default for Vic {
    fn default() -> Vic {
        Vic {
            registers: [0; 0x40],
            line: 0,
            cycle: 1,
            irq_flags: 0,
            display_enabled: false,
            display: false,
            badline: false,
            row_counter: 0,
            video_base: 0,
            matrix_source: 0,
            matrix: [0; 40],
            colors: [0; 40],
            sprites: [Sprite::default(); 8],
            sprite_bus: 0,
            border: true,
            bus_taken: false,
            frame: Box::new([0; WIDTH * HEIGHT]),
            log: FrameLog::default(),
            finished: None,
        }
    }
}

impl Vic {
    pub fn line(&self) -> u16 {
        self.line
    }

    /// Der VIC-II hält den Bus. Lesezugriffe der CPU müssen warten.
    pub fn bus_taken(&self) -> bool {
        self.bus_taken
    }

    pub fn irq(&self) -> bool {
        self.irq_flags & self.registers[0x1A] & 0x0F != 0
    }

    /// Bild als Farbnummern 0 bis 15.
    pub fn frame(&self) -> &[u8; WIDTH * HEIGHT] {
        &self.frame
    }

    /// Liefert das Protokoll, sobald ein Bild vollständig ist.
    pub fn take_finished(&mut self) -> Option<FrameLog> {
        self.finished.take()
    }

    pub fn read(&mut self, register: u16) -> u8 {
        let register = usize::from(register & 0x3F);
        let value = self.registers[register];
        match register {
            0x11 => value & 0x7F | ((self.line >> 1) as u8 & 0x80),
            0x12 => self.line as u8,
            0x16 => value | 0xC0,
            0x18 => value | 0x01,
            0x19 => self.irq_flags | 0x70 | u8::from(self.irq()) << 7,
            0x1A => value | 0xF0,
            // Kollisionsregister löschen sich beim Lesen.
            0x1E | 0x1F => std::mem::take(&mut self.registers[register]),
            0x20..=0x2E => value | 0xF0,
            0x2F..=0x3F => 0xFF,
            _ => value,
        }
    }

    pub fn write(&mut self, register: u16, value: u8) {
        let register = usize::from(register & 0x3F);
        match register {
            0x11 | 0x12 => {
                let before = self.compare_line();
                self.registers[register] = value;
                if self.compare_line() != before && self.compare_line() == self.line {
                    self.raise(IRQ_RASTER);
                }
            }
            0x19 => self.irq_flags &= !value,
            0x1E | 0x1F => {}
            _ => self.registers[register] = value,
        }
    }

    pub fn tick(&mut self, memory: &Memory) {
        if self.cycle == CYCLES_PER_LINE {
            self.cycle = 1;
            self.next_line();
        } else {
            self.cycle += 1;
        }
        if self.line == 0x30 && self.registers[0x11] & 0x10 != 0 {
            self.display_enabled = true;
        }
        let badline = self.display_enabled
            && (0x30..=0xF7).contains(&self.line)
            && self.line as u8 & 7 == self.registers[0x11] & 7;
        match self.cycle {
            // In Zeile 0 meldet der Rastervergleich einen Takt später.
            1 if self.line != 0 && self.line == self.compare_line() => self.raise(IRQ_RASTER),
            2 if self.line == 0 && self.compare_line() == 0 => self.raise(IRQ_RASTER),
            14 if badline => self.row_counter = 0,
            15 if badline => self.fetch_matrix(memory),
            16 => self.update_border(),
            17..=53 if badline && !self.badline => {
                let disturbs = !self.display || self.matrix_base() != self.matrix_source;
                self.log.late_badlines += u32::from(disturbs);
            }
            55 => self.start_sprites(),
            57 => self.draw_line(memory),
            58 => {
                self.advance_row(badline);
                self.fetch_sprites(memory);
            }
            _ => {}
        }
        self.badline = badline;
        self.bus_taken = badline && (12..=54).contains(&self.cycle)
            || self.sprite_bus & sprite_windows(self.cycle) != 0;
    }

    fn next_line(&mut self) {
        self.line += 1;
        if self.line == LINES {
            self.line = 0;
            self.display_enabled = false;
            self.video_base = 0;
            self.finished = Some(std::mem::take(&mut self.log));
        }
    }

    fn compare_line(&self) -> u16 {
        u16::from(self.registers[0x12]) | u16::from(self.registers[0x11] & 0x80) << 1
    }

    fn raise(&mut self, source: u8) {
        if source == IRQ_RASTER && self.registers[0x1A] & IRQ_RASTER != 0 {
            self.log.raster_irqs += 1;
        }
        self.irq_flags |= source;
    }

    fn update_border(&mut self) {
        let control = self.registers[0x11];
        let (top, bottom) = if control & 0x08 != 0 { (51, 251) } else { (55, 247) };
        if self.line == bottom {
            self.border = true;
        } else if self.line == top && control & 0x10 != 0 {
            self.border = false;
        }
    }

    fn matrix_base(&self) -> u16 {
        u16::from(self.registers[0x18] & 0xF0) << 6
    }

    fn fetch_matrix(&mut self, memory: &Memory) {
        self.display = true;
        self.matrix_source = self.matrix_base();
        for column in 0..40 {
            let position = (self.video_base + column) & 0x3FF;
            self.matrix[usize::from(column)] = memory.read(self.matrix_source | position);
            self.colors[usize::from(column)] = memory.color[usize::from(position)] & 0x0F;
        }
    }

    fn advance_row(&mut self, badline: bool) {
        if self.row_counter == 7 {
            if self.display {
                self.video_base = (self.video_base + 40) & 0x3FF;
            }
            self.display = badline;
        }
        if self.display {
            self.row_counter = (self.row_counter + 1) & 7;
        }
    }

    fn start_sprites(&mut self) {
        for number in 0..8u8 {
            let bit = 1 << number;
            let index = usize::from(number);
            let y = self.registers[index * 2 + 1];
            let enabled = self.registers[0x15] & bit != 0;
            if enabled && y == self.line as u8 && !self.sprites[index].dma {
                self.sprites[index] = Sprite { dma: true, ..self.sprites[index] };
                self.sprites[index].row = 0;
                self.sprites[index].repeated = false;
                self.log.sprites.push(SpriteShape {
                    number,
                    x: self.sprite_x(number),
                    y,
                    multicolor: self.registers[0x1C] & bit != 0,
                    wide: self.registers[0x1D] & bit != 0,
                    tall: self.registers[0x17] & bit != 0,
                });
            }
        }
        self.sprite_bus = (0..8).filter(|&n| self.sprites[n].dma).fold(0, |bus, n| bus | 1 << n);
    }

    fn sprite_x(&self, number: u8) -> u16 {
        let high = self.registers[0x10] >> number & 1;
        u16::from(self.registers[usize::from(number) * 2]) | u16::from(high) << 8
    }

    fn fetch_sprites(&mut self, memory: &Memory) {
        let pointers = self.matrix_base() | 0x3F8;
        for number in 0..8 {
            let sprite = &mut self.sprites[number];
            sprite.data = None;
            if !sprite.dma {
                continue;
            }
            let image = u16::from(memory.read(pointers | number as u16)) << 6;
            let start = image + u16::from(sprite.row) * 3;
            sprite.data =
                Some((0..3).fold(0, |bits, byte| bits << 8 | u32::from(memory.read(start + byte))));
            let tall = self.registers[0x17] >> number & 1 != 0;
            if tall && !sprite.repeated {
                sprite.repeated = true;
            } else {
                sprite.repeated = false;
                sprite.row += 1;
                sprite.dma = sprite.row < 21;
            }
        }
    }

    fn draw_line(&mut self, memory: &Memory) {
        let mut colors = [self.registers[0x21] & 0x0F; WIDTH];
        let mut foreground = [false; WIDTH];
        self.draw_graphics(memory, &mut colors, &mut foreground);
        self.draw_sprites(&mut colors, &foreground);

        let Some(row) = self.line.checked_sub(FIRST_LINE).map(usize::from) else {
            return;
        };
        if row >= HEIGHT {
            return;
        }
        let wide = self.registers[0x16] & 0x08 != 0;
        let (left, right) = if wide { (0, 320) } else { (7, 311) };
        self.log.narrow |= !wide && !self.border;
        let window = WINDOW + left..WINDOW + right;
        let border = self.registers[0x20] & 0x0F;
        for (x, color) in colors.iter_mut().enumerate() {
            if self.border || !window.contains(&x) {
                *color = border;
            }
        }
        self.frame[row * WIDTH..(row + 1) * WIDTH].copy_from_slice(&colors);
    }

    fn draw_graphics(
        &mut self,
        memory: &Memory,
        colors: &mut [u8; WIDTH],
        foreground: &mut [bool; WIDTH],
    ) {
        if !self.display {
            return;
        }
        let extended = self.registers[0x11] & 0x40 != 0;
        let bitmap = self.registers[0x11] & 0x20 != 0;
        let multicolor = self.registers[0x16] & 0x10 != 0;
        let shift = usize::from(self.registers[0x16] & 7);
        let background = |n: usize| self.registers[0x21 + n] & 0x0F;
        let row = usize::from(self.video_base / 40);

        for column in 0..40 {
            let code = self.matrix[column];
            let color = self.colors[column];
            let address = if bitmap {
                let position = (self.video_base + column as u16) & 0x3FF;
                u16::from(self.registers[0x18] & 0x08) << 10 | position << 3
            } else {
                let code = if extended { code & 0x3F } else { code };
                u16::from(self.registers[0x18] & 0x0E) << 10 | u16::from(code) << 3
            };
            let pattern = memory.read(address | u16::from(self.row_counter));

            // Farben für die Bitpaare 00, 01, 10 und 11.
            let (pairs, palette) = match (bitmap, multicolor) {
                (true, true) => (true, [background(0), code >> 4, code & 0x0F, color]),
                (true, false) => (false, [code & 0x0F, 0, 0, code >> 4]),
                (false, true) if color & 8 != 0 => {
                    (true, [background(0), background(1), background(2), color & 7])
                }
                (false, true) => (false, [background(0), 0, 0, color & 7]),
                (false, false) if extended => {
                    (false, [background(usize::from(code >> 6)), 0, 0, color])
                }
                (false, false) => (false, [background(0), 0, 0, color]),
            };
            for bit in 0..8 {
                let pair = if pairs {
                    pattern >> (6 - (bit & 6)) & 3
                } else {
                    (pattern >> (7 - bit) & 1) * 3
                };
                let x = WINDOW + column * 8 + bit + shift;
                if x < WINDOW + 320 {
                    colors[x] = palette[usize::from(pair)];
                    foreground[x] = pair >= 2;
                }
            }
            if let Some(cell) = self.log.cells.get_mut(row).map(|cells| &mut cells[column]) {
                let modes = [bitmap, multicolor, extended].map(u32::from);
                cell.source = u32::from(code)
                    | u32::from(color) << 8
                    | modes[0] << 16
                    | modes[1] << 17
                    | modes[2] << 18;
                // FNV-1a. Die Zeilennummer hält leere Musterzeilen auseinander.
                let line = u64::from(pattern) | u64::from(self.row_counter + 1) << 8;
                cell.pattern = (cell.pattern ^ line).wrapping_mul(0x0100_0000_01B3);
            }
        }
    }

    fn draw_sprites(&mut self, colors: &mut [u8; WIDTH], foreground: &[bool; WIDTH]) {
        let mut covered = [0u8; WIDTH];
        let mut hits_background = 0;
        for number in 0..8 {
            let Some(data) = self.sprites[number].data else {
                continue;
            };
            let bit = 1u8 << number;
            let set = |register: usize| self.registers[register] & bit != 0;
            let (behind, multicolor, wide) = (set(0x1B), set(0x1C), set(0x1D));
            let own = self.registers[0x27 + number] & 0x0F;
            let palette = [0, self.registers[0x25] & 0x0F, own, self.registers[0x26] & 0x0F];
            let start = usize::from(self.sprite_x(number as u8)) + SPRITE_OFFSET;
            for pixel in 0..if wide { 48 } else { 24 } {
                let source = if wide { pixel / 2 } else { pixel };
                let pair = if multicolor {
                    data >> (22 - (source & !1)) & 3
                } else {
                    (data >> (23 - source) & 1) * 2
                };
                let x = start + pixel;
                if pair == 0 || x >= WIDTH {
                    continue;
                }
                // Das Sprite mit der kleinsten Nummer bestimmt das Pixel, auch wenn es
                // selbst hinter der Grafik liegt.
                if covered[x] == 0 && !(behind && foreground[x]) {
                    colors[x] = palette[pair as usize];
                }
                covered[x] |= bit;
                if foreground[x] {
                    hits_background |= bit;
                }
            }
        }
        let hits_sprites = covered.iter().filter(|c| c.count_ones() > 1).fold(0, |all, c| all | c);
        self.collide(0x1E, hits_sprites, IRQ_SPRITES);
        self.collide(0x1F, hits_background, IRQ_BACKGROUND);
    }

    fn collide(&mut self, register: usize, sprites: u8, source: u8) {
        if sprites != 0 {
            if self.registers[register] == 0 {
                self.raise(source);
            }
            self.registers[register] |= sprites;
        }
    }
}

/// Sprites, für die der VIC-II in diesem Takt den Bus beansprucht.
///
/// Jedes Sprite braucht zwei Takte für seine Daten, dazu drei Takte Vorlauf.
fn sprite_windows(cycle: u8) -> u8 {
    const WINDOWS: [u8; 64] = {
        let mut windows = [0; 64];
        let mut number = 0;
        while number < 8 {
            let mut offset = 0;
            while offset < 5 {
                let cycle = 55 + number * 2 + offset;
                windows[if cycle > 63 { cycle - 63 } else { cycle }] |= 1 << number;
                offset += 1;
            }
            number += 1;
        }
        windows
    };
    WINDOWS[usize::from(cycle)]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zählt die Takte eines Bildes, in denen die CPU nicht lesen kann.
    fn stolen_cycles(setup: impl Fn(&mut Vic)) -> u32 {
        let (ram, color, chargen) = ([0; 0x10000], [0; 0x400], [0; 0x1000]);
        let memory = Memory { ram: &ram, color: &color, chargen: &chargen, bank: 0 };
        let mut vic = Vic::default();
        setup(&mut vic);
        let mut stolen = 0;
        for frame in 0..2 {
            for _ in 0..u32::from(LINES) * u32::from(CYCLES_PER_LINE) {
                vic.tick(&memory);
                stolen += u32::from(frame == 1 && vic.bus_taken());
            }
        }
        stolen
    }

    #[test]
    fn badlines_take_the_bus_for_43_cycles() {
        assert_eq!(stolen_cycles(|vic| vic.write(0x11, 0x0B)), 0);
        assert_eq!(stolen_cycles(|vic| vic.write(0x11, 0x1B)), 25 * 43);
    }

    #[test]
    fn eight_sprites_take_the_bus_for_19_cycles_per_line() {
        let stolen = stolen_cycles(|vic| {
            vic.write(0x15, 0xFF);
            (0..8).for_each(|n| vic.write(n * 2 + 1, 100));
        });
        assert_eq!(stolen, 21 * 19);
    }

    #[test]
    fn raster_interrupt_fires_once_per_frame() {
        let (ram, color, chargen) = ([0; 0x10000], [0; 0x400], [0; 0x1000]);
        let memory = Memory { ram: &ram, color: &color, chargen: &chargen, bank: 0 };
        let mut vic = Vic::default();
        vic.write(0x12, 200);
        vic.write(0x1A, 1);
        let mut logs = Vec::new();
        while logs.len() < 3 {
            vic.tick(&memory);
            logs.extend(vic.take_finished());
        }
        assert!(vic.irq());
        assert!(logs.iter().all(|log| log.raster_irqs == 1));
    }

    #[test]
    fn only_disturbing_late_badlines_are_reported() {
        let (ram, color, chargen) = ([0; 0x10000], [0; 0x400], [0; 0x1000]);
        let memory = Memory { ram: &ram, color: &color, chargen: &chargen, bank: 0 };
        // Löst in Takt 20 der Zeile eine Badline aus.
        let reported = |line: u16, matrix: u8| {
            let mut vic = Vic::default();
            vic.write(0x11, 0x1B);
            while (vic.line, vic.cycle) != (line, 20) {
                vic.tick(&memory);
            }
            vic.write(0x18, matrix);
            vic.write(0x11, 0x18 | line as u8 & 7);
            loop {
                vic.tick(&memory);
                if let Some(log) = vic.take_finished() {
                    break log.late_badlines;
                }
            }
        };
        assert_eq!(reported(0x35, 0x00), 0, "Anzeige läuft weiter");
        assert_eq!(reported(0x35, 0x10), 1, "FLI");
        assert_eq!(reported(0x32, 0x00), 1, "VSP");
    }
}
