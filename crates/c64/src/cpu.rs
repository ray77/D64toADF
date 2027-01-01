//! 6510-Prozessor. Jeder Buszugriff dauert genau einen Takt, auch die verworfenen.

use crate::decode::{decode, Mode, Op};

pub const CARRY: u8 = 0x01;
pub const ZERO: u8 = 0x02;
pub const INTERRUPT: u8 = 0x04;
pub const DECIMAL: u8 = 0x08;
pub const BREAK: u8 = 0x10;
pub const UNUSED: u8 = 0x20;
pub const OVERFLOW: u8 = 0x40;
pub const NEGATIVE: u8 = 0x80;

const IRQ_VECTOR: u16 = 0xFFFE;
const NMI_VECTOR: u16 = 0xFFFA;
const RESET_VECTOR: u16 = 0xFFFC;

pub trait Bus {
    /// Byte aus dem Befehlsstrom lesen.
    fn fetch(&mut self, address: u16) -> u8;
    /// Daten lesen.
    fn read(&mut self, address: u16) -> u8;
    /// Lesezugriff, dessen Ergebnis der Prozessor verwirft.
    fn discard(&mut self, address: u16);
    fn write(&mut self, address: u16, value: u8);
}

#[derive(Clone, Debug, Default)]
pub struct Cpu {
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub sp: u8,
    pub flags: u8,
    pub pc: u16,
    /// Ein JAM-Befehl hat den Prozessor angehalten.
    pub jammed: bool,
    irq_masked: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    Read,
    Write,
}

impl Cpu {
    pub fn reset(&mut self, bus: &mut impl Bus) {
        *self = Cpu { sp: 0xFD, flags: INTERRUPT | UNUSED, irq_masked: true, ..Cpu::default() };
        self.pc = self.word(bus, RESET_VECTOR);
    }

    /// Ob die Interruptabfrage am Ende des letzten Befehls gesperrt war.
    pub fn irq_masked(&self) -> bool {
        self.irq_masked
    }

    pub fn step(&mut self, bus: &mut impl Bus) {
        let masked_before = self.flags & INTERRUPT != 0;
        let (op, mode) = decode(self.next(bus));
        self.execute(op, mode, bus);
        // CLI, SEI und PLP wirken erst nach dem Folgebefehl auf die Interruptabfrage.
        self.irq_masked = match op {
            Op::Cli | Op::Sei | Op::Plp => masked_before,
            _ => self.flags & INTERRUPT != 0,
        };
    }

    pub fn irq(&mut self, bus: &mut impl Bus) {
        bus.discard(self.pc);
        bus.discard(self.pc);
        self.enter_interrupt(bus, self.flags & !BREAK, IRQ_VECTOR);
    }

    pub fn nmi(&mut self, bus: &mut impl Bus) {
        bus.discard(self.pc);
        bus.discard(self.pc);
        self.enter_interrupt(bus, self.flags & !BREAK, NMI_VECTOR);
    }

    fn enter_interrupt(&mut self, bus: &mut impl Bus, flags: u8, vector: u16) {
        let [low, high] = self.pc.to_le_bytes();
        self.push(bus, high);
        self.push(bus, low);
        self.push(bus, flags | UNUSED);
        self.flags |= INTERRUPT;
        self.irq_masked = true;
        self.pc = self.word(bus, vector);
    }

    fn execute(&mut self, op: Op, mode: Mode, bus: &mut impl Bus) {
        use Op::*;
        match op {
            Brk => {
                self.next(bus);
                self.enter_interrupt(bus, self.flags | BREAK, IRQ_VECTOR);
            }
            Jsr => {
                let low = self.next(bus);
                bus.discard(self.stack());
                let [return_low, return_high] = self.pc.to_le_bytes();
                self.push(bus, return_high);
                self.push(bus, return_low);
                self.pc = u16::from_le_bytes([low, bus.fetch(self.pc)]);
            }
            Rts => {
                bus.discard(self.pc);
                bus.discard(self.stack());
                let low = self.pop(bus);
                self.pc = u16::from_le_bytes([low, self.pop(bus)]);
                bus.discard(self.pc);
                self.pc = self.pc.wrapping_add(1);
            }
            Rti => {
                bus.discard(self.pc);
                bus.discard(self.stack());
                self.flags = self.pop(bus) & !BREAK | UNUSED;
                let low = self.pop(bus);
                self.pc = u16::from_le_bytes([low, self.pop(bus)]);
            }
            Jmp if mode == Mode::Indirect => {
                let pointer = self.next_word(bus);
                // Das High-Byte kommt immer aus derselben Seite.
                let high = pointer & 0xFF00 | pointer.wrapping_add(1) & 0x00FF;
                self.pc = u16::from_le_bytes([bus.read(pointer), bus.read(high)]);
            }
            Jmp => self.pc = self.next_word(bus),
            Pha | Php => {
                bus.discard(self.pc);
                let value = if op == Pha { self.a } else { self.flags | BREAK | UNUSED };
                self.push(bus, value);
            }
            Pla | Plp => {
                bus.discard(self.pc);
                bus.discard(self.stack());
                let value = self.pop(bus);
                if op == Pla {
                    self.a = value;
                    self.set_nz(value);
                } else {
                    self.flags = value & !BREAK | UNUSED;
                }
            }
            Bcc | Bcs | Bne | Beq | Bpl | Bmi | Bvc | Bvs => self.branch(op, bus),
            Jam => {
                self.pc = self.pc.wrapping_sub(1);
                self.jammed = true;
            }
            Sta | Stx | Sty | Sax | Sha | Shx | Shy | Tas => {
                let address = self.address(bus, mode, Access::Write);
                let value = self.stored_value(op, address);
                bus.write(address, value);
            }
            Asl | Lsr | Rol | Ror | Inc | Dec | Slo | Rla | Sre | Rra | Dcp | Isc => {
                if mode == Mode::Accumulator {
                    bus.discard(self.pc);
                    self.a = self.modify(op, self.a);
                } else {
                    let address = self.address(bus, mode, Access::Write);
                    let value = bus.read(address);
                    bus.write(address, value);
                    let value = self.modify(op, value);
                    bus.write(address, value);
                }
            }
            _ if mode == Mode::Implied => {
                bus.discard(self.pc);
                self.implied(op);
            }
            _ => {
                let value = if mode == Mode::Immediate {
                    self.next(bus)
                } else {
                    let address = self.address(bus, mode, Access::Read);
                    bus.read(address)
                };
                self.consume(op, value);
            }
        }
    }

    fn branch(&mut self, op: Op, bus: &mut impl Bus) {
        let (flag, expected) = match op {
            Op::Bcc => (CARRY, false),
            Op::Bcs => (CARRY, true),
            Op::Bne => (ZERO, false),
            Op::Beq => (ZERO, true),
            Op::Bpl => (NEGATIVE, false),
            Op::Bmi => (NEGATIVE, true),
            Op::Bvc => (OVERFLOW, false),
            _ => (OVERFLOW, true),
        };
        let offset = self.next(bus) as i8;
        if (self.flags & flag != 0) == expected {
            bus.discard(self.pc);
            let target = self.pc.wrapping_add_signed(i16::from(offset));
            if (target ^ self.pc) & 0xFF00 != 0 {
                bus.discard(self.pc & 0xFF00 | target & 0x00FF);
            }
            self.pc = target;
        }
    }

    fn address(&mut self, bus: &mut impl Bus, mode: Mode, access: Access) -> u16 {
        match mode {
            Mode::Zero => u16::from(self.next(bus)),
            Mode::ZeroX | Mode::ZeroY => {
                let base = self.next(bus);
                bus.discard(u16::from(base));
                let index = if mode == Mode::ZeroX { self.x } else { self.y };
                u16::from(base.wrapping_add(index))
            }
            Mode::Absolute => self.next_word(bus),
            Mode::AbsoluteX => {
                let base = self.next_word(bus);
                indexed(bus, base, self.x, access)
            }
            Mode::AbsoluteY => {
                let base = self.next_word(bus);
                indexed(bus, base, self.y, access)
            }
            Mode::IndirectX => {
                let base = self.next(bus);
                bus.discard(u16::from(base));
                zero_page_word(bus, base.wrapping_add(self.x))
            }
            Mode::IndirectY => {
                let pointer = self.next(bus);
                let base = zero_page_word(bus, pointer);
                indexed(bus, base, self.y, access)
            }
            _ => unreachable!("{mode:?} hat keine Speicheradresse"),
        }
    }

    fn stored_value(&mut self, op: Op, address: u16) -> u8 {
        // Die instabilen Befehle verknüpfen mit dem High-Byte der Basisadresse plus eins.
        let high = (address >> 8) as u8;
        match op {
            Op::Sta => self.a,
            Op::Stx => self.x,
            Op::Sty => self.y,
            Op::Sax => self.a & self.x,
            Op::Shx => self.x & high.wrapping_add(1),
            Op::Shy => self.y & high.wrapping_add(1),
            Op::Tas => {
                self.sp = self.a & self.x;
                self.sp & high.wrapping_add(1)
            }
            _ => self.a & self.x & high.wrapping_add(1),
        }
    }

    fn modify(&mut self, op: Op, value: u8) -> u8 {
        let carry = self.flags & CARRY;
        let (result, carry_out) = match op {
            Op::Asl | Op::Slo => (value << 1, value & 0x80 != 0),
            Op::Rol | Op::Rla => (value << 1 | carry, value & 0x80 != 0),
            Op::Lsr | Op::Sre => (value >> 1, value & 1 != 0),
            Op::Ror | Op::Rra => (value >> 1 | carry << 7, value & 1 != 0),
            Op::Inc | Op::Isc => (value.wrapping_add(1), carry != 0),
            _ => (value.wrapping_sub(1), carry != 0),
        };
        self.set(CARRY, carry_out);
        match op {
            Op::Slo => self.consume(Op::Ora, result),
            Op::Rla => self.consume(Op::And, result),
            Op::Sre => self.consume(Op::Eor, result),
            Op::Rra => self.consume(Op::Adc, result),
            Op::Isc => self.consume(Op::Sbc, result),
            Op::Dcp => self.consume(Op::Cmp, result),
            _ => self.set_nz(result),
        }
        result
    }

    fn implied(&mut self, op: Op) {
        let result = match op {
            Op::Clc => return self.set(CARRY, false),
            Op::Sec => return self.set(CARRY, true),
            Op::Cli => return self.set(INTERRUPT, false),
            Op::Sei => return self.set(INTERRUPT, true),
            Op::Cld => return self.set(DECIMAL, false),
            Op::Sed => return self.set(DECIMAL, true),
            Op::Clv => return self.set(OVERFLOW, false),
            Op::Txs => {
                self.sp = self.x;
                return;
            }
            Op::Nop => return,
            Op::Tax => {
                self.x = self.a;
                self.x
            }
            Op::Tay => {
                self.y = self.a;
                self.y
            }
            Op::Txa => {
                self.a = self.x;
                self.a
            }
            Op::Tya => {
                self.a = self.y;
                self.a
            }
            Op::Tsx => {
                self.x = self.sp;
                self.x
            }
            Op::Inx => {
                self.x = self.x.wrapping_add(1);
                self.x
            }
            Op::Iny => {
                self.y = self.y.wrapping_add(1);
                self.y
            }
            Op::Dex => {
                self.x = self.x.wrapping_sub(1);
                self.x
            }
            Op::Dey => {
                self.y = self.y.wrapping_sub(1);
                self.y
            }
            _ => unreachable!("{op:?} hat einen Operanden"),
        };
        self.set_nz(result);
    }

    /// Befehle, die einen gelesenen Wert verarbeiten.
    fn consume(&mut self, op: Op, value: u8) {
        match op {
            Op::Nop => {}
            Op::Lda => self.load_a(value),
            Op::Ldx => {
                self.x = value;
                self.set_nz(value);
            }
            Op::Ldy => {
                self.y = value;
                self.set_nz(value);
            }
            Op::Lax => {
                self.x = value;
                self.load_a(value);
            }
            Op::And => self.load_a(self.a & value),
            Op::Ora => self.load_a(self.a | value),
            Op::Eor => self.load_a(self.a ^ value),
            Op::Adc => self.add(value),
            Op::Sbc => self.subtract(value),
            Op::Cmp => self.compare(self.a, value),
            Op::Cpx => self.compare(self.x, value),
            Op::Cpy => self.compare(self.y, value),
            Op::Bit => {
                self.set(ZERO, self.a & value == 0);
                self.set(NEGATIVE, value & NEGATIVE != 0);
                self.set(OVERFLOW, value & OVERFLOW != 0);
            }
            Op::Anc => {
                self.load_a(self.a & value);
                self.set(CARRY, self.a & 0x80 != 0);
            }
            Op::Alr => {
                self.a &= value;
                self.a = self.modify(Op::Lsr, self.a);
            }
            Op::Arr => self.and_rotate(value),
            Op::Sbx => {
                let base = self.a & self.x;
                self.compare(base, value);
                self.x = base.wrapping_sub(value);
            }
            Op::Las => {
                self.sp &= value;
                self.x = self.sp;
                self.load_a(self.sp);
            }
            Op::Lxa => {
                self.load_a((self.a | 0xEE) & value);
                self.x = self.a;
            }
            Op::Ane => self.load_a((self.a | 0xEE) & self.x & value),
            _ => unreachable!("{op:?} liest keinen Operanden"),
        }
    }

    /// ARR: AND und ROR, wobei Carry und Overflow aus dem Ergebnis entstehen.
    fn and_rotate(&mut self, value: u8) {
        let masked = self.a & value;
        let rotated = masked >> 1 | (self.flags & CARRY) << 7;
        self.load_a(rotated);
        self.set(OVERFLOW, (rotated ^ masked) & 0x40 != 0);
        if self.flags & DECIMAL == 0 {
            self.set(CARRY, rotated & 0x40 != 0);
            return;
        }
        // Im Dezimalmodus korrigiert der 6510 beide Ziffern getrennt.
        let (low, high) = (masked & 0x0F, masked >> 4);
        if low + (low & 1) > 5 {
            self.a = self.a & 0xF0 | self.a.wrapping_add(0x06) & 0x0F;
        }
        let adjust = high + (high & 1) > 5;
        if adjust {
            self.a = self.a.wrapping_add(0x60);
        }
        self.set(CARRY, adjust);
    }

    fn load_a(&mut self, value: u8) {
        self.a = value;
        self.set_nz(value);
    }

    fn compare(&mut self, register: u8, value: u8) {
        self.set(CARRY, register >= value);
        self.set_nz(register.wrapping_sub(value));
    }

    fn add(&mut self, value: u8) {
        let carry = self.flags & CARRY;
        let sum = u16::from(self.a) + u16::from(value) + u16::from(carry);
        let overflow = |result: u8| !(self.a ^ value) & (self.a ^ result) & 0x80 != 0;
        if self.flags & DECIMAL == 0 {
            let result = sum as u8;
            self.set(OVERFLOW, overflow(result));
            self.set(CARRY, sum > 0xFF);
            self.load_a(result);
            return;
        }
        let mut low = (self.a & 0x0F) + (value & 0x0F) + carry;
        if low > 9 {
            low += 6;
        }
        let mut high = (self.a >> 4) + (value >> 4) + u8::from(low > 0x0F);
        let partial = high << 4 | low & 0x0F;
        let overflow = overflow(partial);
        self.set_nz(partial);
        self.set(ZERO, sum as u8 == 0);
        self.set(OVERFLOW, overflow);
        if high > 9 {
            high += 6;
        }
        self.set(CARRY, high > 0x0F);
        self.a = high << 4 | low & 0x0F;
    }

    fn subtract(&mut self, value: u8) {
        let borrow = 1 - (self.flags & CARRY);
        let before = self.a;
        let (partial, borrow_a) = before.overflowing_sub(value);
        let (binary, borrow_b) = partial.overflowing_sub(borrow);
        let decimal = self.flags & DECIMAL != 0;
        self.set(OVERFLOW, (before ^ value) & (before ^ binary) & 0x80 != 0);
        self.set(CARRY, !(borrow_a || borrow_b));
        self.load_a(binary);
        if decimal {
            let mut low = i16::from(before & 0x0F) - i16::from(value & 0x0F) - i16::from(borrow);
            let mut high = i16::from(before >> 4) - i16::from(value >> 4);
            if low < 0 {
                low -= 6;
                high -= 1;
            }
            if high < 0 {
                high -= 6;
            }
            self.a = (high << 4) as u8 | low as u8 & 0x0F;
        }
    }

    fn set(&mut self, flag: u8, on: bool) {
        if on {
            self.flags |= flag;
        } else {
            self.flags &= !flag;
        }
    }

    fn set_nz(&mut self, value: u8) {
        self.set(ZERO, value == 0);
        self.set(NEGATIVE, value & 0x80 != 0);
    }

    fn next(&mut self, bus: &mut impl Bus) -> u8 {
        let value = bus.fetch(self.pc);
        self.pc = self.pc.wrapping_add(1);
        value
    }

    fn next_word(&mut self, bus: &mut impl Bus) -> u16 {
        let low = self.next(bus);
        u16::from_le_bytes([low, self.next(bus)])
    }

    fn word(&mut self, bus: &mut impl Bus, address: u16) -> u16 {
        let low = bus.read(address);
        u16::from_le_bytes([low, bus.read(address.wrapping_add(1))])
    }

    fn stack(&self) -> u16 {
        0x0100 | u16::from(self.sp)
    }

    fn push(&mut self, bus: &mut impl Bus, value: u8) {
        bus.write(self.stack(), value);
        self.sp = self.sp.wrapping_sub(1);
    }

    fn pop(&mut self, bus: &mut impl Bus) -> u8 {
        self.sp = self.sp.wrapping_add(1);
        bus.read(self.stack())
    }
}

fn indexed(bus: &mut impl Bus, base: u16, index: u8, access: Access) -> u16 {
    let address = base.wrapping_add(u16::from(index));
    if access == Access::Write || (address ^ base) & 0xFF00 != 0 {
        bus.discard(base & 0xFF00 | address & 0x00FF);
    }
    address
}

fn zero_page_word(bus: &mut impl Bus, pointer: u8) -> u16 {
    let low = bus.read(u16::from(pointer));
    u16::from_le_bytes([low, bus.read(u16::from(pointer.wrapping_add(1)))])
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Ram {
        bytes: Vec<u8>,
        cycles: u32,
    }

    impl Bus for Ram {
        fn fetch(&mut self, address: u16) -> u8 {
            self.read(address)
        }
        fn read(&mut self, address: u16) -> u8 {
            self.cycles += 1;
            self.bytes[usize::from(address)]
        }
        fn discard(&mut self, address: u16) {
            self.read(address);
        }
        fn write(&mut self, address: u16, value: u8) {
            self.cycles += 1;
            self.bytes[usize::from(address)] = value;
        }
    }

    /// Führt ein Programm ab $1000 für `steps` Befehle aus.
    fn run(program: &[u8], steps: usize, setup: impl Fn(&mut Cpu, &mut Ram)) -> (Cpu, Ram) {
        let mut ram = Ram { bytes: vec![0; 0x10000], cycles: 0 };
        ram.bytes[0x1000..0x1000 + program.len()].copy_from_slice(program);
        let mut cpu = Cpu { pc: 0x1000, sp: 0xFF, flags: UNUSED, ..Cpu::default() };
        setup(&mut cpu, &mut ram);
        for _ in 0..steps {
            cpu.step(&mut ram);
        }
        (cpu, ram)
    }

    #[test]
    fn cycle_counts_match_the_data_sheet() {
        for (name, program, x, cycles) in [
            ("lda #", &[0xA9, 0x01][..], 0, 2),
            ("lda zp", &[0xA5, 0x10], 0, 3),
            ("lda abs,x", &[0xBD, 0x00, 0x20], 1, 4),
            ("lda abs,x über Seitengrenze", &[0xBD, 0xFF, 0x20], 1, 5),
            ("sta abs,x", &[0x9D, 0x00, 0x20], 1, 5),
            ("lda (zp),y", &[0xB1, 0x10], 0, 5),
            ("sta (zp),y", &[0x91, 0x10], 0, 6),
            ("inc abs,x", &[0xFE, 0x00, 0x20], 1, 7),
            ("jsr", &[0x20, 0x00, 0x20], 0, 6),
            ("rts", &[0x60], 0, 6),
            ("rti", &[0x40], 0, 6),
            ("pha", &[0x48], 0, 3),
            ("pla", &[0x68], 0, 4),
            ("jmp (abs)", &[0x6C, 0x00, 0x20], 0, 5),
            ("brk", &[0x00], 0, 7),
            ("bne genommen", &[0xD0, 0x02], 0, 3),
            ("beq nicht genommen", &[0xF0, 0x02], 0, 2),
        ] {
            let (_, ram) = run(program, 1, |cpu, _| cpu.x = x);
            assert_eq!(ram.cycles, cycles, "{name}");
        }
    }

    /// Takte ohne Seitenwechsel, `-` steht für Befehle, die den 6510 anhalten.
    const CYCLES: [&str; 16] = [
        "76-8335532224466", // 00
        "35-8446624274477", // 10
        "66-8335542224466", // 20
        "25-8446624274477", // 30
        "66-8335532223466", // 40
        "35-8446624274477", // 50
        "66-8335542225466", // 60
        "25-8446624274477", // 70
        "2626333322224444", // 80
        "36-6444425255555", // 90
        "2626333322224444", // A0
        "25-5444424244444", // B0
        "2628335522224466", // C0
        "35-8446624274477", // D0
        "2628335522224466", // E0
        "25-8446624274477", // F0
    ];

    #[test]
    fn every_opcode_takes_the_documented_cycles() {
        for opcode in 0..=255u8 {
            let digit = CYCLES[usize::from(opcode >> 4)].as_bytes()[usize::from(opcode & 15)];
            if digit != b'-' {
                let (_, ram) = run(&[opcode, 0x10, 0x20], 1, |_, _| {});
                assert_eq!(ram.cycles, u32::from(digit - b'0'), "${opcode:02X}");
            }
        }
    }

    #[test]
    fn binary_arithmetic_sets_all_flags() {
        for (a, value, carry, result, flags) in [
            (0x50, 0x50, 0, 0xA0, NEGATIVE | OVERFLOW),
            (0xFF, 0x01, 0, 0x00, ZERO | CARRY),
            (0x7F, 0x00, 1, 0x80, NEGATIVE | OVERFLOW),
        ] {
            let (cpu, _) = run(&[0x69, value], 1, |cpu, _| {
                cpu.a = a;
                cpu.flags |= carry;
            });
            assert_eq!((cpu.a, cpu.flags & !UNUSED), (result, flags), "{a:02X}+{value:02X}");
        }
        let (cpu, _) = run(&[0xE9, 0x01], 1, |cpu, _| cpu.flags |= CARRY);
        assert_eq!((cpu.a, cpu.flags & !UNUSED), (0xFF, NEGATIVE));
    }

    #[test]
    fn decimal_mode_counts_in_bcd() {
        let (cpu, _) = run(&[0xF8, 0x18, 0x69, 0x46], 3, |cpu, _| cpu.a = 0x58);
        assert_eq!((cpu.a, cpu.flags & CARRY), (0x04, CARRY));
        let (cpu, _) = run(&[0xF8, 0x38, 0xE9, 0x21], 3, |cpu, _| cpu.a = 0x12);
        assert_eq!((cpu.a, cpu.flags & CARRY), (0x91, 0));
    }

    #[test]
    fn indirect_jump_wraps_within_the_page() {
        let (cpu, _) = run(&[0x6C, 0xFF, 0x20], 1, |_, ram| {
            ram.bytes[0x20FF] = 0x34;
            ram.bytes[0x2000] = 0x12;
        });
        assert_eq!(cpu.pc, 0x1234);
    }

    #[test]
    fn subroutine_returns_behind_the_call() {
        let (cpu, _) = run(&[0x20, 0x00, 0x20, 0xA9, 0x07], 3, |_, ram| {
            ram.bytes[0x2000] = 0x60;
        });
        assert_eq!((cpu.a, cpu.sp), (0x07, 0xFF));
    }
}
