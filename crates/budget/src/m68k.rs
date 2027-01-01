//! Laufzeit und Größe von 68000-Befehlen nach den Tabellen im M68000 User's Manual.
//!
//! Unterstützt nur die Befehle, die in den Listings dieses Modells vorkommen.

use std::iter::Sum;
use std::ops::{Add, Mul};

use crate::{split_line, FALLS_THROUGH};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    /// Takte laut Handbuch, ohne Wartezyklen.
    pub cycles: u32,
    /// Takte, wenn jeder Befehl auf das 4-Takt-Raster des Chip-RAM-Busses aufgerundet wird.
    /// Das gilt während der Anzeige von vier Bitplanes und ist sonst leicht pessimistisch.
    pub bus_cycles: u32,
    pub bytes: u32,
}

impl Add for Cost {
    type Output = Cost;

    fn add(self, other: Cost) -> Cost {
        Cost {
            cycles: self.cycles + other.cycles,
            bus_cycles: self.bus_cycles + other.bus_cycles,
            bytes: self.bytes + other.bytes,
        }
    }
}

impl Mul<u32> for Cost {
    type Output = Cost;

    fn mul(self, times: u32) -> Cost {
        Cost {
            cycles: self.cycles * times,
            bus_cycles: self.bus_cycles * times,
            bytes: self.bytes * times,
        }
    }
}

impl Sum for Cost {
    fn sum<I: Iterator<Item = Cost>>(costs: I) -> Cost {
        costs.fold(Cost::default(), Add::add)
    }
}

/// Summiert alle Befehle eines Listings.
pub fn listing(source: &str) -> Cost {
    source
        .lines()
        .filter_map(split_line)
        .map(|(head, tail, comment)| instruction(head, tail, comment.contains(FALLS_THROUGH)))
        .sum()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Size {
    Byte,
    Word,
    Long,
}

/// Adressierungsarten.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ea {
    Data,
    Address,
    Indirect,
    PostIncrement,
    PreDecrement,
    Displacement,
    Index,
    Immediate,
}

impl Ea {
    fn parse(operand: &str) -> Ea {
        let register = |kind: char| {
            let mut chars = operand.chars();
            chars.next() == Some(kind)
                && chars.next().is_some_and(|c| c.is_ascii_digit())
                && chars.next().is_none()
        };
        match operand.find('(') {
            _ if operand.starts_with('#') => Ea::Immediate,
            _ if register('d') => Ea::Data,
            _ if register('a') || operand == "sp" => Ea::Address,
            _ if operand.starts_with("-(") => Ea::PreDecrement,
            _ if operand.ends_with(")+") => Ea::PostIncrement,
            Some(_) if operand.contains(',') => Ea::Index,
            Some(0) => Ea::Indirect,
            Some(_) => Ea::Displacement,
            None => panic!("unbekannter 68000-Operand: {operand}"),
        }
    }

    /// Adressberechnung und Lesen des Operanden.
    fn fetch(self, size: Size) -> u32 {
        let (short, long) = match self {
            Ea::Data | Ea::Address => (0, 0),
            Ea::Indirect | Ea::PostIncrement | Ea::Immediate => (4, 8),
            Ea::PreDecrement => (6, 10),
            Ea::Displacement => (8, 12),
            Ea::Index => (10, 14),
        };
        if size == Size::Long {
            long
        } else {
            short
        }
    }

    /// Zusatzzeit als Ziel von MOVE.
    fn store(self, size: Size) -> u32 {
        let short = match self {
            Ea::Data | Ea::Address => return 0,
            Ea::Indirect | Ea::PostIncrement | Ea::PreDecrement => 4,
            Ea::Displacement => 8,
            Ea::Index => 10,
            Ea::Immediate => panic!("Konstante als Ziel"),
        };
        if size == Size::Long {
            short + 4
        } else {
            short
        }
    }

    /// Erweiterungswörter im Befehlsstrom.
    fn bytes(self, size: Size) -> u32 {
        match self {
            Ea::Displacement | Ea::Index => 2,
            Ea::Immediate if size == Size::Long => 4,
            Ea::Immediate => 2,
            _ => 0,
        }
    }
}

fn instruction(head: &str, tail: &str, falls_through: bool) -> Cost {
    let (mnemonic, size) = match head.split_once('.') {
        Some((mnemonic, "b" | "s")) => (mnemonic, Size::Byte),
        Some((mnemonic, "l")) => (mnemonic, Size::Long),
        Some((mnemonic, _)) => (mnemonic, Size::Word),
        None => (head, Size::Word),
    };
    let operands = split_operands(tail);
    let long = size == Size::Long;
    let unknown = || panic!("unbekannter 68000-Befehl: {head} {tail}");

    let (cycles, bytes) = match (mnemonic, operands.as_slice()) {
        ("moveq", _) => (4, 2),
        ("move", ["sr", _]) => (6, 2),
        ("move", [source, "ccr"]) => {
            let source = Ea::parse(source);
            (12 + source.fetch(Size::Word), 2 + source.bytes(Size::Word))
        }
        ("eori", [_, "ccr"]) => (20, 4),
        ("move", [source, target]) => {
            let (source, target) = (Ea::parse(source), Ea::parse(target));
            (
                4 + source.fetch(size) + target.store(size),
                2 + source.bytes(size) + target.bytes(size),
            )
        }
        ("lea", [source, _]) => match Ea::parse(source) {
            Ea::Displacement => (8, 4),
            Ea::Index => (12, 4),
            _ => unknown(),
        },
        ("add" | "sub" | "and" | "cmp", [source, target]) if Ea::parse(target) == Ea::Data => {
            let source = Ea::parse(source);
            let extra = match (long, source) {
                (false, _) => 0,
                (true, Ea::Data | Ea::Address | Ea::Immediate) if mnemonic != "cmp" => 4,
                (true, _) => 2,
            };
            (4 + source.fetch(size) + extra, 2 + source.bytes(size))
        }
        ("addq" | "subq", [_, target]) => match Ea::parse(target) {
            Ea::Data if !long => (4, 2),
            Ea::Data | Ea::Address => (8, 2),
            memory if !long => (8 + memory.fetch(size), 2 + memory.bytes(size)),
            _ => unknown(),
        },
        ("addx" | "subx", [source, _]) if !long && Ea::parse(source) == Ea::Data => (4, 2),
        ("not" | "ext", [_]) if !long => (4, 2),
        ("tst", [target]) => {
            let target = Ea::parse(target);
            (4 + target.fetch(size), 2 + target.bytes(size))
        }
        ("lsl" | "lsr", [count, _]) if !long => {
            let count: u32 = count
                .trim_start_matches('#')
                .parse()
                .expect("Schiebeweite als Zahl");
            (6 + 2 * count, 2)
        }
        // Bitnummer als Konstante, Ziel im Speicher.
        ("btst", [_, target]) => {
            let target = Ea::parse(target);
            (8 + target.fetch(Size::Byte), 4 + target.bytes(Size::Byte))
        }
        ("cmpm", _) => (if long { 20 } else { 12 }, 2),
        ("dbra", _) => (if falls_through { 14 } else { 10 }, 4),
        ("bra" | "bne" | "beq" | "bcc" | "bcs" | "bpl" | "bmi", _) if size == Size::Byte => {
            (if falls_through { 8 } else { 10 }, 2)
        }
        ("jmp", [target]) => match Ea::parse(target) {
            Ea::Indirect => (8, 2),
            Ea::Index => (14, 4),
            _ => unknown(),
        },
        ("rts", []) => (16, 2),
        _ => unknown(),
    };
    Cost {
        cycles,
        bus_cycles: cycles.next_multiple_of(4),
        bytes,
    }
}

/// Trennt Operanden am Komma, aber nicht innerhalb von Klammern.
fn split_operands(text: &str) -> Vec<&str> {
    let mut depth = 0;
    text.split(|c: char| {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        c == ',' && depth == 0
    })
    .map(str::trim)
    .filter(|operand| !operand.is_empty())
    .collect()
}

/// Dauer eines Blits in CPU-Takten (Amiga Hardware Reference Manual, „Blitter Speed").
///
/// A ist frei, B kostet zwei Takte, C und D kosten nur gemeinsam zwei Takte je Wort.
pub fn blit(words: u32, b: bool, c: bool, d: bool) -> u32 {
    words * (4 + 2 * u32::from(b) + 2 * u32::from(c && d))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_motorola_tables() {
        for (source, cycles, bytes) in [
            ("move.b d0,d7", 4, 2),
            ("move.b 8(a4),d0", 12, 4),
            ("move.b (a0,d1.w),d0", 14, 4),
            ("move.b d0,8(a4)", 12, 4),
            ("move.b d0,(a0,d1.w)", 14, 4),
            ("move.b (a0)+,(a1)+", 12, 2),
            ("move.b (a0)+,8(a1)", 16, 4),
            ("move.b (a0,d1.w),(a1,d1.w)", 24, 6),
            ("move.b 8(a4),-(sp)", 16, 4),
            ("move.l (a0)+,(a1)+", 20, 2),
            ("move.l #264,d0", 12, 6),
            ("move.l (a0,d3.w),a0", 18, 4),
            ("moveq #0,d3", 4, 2),
            ("move sr,d5", 6, 2),
            ("move d5,ccr", 12, 2),
            ("move #16,ccr", 16, 4),
            ("eori #16,ccr", 20, 4),
            ("lea 8(a4),a0", 8, 4),
            ("lea (a4,d3.w),a0", 12, 4),
            ("add.b (a1,d1.w),d0", 14, 4),
            ("add.b #40,d0", 8, 4),
            ("add.l #44,d1", 16, 6),
            ("addx.b d3,d0", 4, 2),
            ("addq.b #1,d1", 4, 2),
            ("subq.b #1,(a0,d1.w)", 18, 4),
            ("lsl.w #8,d3", 22, 2),
            ("btst #6,2(a5)", 16, 6),
            ("cmpm.l (a0)+,(a1)+", 20, 2),
            ("bne.s weiter", 10, 2),
            ("bne.s weiter ; fällt durch", 8, 2),
            ("jmp (a0)", 8, 2),
            ("jmp (a6,d6.w)", 14, 4),
            ("rts", 16, 2),
        ] {
            let cost = listing(source);
            assert_eq!((cost.cycles, cost.bytes), (cycles, bytes), "{source}");
        }
    }

    #[test]
    fn rounds_every_instruction_to_the_bus_grid() {
        assert_eq!(
            listing("move.b (a0,d1.w),d0\n bne.s weiter").bus_cycles,
            16 + 12
        );
    }

    #[test]
    fn blits_match_the_hardware_manual() {
        assert_eq!(blit(1, false, false, true), 4);
        assert_eq!(blit(1, false, true, true), 6);
        assert_eq!(blit(1, true, true, true), 8);
    }
}
