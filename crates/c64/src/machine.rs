//! Der vollständige C64: Speicherverwaltung, Zeitablauf, Eingaben und KERNAL-Umleitung.

use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::Path;

use crate::cia::Cia;
use crate::cpu::{Bus, Cpu, CARRY, NEGATIVE, ZERO};
use crate::drive::Drive;
use crate::vic::{self, FrameLog, Vic};

/// Systemroutinen und Zeichensatz des C64. Gehören nicht zum Lieferumfang.
#[derive(Clone)]
pub struct Roms {
    basic: [u8; 0x2000],
    kernal: [u8; 0x2000],
    chargen: [u8; 0x1000],
}

impl Roms {
    /// Liest die ROM-Dateien unter den Namen, die auch VICE verwendet.
    pub fn load(directory: &Path) -> io::Result<Roms> {
        fn read<const N: usize>(directory: &Path, name: &str) -> io::Result<[u8; N]> {
            let path = directory.join(name);
            let wrong_size =
                || io::Error::other(format!("{} hat die falsche Größe", path.display()));
            let bytes = fs::read(&path)
                .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
            bytes.try_into().map_err(|_| wrong_size())
        }
        Ok(Roms {
            basic: read(directory, "basic-901226-01.bin")?,
            kernal: read(directory, "kernal-901227-03.bin")?,
            chargen: read(directory, "chargen-901225-01.bin")?,
        })
    }
}

/// Beobachtet die Ausführung. Alle Methoden sind optional.
pub trait Observer {
    /// Ein Befehl beginnt.
    fn instruction(&mut self, _cpu: &Cpu, _opcode: u8) {}
    /// Der Befehl ist fertig. `cycles` enthält keine Wartezeit auf den VIC-II.
    fn finished(&mut self, _cpu: &Cpu, _cycles: u32) {}
    fn read(&mut self, _address: u16, _hardware: bool) {}
    /// `changed` ist falsch, wenn das RAM diesen Wert schon enthielt.
    fn write(&mut self, _address: u16, _changed: bool, _hardware: bool) {}
    /// Die CPU springt in eine Interruptroutine.
    fn interrupt(&mut self) {}
}

impl Observer for () {}

/// Gedrückte Tasten und Joysticks. Ein gesetztes Bit bedeutet gedrückt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    /// Tastaturmatrix: eine Spalte je Byte.
    pub keys: [u8; 8],
    /// Port 1 und 2: hoch, runter, links, rechts, Feuer ab Bit 0.
    pub joysticks: [u8; 2],
}

#[derive(Clone)]
pub struct System<O> {
    pub ram: Box<[u8; 0x10000]>,
    pub vic: Vic,
    pub observer: O,
    pub input: Input,
    color: [u8; 0x400],
    roms: Roms,
    /// Richtungs- und Datenregister des Prozessorports.
    port: [u8; 2],
    cia1: Cia,
    cia2: Cia,
    sid: [u8; 0x20],
    /// Ersatz für das Rauschen von SID-Stimme 3.
    noise: u32,
    cycles: u64,
    stalled: u64,
    irq_cycles: u8,
}

impl<O: Observer> System<O> {
    fn tick(&mut self) {
        self.cycles += 1;
        let memory = vic::Memory {
            ram: &self.ram,
            color: &self.color,
            chargen: &self.roms.chargen,
            bank: u16::from(!self.cia2.output(0) & 3) << 14,
        };
        self.vic.tick(&memory);
        self.cia1.tick();
        self.cia2.tick();
        let irq = self.vic.irq() || self.cia1.irq();
        self.irq_cycles = if irq { self.irq_cycles.saturating_add(1) } else { 0 };
    }

    /// Lesezugriffe warten, solange der VIC-II den Bus hält.
    fn tick_read(&mut self) {
        self.tick();
        while self.vic.bus_taken() {
            self.stalled += 1;
            self.tick();
        }
    }

    fn banks(&self) -> u8 {
        (self.port[1] | !self.port[0]) & 7
    }

    fn hardware_visible(&self) -> bool {
        self.banks() & 3 != 0 && self.banks() & 4 != 0
    }

    fn kernal_visible(&self) -> bool {
        self.banks() & 2 != 0
    }

    fn load(&mut self, address: u16) -> u8 {
        let offset = usize::from(address & 0x1FFF);
        match address {
            0x0000 => self.port[0],
            0x0001 => self.port[1] & self.port[0] | !self.port[0] & 0x17,
            0xA000..=0xBFFF if self.banks() & 3 == 3 => self.roms.basic[offset],
            0xD000..=0xDFFF if self.hardware_visible() => self.load_hardware(address),
            0xD000..=0xDFFF if self.banks() & 3 != 0 => self.roms.chargen[offset & 0x0FFF],
            0xE000..=0xFFFF if self.kernal_visible() => self.roms.kernal[offset],
            _ => self.ram[usize::from(address)],
        }
    }

    fn load_hardware(&mut self, address: u16) -> u8 {
        match address {
            0xD000..=0xD3FF => self.vic.read(address),
            0xD400..=0xD7FF => match address & 0x1F {
                0x19 | 0x1A => 0xFF,
                0x1B | 0x1C => {
                    self.noise = self.noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (self.noise >> 24) as u8
                }
                _ => 0,
            },
            0xD800..=0xDBFF => self.color[usize::from(address & 0x3FF)] | 0xF0,
            0xDC00..=0xDCFF => {
                let inputs = self.keyboard();
                self.cia1.read(address, inputs)
            }
            // CLK und DATA des seriellen Busses liegen in Ruhe auf 1.
            0xDD00..=0xDDFF => self.cia2.read(address, [0xFF; 2]),
            _ => 0xFF,
        }
    }

    /// Pegel an den Ports der CIA 1. Tasten verbinden eine Spalte (Port A) mit einer Zeile (B).
    fn keyboard(&self) -> [u8; 2] {
        let mut levels = [!self.input.joysticks[1], !self.input.joysticks[0]];
        let driven = [self.cia1.output(0) & levels[0], self.cia1.output(1) & levels[1]];
        for (column, &rows) in self.input.keys.iter().enumerate() {
            if driven[0] >> column & 1 == 0 {
                levels[1] &= !rows;
            }
            if rows & !driven[1] != 0 {
                levels[0] &= !(1 << column);
            }
        }
        levels
    }

    fn store(&mut self, address: u16, value: u8) {
        match address {
            0x0000 | 0x0001 => self.port[usize::from(address)] = value,
            0xD000..=0xDFFF if self.hardware_visible() => match address {
                0xD000..=0xD3FF => self.vic.write(address, value),
                0xD400..=0xD7FF => self.sid[usize::from(address & 0x1F)] = value,
                0xD800..=0xDBFF => self.color[usize::from(address & 0x3FF)] = value & 0x0F,
                0xDC00..=0xDCFF => self.cia1.write(address, value),
                0xDD00..=0xDDFF => self.cia2.write(address, value),
                _ => {}
            },
            _ => self.ram[usize::from(address)] = value,
        }
    }

    fn is_hardware(&self, address: u16) -> bool {
        (0xD000..=0xDFFF).contains(&address) && self.hardware_visible()
    }
}

impl<O: Observer> Bus for System<O> {
    fn fetch(&mut self, address: u16) -> u8 {
        self.tick_read();
        self.load(address)
    }

    fn read(&mut self, address: u16) -> u8 {
        self.tick_read();
        self.observer.read(address, self.is_hardware(address));
        self.load(address)
    }

    fn discard(&mut self, address: u16) {
        self.tick_read();
        self.load(address);
    }

    fn write(&mut self, address: u16, value: u8) {
        self.tick();
        let hardware = self.is_hardware(address);
        let changed = hardware || self.ram[usize::from(address)] != value;
        self.observer.write(address, changed, hardware);
        self.store(address, value);
    }
}

#[derive(Clone)]
pub struct Machine<O = ()> {
    pub cpu: Cpu,
    pub system: System<O>,
    pub drive: Drive,
    keystrokes: VecDeque<u8>,
    nmi_line: bool,
}

impl<O: Observer> Machine<O> {
    pub fn new(roms: Roms, observer: O) -> Machine<O> {
        let mut machine = Machine {
            cpu: Cpu::default(),
            system: System {
                ram: Box::new([0; 0x10000]),
                vic: Vic::default(),
                observer,
                input: Input::default(),
                color: [0; 0x400],
                roms,
                port: [0, 0],
                cia1: Cia::default(),
                cia2: Cia::default(),
                sid: [0; 0x20],
                noise: 1,
                cycles: 0,
                stalled: 0,
                irq_cycles: 0,
            },
            drive: Drive::default(),
            keystrokes: VecDeque::new(),
            nmi_line: false,
        };
        machine.cpu.reset(&mut machine.system);
        machine
    }

    /// Tippt Text über den Tastaturpuffer des KERNAL, sobald BASIC bereit ist.
    pub fn type_text(&mut self, text: &str) {
        self.keystrokes.extend(text.bytes().map(|c| if c == b'\n' { b'\r' } else { c }));
    }

    /// Läuft bis zum Ende des aktuellen Bildes.
    pub fn run_frame(&mut self) -> FrameLog {
        self.feed_keystrokes();
        loop {
            self.step();
            if let Some(log) = self.system.vic.take_finished() {
                return log;
            }
        }
    }

    pub fn step(&mut self) {
        let nmi = self.system.cia2.irq();
        if nmi && !self.nmi_line {
            self.nmi_line = true;
            self.system.observer.interrupt();
            self.cpu.nmi(&mut self.system);
            return;
        }
        self.nmi_line = nmi;
        // Die CPU erkennt einen IRQ nur, wenn er mindestens zwei Takte ansteht.
        if self.system.irq_cycles >= 2 && !self.cpu.irq_masked() {
            self.system.observer.interrupt();
            self.cpu.irq(&mut self.system);
            return;
        }
        if self.system.kernal_visible() && self.serial_bus() {
            return;
        }
        let pc = usize::from(self.cpu.pc);
        let opcode = match pc {
            0xA000..=0xBFFF if self.system.banks() & 3 == 3 => self.system.roms.basic[pc & 0x1FFF],
            0xE000..=0xFFFF if self.system.kernal_visible() => self.system.roms.kernal[pc & 0x1FFF],
            _ => self.system.ram[pc],
        };
        self.system.observer.instruction(&self.cpu, opcode);
        let (cycles, stalled) = (self.system.cycles, self.system.stalled);
        self.cpu.step(&mut self.system);
        let waited = self.system.stalled - stalled;
        let cycles = (self.system.cycles - cycles - waited) as u32;
        self.system.observer.finished(&self.cpu, cycles);
    }

    fn feed_keystrokes(&mut self) {
        const COUNT: usize = 0xC6;
        const BUFFER: usize = 0x0277;
        // $E5CD: Der Bildschirmeditor wartet auf eine Taste.
        let waiting = (0xE5CD..=0xE5D5).contains(&self.cpu.pc);
        if waiting && self.system.ram[COUNT] == 0 {
            let count = self.keystrokes.len().min(10);
            for (slot, key) in self.keystrokes.drain(..count).enumerate() {
                self.system.ram[BUFFER + slot] = key;
            }
            self.system.ram[COUNT] = count as u8;
        }
    }

    /// Ersetzt die Bitübertragung des KERNAL durch das virtuelle Laufwerk.
    fn serial_bus(&mut self) -> bool {
        const BYTE_TO_SEND: usize = 0x95;
        const STATUS: usize = 0x90;
        /// `CLI; RTS`
        const DONE: u16 = 0xEDAB;
        /// „Gerät nicht vorhanden“
        const MISSING: u16 = 0xEDAD;
        let byte = self.system.ram[BYTE_TO_SEND];
        let mut next = DONE;
        match self.cpu.pc {
            0xED24 | 0xED37 => {
                if !self.drive.attention(byte) {
                    next = MISSING;
                }
            }
            0xED41 => self.drive.send(byte),
            0xEE14 => {
                let (byte, status) = self.drive.receive();
                self.system.ram[STATUS] |= status;
                self.cpu.a = byte;
            }
            // Warten auf die Taktleitung: Der Partner ist immer bereit.
            0xEEA9 => {
                self.cpu.a = 1;
                self.cpu.flags &= !NEGATIVE;
            }
            _ => return false,
        }
        self.cpu.flags &= !(CARRY | ZERO);
        self.cpu.pc = next;
        true
    }
}
