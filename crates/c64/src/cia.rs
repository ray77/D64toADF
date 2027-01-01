//! CIA 6526: zwei Timer, Interruptlogik, Ports und eine einfache Tageszeituhr.

#[derive(Clone, Copy, Default)]
struct Timer {
    counter: u16,
    latch: u16,
    control: u8,
}

impl Timer {
    fn running(&self) -> bool {
        self.control & 0x01 != 0
    }

    /// Zählt einen Schritt und meldet den Unterlauf.
    fn count(&mut self) -> bool {
        if self.counter > 0 {
            self.counter -= 1;
            return false;
        }
        self.counter = self.latch;
        if self.control & 0x08 != 0 {
            self.control &= !0x01;
        }
        true
    }

    fn set_low(&mut self, value: u8) {
        self.latch = self.latch & 0xFF00 | u16::from(value);
    }

    fn set_high(&mut self, value: u8) {
        self.latch = self.latch & 0x00FF | u16::from(value) << 8;
        if !self.running() {
            self.counter = self.latch;
        }
    }

    fn set_control(&mut self, value: u8) {
        if value & 0x10 != 0 {
            self.counter = self.latch;
        }
        self.control = value & !0x10;
    }
}

#[derive(Clone, Default)]
pub struct Cia {
    port: [u8; 2],
    direction: [u8; 2],
    timer_a: Timer,
    timer_b: Timer,
    interrupt_mask: u8,
    interrupt_flags: u8,
    /// Takte seit dem Start, Grundlage der Tageszeituhr.
    cycles: u64,
}

impl Cia {
    pub fn tick(&mut self) {
        self.cycles += 1;
        let underflow_a =
            self.timer_a.running() && self.timer_a.control & 0x20 == 0 && self.timer_a.count();
        let counts_b = match self.timer_b.control & 0x60 {
            0x00 => true,
            0x40 | 0x60 => underflow_a,
            _ => false,
        };
        let underflow_b = self.timer_b.running() && counts_b && self.timer_b.count();
        self.interrupt_flags |= u8::from(underflow_a) | u8::from(underflow_b) << 1;
    }

    pub fn irq(&self) -> bool {
        self.interrupt_flags & self.interrupt_mask != 0
    }

    /// Pegel, den die CIA selbst an einen Port legt. Eingänge erscheinen als 1.
    pub fn output(&self, port: usize) -> u8 {
        self.port[port] | !self.direction[port]
    }

    /// `inputs` sind die von außen anliegenden Pegel beider Ports.
    pub fn read(&mut self, register: u16, inputs: [u8; 2]) -> u8 {
        let tenths = self.cycles / 98_525;
        let bcd = |value: u64| (((value / 10) << 4) | (value % 10)) as u8;
        match register & 0x0F {
            port @ (0 | 1) => self.output(usize::from(port)) & inputs[usize::from(port)],
            port @ (2 | 3) => self.direction[usize::from(port - 2)],
            4 => self.timer_a.counter as u8,
            5 => (self.timer_a.counter >> 8) as u8,
            6 => self.timer_b.counter as u8,
            7 => (self.timer_b.counter >> 8) as u8,
            8 => (tenths % 10) as u8,
            9 => bcd(tenths / 10 % 60),
            10 => bcd(tenths / 600 % 60),
            11 => bcd(tenths / 36_000 % 12),
            13 => {
                let flags = self.interrupt_flags | u8::from(self.irq()) << 7;
                self.interrupt_flags = 0;
                flags
            }
            14 => self.timer_a.control,
            15 => self.timer_b.control,
            _ => 0,
        }
    }

    pub fn write(&mut self, register: u16, value: u8) {
        match register & 0x0F {
            port @ (0 | 1) => self.port[usize::from(port)] = value,
            port @ (2 | 3) => self.direction[usize::from(port - 2)] = value,
            4 => self.timer_a.set_low(value),
            5 => self.timer_a.set_high(value),
            6 => self.timer_b.set_low(value),
            7 => self.timer_b.set_high(value),
            13 if value & 0x80 != 0 => self.interrupt_mask |= value & 0x1F,
            13 => self.interrupt_mask &= !value,
            14 => self.timer_a.set_control(value),
            15 => self.timer_b.set_control(value),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_period_is_latch_plus_one() {
        let mut cia = Cia::default();
        cia.write(4, 9);
        cia.write(5, 0);
        cia.write(13, 0x81);
        cia.write(14, 0x11);
        let mut underflows = 0;
        for _ in 0..100 {
            cia.tick();
            underflows += u32::from(cia.read(13, [0xFF; 2]) & 0x81 == 0x81);
        }
        assert_eq!(underflows, 10);
    }

    #[test]
    fn one_shot_timer_stops() {
        let mut cia = Cia::default();
        cia.write(4, 3);
        cia.write(5, 0);
        cia.write(14, 0x19);
        (0..50).for_each(|_| cia.tick());
        assert_eq!(cia.read(14, [0xFF; 2]) & 1, 0);
    }
}
