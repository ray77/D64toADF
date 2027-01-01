//! Zeichenarbeit auf dem Amiga: geänderte Zellen und Sprites.

use budget::model;
use c64::vic::{Cells, SpriteShape};

/// Zellen, die sich geändert haben, nachdem der Amiga das Bild per Hardware verschoben hat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Anderes Zeichen oder andere Farbe: neue Kartenteile, Anzeigen, Explosionen.
    pub replaced: u32,
    /// Gleiches Zeichen mit neuem Muster: Parallaxe, Wasser, Laufbänder.
    pub animated: u32,
    /// Codes der animierten Zeichen als Bitmenge.
    codes: [u64; 4],
}

impl Changes {
    pub fn total(&self) -> u32 {
        self.replaced + self.animated
    }

    /// Verschiedene animierte Zeichen. Sind es wenige, füllt ein Muster die Fläche.
    pub fn animated_characters(&self) -> u32 {
        self.codes.iter().map(|codes| codes.count_ones()).sum()
    }

    fn plus(mut self, other: Changes) -> Changes {
        self.replaced += other.replaced;
        self.animated += other.animated;
        self.codes.iter_mut().zip(other.codes).for_each(|(all, more)| *all |= more);
        self
    }
}

/// Günstigste Verschiebung des Bildes, bewertet mit `effort`.
///
/// Jede Bildschirmzeile darf stehen bleiben oder der gemeinsamen Verschiebung folgen.
/// So bleibt eine Statusleiste unter einem scrollenden Spielfeld kostenlos.
pub fn changes(before: &Cells, after: &Cells, effort: fn(&Changes) -> u32) -> Changes {
    let still: Vec<Changes> = (0..25).map(|row| compare(before, after, row, 0, 0)).collect();
    let moved = |dx: i32, dy: i32| {
        let rows = still.iter().enumerate();
        rows.map(|(row, &still)| {
            let moved = compare(before, after, row, dx, dy);
            std::cmp::min_by_key(still, moved, effort)
        })
        .fold(Changes::default(), Changes::plus)
    };
    (-2..=2)
        .flat_map(|dx| (-2..=2).map(move |dy| (dx, dy)))
        .map(|(dx, dy)| moved(dx, dy))
        .min_by_key(effort)
        .unwrap_or_default()
}

fn compare(before: &Cells, after: &Cells, row: usize, dx: i32, dy: i32) -> Changes {
    let mut changes = Changes::default();
    let Some(source) = row.checked_add_signed(dy as isize).and_then(|row| before.get(row)) else {
        changes.replaced = 40;
        return changes;
    };
    for (column, cell) in after[row].iter().enumerate() {
        match column.checked_add_signed(dx as isize).and_then(|c| source.get(c)) {
            Some(old) if old == cell => {}
            Some(old) if old.source == cell.source && !cell.is_bitmap() => {
                changes.animated += 1;
                changes.codes[(cell.source >> 6 & 3) as usize] |= 1 << (cell.source & 63);
            }
            _ => changes.replaced += 1,
        }
    }
    changes
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sprites {
    pub visible: u32,
    /// Sprites, die der Blitter zeichnen muss.
    pub blitted: u32,
    pub cycles: u32,
}

/// Verteilt die sichtbaren Sprites auf Paare von Amiga-Hardwaresprites.
pub fn sprites(shapes: &[SpriteShape], scrolling: bool) -> Sprites {
    let mut shapes: Vec<&SpriteShape> = shapes.iter().filter(|shape| is_visible(shape)).collect();
    shapes.sort_by_key(|shape| shape.y);
    let mut result = Sprites { visible: shapes.len() as u32, ..Sprites::default() };
    let pairs = if scrolling { model::SPRITE_PAIRS_SCROLLING } else { model::SPRITE_PAIRS };
    // Erste Zeile, in der ein Paar wieder frei ist. Die DMA braucht eine Zeile Abstand.
    let mut free = vec![0u16; pairs as usize];
    for shape in shapes {
        let top = u16::from(shape.y);
        match free.iter_mut().find(|free| **free <= top && !shape.wide) {
            Some(free) => {
                *free = top + height(shape) + 1;
                result.cycles += model::HARDWARE_SPRITES / model::SPRITE_PAIRS;
            }
            None => {
                result.blitted += 1;
                result.cycles += model::blitter_object(shape.wide, shape.tall);
            }
        }
    }
    result
}

fn height(shape: &SpriteShape) -> u16 {
    if shape.tall {
        42
    } else {
        21
    }
}

fn is_visible(shape: &SpriteShape) -> bool {
    let width = if shape.wide { 48 } else { 24 };
    let (x, y) = (shape.x, u16::from(shape.y));
    x + width > 24 && x < 344 && y + height(shape) > 50 && y < 250
}

#[cfg(test)]
mod tests {
    use super::*;
    use c64::vic::{Cell, BLANK};

    fn picture(offset: usize, pattern: u64) -> Cells {
        let mut cells = BLANK;
        for (row, line) in cells.iter_mut().enumerate() {
            // Die letzten fünf Zeilen sind eine feste Statusleiste.
            let shift = if row < 20 { offset } else { 0 };
            for (column, cell) in line.iter_mut().enumerate() {
                cell.source = (row * 1000 + column + shift) as u32;
                cell.pattern = if row < 10 { pattern } else { 0 };
            }
        }
        cells
    }

    #[test]
    fn scrolling_only_costs_the_new_column() {
        let replaced =
            |offset| changes(&picture(0, 0), &picture(offset, 0), Changes::total).replaced;
        assert_eq!([0, 1, 2, 7].map(replaced), [0, 20, 40, 20 * 40]);
    }

    #[test]
    fn character_animation_is_counted_separately() {
        let result = changes(&picture(0, 0), &picture(1, 5), |changes| changes.replaced);
        assert_eq!((result.replaced, result.animated), (20, 10 * 39));
    }

    #[test]
    fn repeating_patterns_use_few_characters() {
        let tiles = |pattern| [std::array::from_fn(|x| Cell { source: x as u32 % 4, pattern }); 25];
        let result = changes(&tiles(0), &tiles(1), Changes::total);
        assert_eq!((result.replaced, result.animated), (0, 1000));
        assert_eq!(result.animated_characters(), 4);
    }

    #[test]
    fn four_sprites_fit_into_hardware() {
        let shape = |number, y| SpriteShape {
            number,
            x: 100,
            y,
            multicolor: true,
            wide: false,
            tall: false,
        };
        let row: Vec<_> = (0..6).map(|n| shape(n, 100)).collect();
        assert_eq!((sprites(&row, false).visible, sprites(&row, false).blitted), (6, 2));
        assert_eq!(sprites(&row, true).blitted, 3);
        // 21 Zeilen tiefer sind alle vier Paare wieder frei.
        let column: Vec<_> = (0..8).map(|n| shape(n, if n < 4 { 100 } else { 122 })).collect();
        assert_eq!(sprites(&column, false).blitted, 0);
        assert_eq!(sprites(&[SpriteShape { x: 400, ..shape(0, 100) }], false).visible, 0);
    }
}
