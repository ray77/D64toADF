//! Laufzeit und Größe von 6510-Befehlen, ohne Zuschläge für Seitenüberschreitungen.
//!
//! Namen mit dem Präfix `z_` liegen in der Zeropage, alle anderen sind absolute Adressen.

use crate::{split_line, FALLS_THROUGH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cost {
    pub cycles: u32,
    pub bytes: u32,
}

/// Summiert alle Befehle eines Listings.
pub fn listing(source: &str) -> Cost {
    let mut total = Cost {
        cycles: 0,
        bytes: 0,
    };
    for (mnemonic, operand, comment) in source.lines().filter_map(split_line) {
        let cost = instruction(mnemonic, operand, comment.contains(FALLS_THROUGH));
        total.cycles += cost.cycles;
        total.bytes += cost.bytes;
    }
    total
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Implied,
    Immediate,
    Zero,
    ZeroIndexed,
    Absolute,
    AbsoluteIndexed,
    /// `(zp),y`
    IndirectIndexed,
    /// `jmp (vektor)`
    Indirect,
}

fn mode(operand: &str) -> Mode {
    let zero_page = operand.starts_with("z_");
    let indexed = operand.ends_with(",x") || operand.ends_with(",y");
    match operand {
        "" => Mode::Implied,
        _ if operand.starts_with('#') => Mode::Immediate,
        _ if operand.starts_with('(') && indexed => Mode::IndirectIndexed,
        _ if operand.starts_with('(') => Mode::Indirect,
        _ => match (zero_page, indexed) {
            (true, false) => Mode::Zero,
            (true, true) => Mode::ZeroIndexed,
            (false, false) => Mode::Absolute,
            (false, true) => Mode::AbsoluteIndexed,
        },
    }
}

fn instruction(mnemonic: &str, operand: &str, falls_through: bool) -> Cost {
    use Mode::*;
    let mode = mode(operand);
    let unknown = || panic!("unbekannter 6510-Befehl: {mnemonic} {operand}");
    let cycles = match mnemonic {
        "bne" | "beq" | "bcc" | "bcs" | "bpl" | "bmi" => {
            return Cost {
                cycles: if falls_through { 2 } else { 3 },
                bytes: 2,
            };
        }
        "lda" | "ldx" | "ldy" | "adc" | "sbc" | "cmp" | "cpx" | "cpy" | "and" | "ora" | "eor" => {
            match mode {
                Immediate => 2,
                Zero => 3,
                ZeroIndexed | Absolute | AbsoluteIndexed => 4,
                IndirectIndexed => 5,
                _ => unknown(),
            }
        }
        "sta" | "stx" | "sty" => match mode {
            Zero => 3,
            ZeroIndexed | Absolute => 4,
            AbsoluteIndexed => 5,
            IndirectIndexed => 6,
            _ => unknown(),
        },
        "inc" | "dec" => match mode {
            Zero => 5,
            ZeroIndexed | Absolute => 6,
            AbsoluteIndexed => 7,
            _ => unknown(),
        },
        "clc" | "sec" | "inx" | "iny" | "dex" | "dey" | "tax" | "tay" | "txa" | "tya" => 2,
        "jmp" => match mode {
            Absolute => 3,
            Indirect => 5,
            _ => unknown(),
        },
        "jsr" | "rts" => 6,
        _ => unknown(),
    };
    let bytes = match mode {
        Implied => 1,
        Immediate | Zero | ZeroIndexed | IndirectIndexed => 2,
        Absolute | AbsoluteIndexed | Indirect => 3,
    };
    Cost { cycles, bytes }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_6510_cycle_table() {
        for (source, cycles, bytes) in [
            ("lda #1", 2, 2),
            ("lda z_ptr", 3, 2),
            ("lda tabelle", 4, 3),
            ("lda tabelle,x", 4, 3),
            ("lda (z_ptr),y", 5, 2),
            ("sta z_ptr", 3, 2),
            ("sta tabelle,x", 5, 3),
            ("sta (z_ptr),y", 6, 2),
            ("dec tabelle,x", 7, 3),
            ("inx", 2, 1),
            ("jmp (z_vec)", 5, 3),
            ("bne weiter", 3, 2),
            ("bne weiter ; fällt durch", 2, 2),
        ] {
            assert_eq!(listing(source), Cost { cycles, bytes }, "{source}");
        }
    }
}
