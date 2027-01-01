//! Beobachtet das laufende Spiel: Rechenzeit, Warteschleifen und Kosten der Übersetzung.

use std::ops::{AddAssign, SubAssign};

use c64::cpu::Cpu;
use c64::decode::{decode, Mode, Op};
use c64::Observer;

use crate::cost::{CostTable, Facts};

/// Annahme: Ein Zugriff auf VIC-II, SID oder CIA wird durch eine kleine Amiga-Routine ersetzt.
const HARDWARE_ACCESS: i64 = 40;
/// So oft muss sich Code ändern, bis er als selbstmodifizierend gilt. Nachgeladene Level
/// überschreiben Code ebenfalls, aber seltener.
const PATCHES: u8 = 20;
const MEMORY: usize = 0x10000;

/// Rechenarbeit in einem Zeitraum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    /// 6510-Takte ohne Wartezeit auf den VIC-II.
    pub cycles: i64,
    /// 68000-Takte der Übersetzung.
    pub cost: i64,
    /// Davon für Zugriffe auf VIC-II, SID und CIA.
    pub hardware: i64,
}

impl AddAssign for Work {
    fn add_assign(&mut self, other: Work) {
        self.cycles += other.cycles;
        self.cost += other.cost;
        self.hardware += other.hardware;
    }
}

impl SubAssign for Work {
    fn sub_assign(&mut self, other: Work) {
        self.cycles -= other.cycles;
        self.cost -= other.cost;
        self.hardware -= other.hardware;
    }
}

/// Arbeit und Leerlauf in einem Bild.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameWork {
    pub busy: Work,
    /// 6510-Takte in Warteschleifen.
    pub idle: i64,
}

/// Was ein Lauf über den Programmcode verrät, jeweils nach Adresse.
#[derive(Clone)]
pub struct Profile {
    /// 68000-Takte der Übersetzung.
    pub costs: Vec<i64>,
    /// 6510-Takte in Warteschleifen, gezählt am Schleifenanfang.
    pub waits: Vec<i64>,
    /// Ausgeführte Befehle.
    pub opcodes: Vec<Option<u8>>,
}

impl Profile {
    pub fn new() -> Profile {
        Profile { costs: vec![0; MEMORY], waits: vec![0; MEMORY], opcodes: vec![None; MEMORY] }
    }

    pub fn merge(&mut self, other: &Profile) {
        self.costs.iter_mut().zip(&other.costs).for_each(|(sum, more)| *sum += more);
        self.waits.iter_mut().zip(&other.waits).for_each(|(sum, more)| *sum += more);
        self.opcodes.iter_mut().zip(&other.opcodes).for_each(|(all, more)| *all = all.or(*more));
    }
}

/// Befehl, der ein Flag zuletzt gesetzt hat.
#[derive(Clone, Copy)]
struct Producer {
    pc: u16,
    op: Op,
    step: u64,
}

impl Default for Producer {
    fn default() -> Producer {
        Producer { pc: 0, op: Op::Nop, step: 0 }
    }
}

/// Zustand eines Programmstrangs. Jede Interruptroutine bekommt einen eigenen.
#[derive(Clone, Default)]
struct Strand {
    step: u64,
    carry: Producer,
    result: Producer,
    /// Befehle seit `carry`, deren Übersetzung das X-Flag zerstört.
    crossing: Vec<u16>,
    /// Letzter Rücksprung als Start und Ziel.
    edge: (u16, u16),
    lap: Lap,
    previous_accesses: u64,
    /// Kosten der laufenden Runde je Befehlsadresse.
    spent: Vec<(u16, i64)>,
}

/// Eine Schleifenrunde: alles seit dem letzten Rücksprung.
#[derive(Clone, Copy, Default)]
struct Lap {
    work: Work,
    /// Prüfsumme der benutzten Speicheradressen.
    accesses: u64,
    /// Der Speicherinhalt hat sich geändert.
    wrote: bool,
    /// Der Akku wurde neu geladen.
    loaded: bool,
    /// Der Akku führt das Ergebnis der vorigen Runde fort, etwa beim Multiplizieren.
    accumulates: bool,
    /// Ein Byte liegt zum Kopieren bereit.
    fetched: bool,
    copied: u32,
    filled: u32,
    /// Die Runde tut mehr als kopieren, füllen und zählen.
    complex: bool,
}

/// Längere Runden gehen sofort in die Statistik.
const LONGEST_LAP: usize = 256;

#[derive(Clone)]
pub struct Trace {
    pub costs: CostTable,
    facts: Vec<Facts>,
    /// Zähler für veränderte Befehls- und Operandenbytes.
    patches: Vec<[u8; 2]>,
    written: Vec<bool>,
    strands: Vec<Strand>,
    pc: u16,
    opcode: u8,
    op: Op,
    mode: Mode,
    frame: FrameWork,
    /// Seit [`Trace::adopt`].
    profile: Profile,
}

impl Trace {
    pub fn new() -> Trace {
        Trace {
            costs: CostTable::new(),
            facts: vec![Facts::default(); MEMORY],
            patches: vec![[0; 2]; MEMORY],
            written: vec![false; MEMORY],
            strands: vec![Strand::default()],
            pc: 0,
            opcode: 0xEA,
            op: Op::Nop,
            mode: Mode::Implied,
            frame: FrameWork::default(),
            profile: Profile::new(),
        }
    }

    pub fn facts(&self) -> &[Facts] {
        &self.facts
    }

    /// Übernimmt Erkenntnisse aus einem vollständigen Durchlauf.
    pub fn adopt(&mut self, facts: &[Facts]) {
        self.facts.copy_from_slice(facts);
        self.profile = Profile::new();
    }

    pub fn take_frame(&mut self) -> FrameWork {
        std::mem::take(&mut self.frame)
    }

    pub fn into_profile(self) -> Profile {
        self.profile
    }

    fn strand(&mut self) -> &mut Strand {
        self.strands.last_mut().expect("der Hauptstrang bleibt immer erhalten")
    }

    fn add(&mut self, work: Work) {
        self.frame.busy += work;
        let pc = self.pc;
        let strand = self.strand();
        strand.lap.work += work;
        strand.spent.push((pc, work.cost));
        if strand.spent.len() > LONGEST_LAP {
            strand.lap.complex = true;
            self.record_spent();
        }
    }

    fn record_spent(&mut self) {
        let strand = self.strands.last_mut().expect("der Hauptstrang bleibt immer erhalten");
        for (pc, cost) in strand.spent.drain(..) {
            self.profile.costs[usize::from(pc)] += cost;
        }
    }

    fn track_patches(&mut self) {
        let start = usize::from(self.pc);
        for offset in 0..usize::from(self.mode.size()) {
            let address = (start + offset) % MEMORY;
            if std::mem::take(&mut self.written[address]) {
                let count = &mut self.patches[start][offset.min(1)];
                *count = count.saturating_add(1);
                if *count >= PATCHES {
                    let fact =
                        if offset == 0 { Facts::PATCHED_OPCODE } else { Facts::PATCHED_OPERAND };
                    self.facts[start].note(fact);
                }
            }
        }
    }

    fn track_flags(&mut self) {
        let (pc, op) = (self.pc, self.op);
        let strand = self.strands.last_mut().expect("der Hauptstrang bleibt immer erhalten");
        strand.step += 1;
        let step = strand.step;
        let here = usize::from(pc);

        if op.reads_result() && strand.result.step + 1 != step {
            self.facts[here].note(Facts::LATE_CONDITION);
        }
        if op.reads_carry() {
            let source = usize::from(strand.carry.pc);
            let adjacent = strand.carry.step + 1 == step;
            let constant = matches!((strand.carry.op, op), (Op::Clc, Op::Adc) | (Op::Sec, Op::Sbc));
            if op.is_branch() && !adjacent {
                self.facts[here].note(Facts::LATE_CONDITION);
            }
            if !constant && !(op.is_branch() && adjacent) {
                self.facts[here].note(Facts::CARRY_UNKNOWN);
                // CLC und SEC müssen das X-Flag dann wirklich setzen.
                if matches!(strand.carry.op, Op::Clc | Op::Sec) {
                    self.facts[source].note(Facts::CARRY_UNKNOWN);
                }
                self.facts[source].note(Facts::CARRY_KEPT);
                for &crossed in &strand.crossing {
                    self.facts[usize::from(crossed)].note(Facts::CARRY_CROSSES);
                }
            }
        }
        if op.writes_carry() {
            strand.carry = Producer { pc, op, step };
            strand.crossing.clear();
        } else if matches!(op, Op::Inx | Op::Iny | Op::Dex | Op::Dey | Op::Inc | Op::Dec)
            && strand.crossing.len() < 16
        {
            strand.crossing.push(pc);
        }
        if op.writes_result() {
            strand.result = Producer { pc, op, step };
        }
    }

    fn track_lap(&mut self) {
        use Mode::{AbsoluteX, AbsoluteY, IndirectY, ZeroX, ZeroY};
        let (op, mode) = (self.op, self.mode);
        let lap = &mut self.strand().lap;
        match op {
            Op::Lda | Op::Lax | Op::Txa | Op::Tya | Op::Pla => lap.loaded = true,
            Op::Adc | Op::Sbc | Op::And | Op::Ora | Op::Eor => lap.accumulates |= !lap.loaded,
            _ if mode == Mode::Accumulator => lap.accumulates |= !lap.loaded,
            _ => {}
        }
        match (op, mode) {
            (Op::Lda, ZeroX | ZeroY | AbsoluteX | AbsoluteY | IndirectY) => lap.fetched = true,
            (Op::Sta, ZeroX | ZeroY | AbsoluteX | AbsoluteY | IndirectY) => {
                let bytes = if lap.fetched { &mut lap.copied } else { &mut lap.filled };
                *bytes += 1;
                lap.fetched = false;
            }
            (Op::Inx | Op::Iny | Op::Dex | Op::Dey | Op::Cpx | Op::Cpy | Op::Jmp, _) => {}
            _ => lap.complex |= !op.is_branch(),
        }
    }

    /// Ein Rücksprung schließt eine Runde ab.
    ///
    /// Hat sie nichts verändert und dieselben Adressen benutzt wie die vorige, wartet das
    /// Programm nur. Hat sie nur kopiert oder gefüllt, zählt sie als Blockbefehl.
    fn close_lap(&mut self, target: u16) {
        let edge = (self.pc, target);
        let strand = self.strand();
        let lap = std::mem::take(&mut strand.lap);
        let repeated = edge == strand.edge;
        let waits =
            repeated && !lap.wrote && !lap.accumulates && lap.accesses == strand.previous_accesses;
        strand.edge = edge;
        strand.previous_accesses = lap.accesses;

        let block = i64::from(self.costs.block_move(lap.copied, lap.filled));
        let moves = repeated && !lap.complex && lap.copied + lap.filled > 0;
        if waits {
            self.strand().spent.clear();
            self.frame.busy -= lap.work;
            self.frame.idle += lap.work.cycles;
            self.profile.waits[usize::from(target)] += lap.work.cycles;
        } else if moves && block < lap.work.cost {
            self.strand().spent.clear();
            self.frame.busy.cost -= lap.work.cost - block;
            self.profile.costs[usize::from(target)] += block;
        } else {
            self.record_spent();
        }
    }

    /// Zugriff auf einen Hardwarebaustein. Das Farb-RAM ist auf dem Amiga normaler Speicher.
    fn touch(&mut self, address: u16, hardware: bool) {
        if hardware && !(0xD800..0xDC00).contains(&address) {
            self.add(Work { cost: HARDWARE_ACCESS, hardware: HARDWARE_ACCESS, ..Work::default() });
            self.strand().lap.complex = true;
        }
        let lap = &mut self.strand().lap;
        // FNV-1a.
        lap.accesses = (lap.accesses ^ u64::from(address) ^ 1 << 32).wrapping_mul(0x0100_0000_01B3);
    }
}

impl Observer for Trace {
    fn instruction(&mut self, cpu: &Cpu, opcode: u8) {
        self.pc = cpu.pc;
        self.opcode = opcode;
        (self.op, self.mode) = decode(opcode);
        self.track_patches();
        self.track_flags();
        self.track_lap();
        self.profile.opcodes[usize::from(self.pc)] = Some(opcode);
    }

    fn finished(&mut self, cpu: &Cpu, cycles: u32) {
        let taken = cpu.pc != self.pc.wrapping_add(self.mode.size());
        let facts = self.facts[usize::from(self.pc)];
        let cost = i64::from(self.costs.of(self.opcode, facts, taken).bus_cycles);
        self.add(Work { cycles: i64::from(cycles), cost, hardware: 0 });
        if self.op == Op::Rti && self.strands.len() > 1 {
            self.record_spent();
            self.strands.pop();
        } else if taken && cpu.pc <= self.pc && (self.op.is_branch() || self.op == Op::Jmp) {
            self.close_lap(cpu.pc);
        }
    }

    fn read(&mut self, address: u16, hardware: bool) {
        self.touch(address, hardware);
    }

    fn write(&mut self, address: u16, changed: bool, hardware: bool) {
        self.touch(address, hardware);
        self.written[usize::from(address)] |= changed;
        // Rücksprungadressen auf dem Stapel zählen nicht als Ergebnis.
        if changed && self.op != Op::Jsr {
            self.strand().lap.wrote = true;
        }
    }

    fn interrupt(&mut self) {
        // Spiele, die Interrupts nicht mit RTI beenden, sollen den Stapel nicht füllen.
        if self.strands.len() > 8 {
            self.strands.truncate(1);
        }
        self.strands.push(Strand::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use c64::cpu::{Bus, UNUSED};

    struct Ram {
        bytes: Vec<u8>,
        cycles: u32,
        trace: Trace,
    }

    impl Bus for Ram {
        fn fetch(&mut self, address: u16) -> u8 {
            self.cycles += 1;
            self.bytes[usize::from(address)]
        }
        fn read(&mut self, address: u16) -> u8 {
            self.trace.read(address, false);
            self.fetch(address)
        }
        fn discard(&mut self, _address: u16) {
            self.cycles += 1;
        }
        fn write(&mut self, address: u16, value: u8) {
            self.cycles += 1;
            let changed = self.bytes[usize::from(address)] != value;
            self.trace.write(address, changed, false);
            self.bytes[usize::from(address)] = value;
        }
    }

    fn run(program: &[u8], steps: usize) -> Ram {
        let mut bytes = vec![0; MEMORY];
        bytes[0x1000..0x1000 + program.len()].copy_from_slice(program);
        let mut ram = Ram { bytes, cycles: 0, trace: Trace::new() };
        let mut cpu = Cpu::default();
        (cpu.pc, cpu.sp, cpu.flags) = (0x1000, 0xFF, UNUSED);
        for _ in 0..steps {
            let (opcode, before) = (ram.bytes[usize::from(cpu.pc)], ram.cycles);
            ram.trace.instruction(&cpu, opcode);
            cpu.step(&mut ram);
            let cycles = ram.cycles - before;
            ram.trace.finished(&cpu, cycles);
        }
        ram
    }

    #[test]
    fn polling_and_delay_loops_are_idle() {
        // warte: lda $20 / beq warte
        let frame = run(&[0xA5, 0x20, 0xF0, 0xFC], 200).trace.take_frame();
        assert!(frame.idle > 500 && frame.busy.cycles < 20, "{frame:?}");
        // warte: lda $20 / sta $21 / jmp warte. Schreibt immer denselben Wert.
        let frame = run(&[0xA5, 0x20, 0x85, 0x21, 0x4C, 0x00, 0x10], 200).trace.take_frame();
        assert!(frame.idle > 400 && frame.busy.cycles < 30, "{frame:?}");
        // ldx #0 / warte: dex / bne warte
        let frame = run(&[0xA2, 0x00, 0xCA, 0xD0, 0xFD], 200).trace.take_frame();
        assert!(frame.idle > 400 && frame.busy.cycles < 20, "{frame:?}");
    }

    #[test]
    fn searching_writing_and_calculating_loops_are_work() {
        // suche: lda $2000,x / inx / bne suche
        let frame = run(&[0xBD, 0x00, 0x20, 0xE8, 0xD0, 0xFA], 200).trace.take_frame();
        assert_eq!(frame.idle, 0);
        // zaehle: inc $20 / jmp zaehle
        let frame = run(&[0xE6, 0x20, 0x4C, 0x00, 0x10], 200).trace.take_frame();
        assert_eq!(frame.idle, 0);
        // ldx #0 / mal: adc $20 / dex / bne mal
        let frame = run(&[0xA2, 0x00, 0x65, 0x20, 0xCA, 0xD0, 0xFB], 200).trace.take_frame();
        assert_eq!(frame.idle, 0);
        // ldx #0 / loesche: sta $3000,x / inx / bne loesche. Der Speicher ist schon leer.
        let frame = run(&[0xA2, 0x00, 0x9D, 0x00, 0x30, 0xE8, 0xD0, 0xFA], 200).trace.take_frame();
        assert_eq!(frame.idle, 0);
        // ldx #0 / schiebe: lsr a / dex / bne schiebe
        let frame = run(&[0xA2, 0x00, 0x4A, 0xCA, 0xD0, 0xFC], 200).trace.take_frame();
        assert_eq!(frame.idle, 0);
    }

    #[test]
    fn copy_loops_become_block_moves() {
        // ldx #0 / kopiere: lda $2000,x / sta $3000,x / inx / bne kopiere
        let copy = [0xA2, 0, 0xBD, 0x00, 0x20, 0x9D, 0x00, 0x30, 0xE8, 0xD0, 0xF7];
        let frame = run(&copy, 1 + 4 * 100).trace.take_frame();
        assert!((2_400..2_600).contains(&frame.busy.cost), "{frame:?}");
        // Dasselbe mit eor #$FF dazwischen bleibt Einzelarbeit.
        let change = [0xA2, 0, 0xBD, 0x00, 0x20, 0x49, 0xFF, 0x9D, 0x00, 0x30, 0xE8, 0xD0, 0xF5];
        let frame = run(&change, 1 + 5 * 100).trace.take_frame();
        assert!(frame.busy.cost > 7_000, "{frame:?}");
    }

    #[test]
    fn carry_chains_cost_more_than_single_additions() {
        // clc / adc #1 / adc #1 / inx / adc #1
        let facts = run(&[0x18, 0x69, 1, 0x69, 1, 0xE8, 0x69, 1], 5).trace.facts;
        assert!(!facts[0x1001].has(Facts::CARRY_UNKNOWN));
        assert!(facts[0x1003].has(Facts::CARRY_UNKNOWN));
        assert!(facts[0x1005].has(Facts::CARRY_CROSSES));
    }
}
