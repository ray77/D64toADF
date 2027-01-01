//! Was ein 6510-Befehl nach der Übersetzung auf dem 68000 kostet.
//!
//! Registerbelegung wie in [`budget::kernels`]. Die Listings stehen stellvertretend für alle
//! Register und Adressen, entscheidend sind nur Befehl und Adressierungsart.

use budget::m68k::{self, Cost};
use c64::decode::{decode, Mode, Op};

/// Was der Probelauf über einen Befehl herausgefunden hat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts(u8);

impl Facts {
    /// Der Operand wird zur Laufzeit überschrieben.
    pub const PATCHED_OPERAND: Facts = Facts(1);
    /// Der Befehl selbst wird zur Laufzeit überschrieben.
    pub const PATCHED_OPCODE: Facts = Facts(2);
    /// Das Carry steht beim Übersetzen nicht fest. Sonst wird aus `clc`/`adc` ein einfaches ADD.
    pub const CARRY_UNKNOWN: Facts = Facts(4);
    /// Ein späterer Rechenbefehl verwendet das Carry dieses Vergleichs.
    pub const CARRY_KEPT: Facts = Facts(8);
    /// Das Carry muss diesen Befehl überstehen, obwohl ADDQ das X-Flag verändert.
    pub const CARRY_CROSSES: Facts = Facts(16);
    /// Die Bedingung stammt nicht vom direkt vorhergehenden Befehl.
    pub const LATE_CONDITION: Facts = Facts(32);
    const COMBINATIONS: usize = 64;

    pub fn has(self, fact: Facts) -> bool {
        self.0 & fact.0 != 0
    }

    pub fn note(&mut self, fact: Facts) {
        self.0 |= fact.0;
    }
}

/// Aufwand aller Übersetzungen.
#[derive(Clone)]
pub struct CostTable {
    instructions: Vec<Cost>,
    copied_byte: u32,
    filled_byte: u32,
    next_lap: u32,
}

impl CostTable {
    pub fn new() -> CostTable {
        let costs = (0..=255).flat_map(|opcode| {
            let (op, mode) = decode(opcode);
            (0..Facts::COMBINATIONS as u8).flat_map(move |facts| {
                [false, true]
                    .map(|taken| m68k::listing(&translation(op, mode, Facts(facts), taken)))
            })
        });
        let cycles = |source| m68k::listing(source).bus_cycles;
        CostTable {
            instructions: costs.collect(),
            copied_byte: cycles("move.b (a0)+,(a1)+"),
            filled_byte: cycles("move.b d0,(a1)+"),
            next_lap: cycles("dbra d7,schleife"),
        }
    }

    /// `taken` unterscheidet bei Verzweigungen, ob gesprungen wird.
    pub fn of(&self, opcode: u8, facts: Facts, taken: bool) -> Cost {
        let row = usize::from(opcode) * Facts::COMBINATIONS + usize::from(facts.0);
        self.instructions[row * 2 + usize::from(taken)]
    }

    /// Takte einer Schleifenrunde, die nur kopiert oder füllt. Solche Schleifen übersetzt der
    /// Recompiler als Ganzes und hält die Zeiger in Adressregistern.
    pub fn block_move(&self, copied: u32, filled: u32) -> u32 {
        copied * self.copied_byte + filled * self.filled_byte + self.next_lap
    }
}

/// Zeiger aus der Zeropage oder einem veränderten Operanden. Die Bytes liegen in
/// 68000-Reihenfolge, weil der Übersetzer alle Zugriffe auf das Paar kennt.
const POINTER: &str = "move.w 8(a4),d3\n lea (a4,d3.w),a0\n";

/// 6510-Adresse in zwei Stufen in eine 68000-Adresse übersetzen.
const INDIRECT_JUMP: &str = "
    moveq  #0,d3
    move.b 9(a4),d3
    add.w  d3,d3
    add.w  d3,d3
    move.l (a3,d3.w),a0
    moveq  #0,d3
    move.b 8(a4),d3
    add.w  d3,d3
    add.w  d3,d3
    move.l (a0,d3.w),a0
    jmp    (a0)";

fn translation(op: Op, mode: Mode, facts: Facts, taken: bool) -> String {
    use Op::*;
    let patched = facts.has(Facts::PATCHED_OPERAND);
    let (setup, ea) = match mode {
        Mode::Immediate if !patched => ("", "#1"),
        Mode::Immediate | Mode::Zero | Mode::Absolute if !patched || mode == Mode::Immediate => {
            ("", "8(a4)")
        }
        Mode::Zero | Mode::Absolute => (POINTER, "(a0)"),
        Mode::ZeroX | Mode::ZeroY | Mode::AbsoluteX | Mode::AbsoluteY if !patched => {
            ("lea 8(a4),a0\n", "(a0,d1.w)")
        }
        Mode::IndirectX => (
            "lea 8(a4),a0\n move.b 1(a0,d1.w),-(sp)\n move.w (sp)+,d3\n move.b (a0,d1.w),d3\n \
             lea (a4,d3.w),a0\n",
            "(a0)",
        ),
        Mode::Implied | Mode::Accumulator | Mode::Relative | Mode::Indirect => ("", ""),
        _ => (POINTER, "(a0,d1.w)"),
    };
    let in_memory = mode != Mode::Accumulator;
    let body = match op {
        Lda | Ldx | Ldy if ea == "#1" => "moveq #1,d0".to_string(),
        Lda | Ldx | Ldy => format!("move.b {ea},d0"),
        Lax | Las | Lxa | Ane => format!("move.b {ea},d0\n move.b d0,d1"),
        Sta | Stx | Sty => format!("move.b d0,{ea}"),
        Sax | Sha | Shx | Shy | Tas => format!("move.b d0,d3\n and.b d1,d3\n move.b d3,{ea}"),
        Adc | Sbc if !facts.has(Facts::CARRY_UNKNOWN) => format!("add.b {ea},d0"),
        Adc | Sbc => format!("move.b {ea},d3\n addx.b d3,d0"),
        And | Ora | Anc => format!("and.b {ea},d0"),
        Eor if ea == "#1" => "eor.b #1,d0".to_string(),
        Eor => format!("move.b {ea},d3\n eor.b d3,d0"),
        Cmp | Cpx | Cpy | Sbx if facts.has(Facts::CARRY_KEPT) => {
            format!("move.b d0,d3\n sub.b {ea},d3")
        }
        Cmp | Cpx | Cpy | Sbx => format!("cmp.b {ea},d0"),
        Bit => format!("move.b {ea},d3\n and.b d0,d3"),
        Inc | Dec => format!("addq.b #1,{ea}"),
        Asl | Lsr | Rol | Ror if in_memory => {
            format!("move.b {ea},d3\n lsl.b #1,d3\n move.b d3,{ea}")
        }
        Asl | Lsr | Rol | Ror => "lsl.b #1,d0".to_string(),
        Slo | Rla | Sre | Rra | Dcp | Isc => {
            format!("move.b {ea},d3\n lsl.b #1,d3\n move.b d3,{ea}\n and.b d3,d0")
        }
        Alr | Arr => format!("and.b {ea},d0\n lsl.b #1,d0"),
        Inx | Iny | Dex | Dey => "addq.b #1,d1".to_string(),
        Tax | Tay | Txa | Tya => "move.b d0,d1".to_string(),
        Tsx | Txs => "move.b 8(a4),d1".to_string(),
        Pha => "move.b d0,-(sp)".to_string(),
        Pla => "move.b (sp)+,d0".to_string(),
        Php => "move sr,d3\n move.b d3,-(sp)".to_string(),
        Plp => "move.b (sp)+,d3\n move d3,ccr".to_string(),
        Clc | Sec if facts.has(Facts::CARRY_UNKNOWN) => "sub.b d3,d3".to_string(),
        Clc | Sec | Cld | Sed | Clv | Nop | Jam => String::new(),
        Cli | Sei => "move.b d0,8(a4)".to_string(),
        Jmp if mode == Mode::Indirect || patched => INDIRECT_JUMP.to_string(),
        Jmp => "bra.s ziel".to_string(),
        Jsr if patched => format!("{INDIRECT_JUMP}\n bsr.w ziel"),
        Jsr => "bsr.w ziel".to_string(),
        Rts => "rts".to_string(),
        Rti | Brk => "move.l (sp)+,a0\n jmp (a0)".to_string(),
        Bcc | Bcs | Beq | Bne | Bmi | Bpl | Bvc | Bvs => {
            let condition = match (facts.has(Facts::LATE_CONDITION), op) {
                (false, _) => "",
                (true, Bcc | Bcs | Bvc | Bvs) => "moveq #0,d3\n addx.b d3,d3\n",
                (true, _) => "tst.b d0\n",
            };
            let outcome = if taken { "" } else { " ; fällt durch" };
            format!("{condition} bne.s ziel{outcome}")
        }
    };
    let body = if facts.has(Facts::CARRY_CROSSES) && matches!(op, Inc | Dec | Inx | Iny | Dex | Dey)
    {
        format!("move sr,d5\n {body}\n move d5,ccr")
    } else {
        body
    };
    // Ein veränderlicher Befehl wählt seine Variante über einen berechneten Sprung.
    let variant =
        if facts.has(Facts::PATCHED_OPCODE) { "move.w 8(a4),d3\n jmp (a6,d3.w)\n" } else { "" };
    format!("{variant}{setup}{body}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unfavourable_facts_never_make_an_instruction_cheaper() {
        let table = CostTable::new();
        for opcode in 0..=255 {
            let cheap = table.of(opcode, Facts::default(), true).bus_cycles;
            let worst = table.of(opcode, Facts(63), true).bus_cycles;
            assert!(cheap <= worst, "${opcode:02X} {:?}", decode(opcode));
        }
    }

    #[test]
    fn typical_instructions_cost_what_the_kernels_say() {
        let table = CostTable::new();
        for (opcode, cycles) in [
            (0xA5, 12),           // lda zp
            (0xBD, 8 + 16),       // lda abs,x
            (0xB1, 12 + 12 + 16), // lda (zp),y
            (0x18, 0),            // clc vor adc
            (0xD0, 12),           // bne, genommen
        ] {
            let cost = table.of(opcode, Facts::default(), true);
            assert_eq!(cost.bus_cycles, cycles, "${opcode:02X}");
        }
    }
}
