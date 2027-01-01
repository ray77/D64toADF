//! Virtuelles Laufwerk 8. Ersetzt die seriellen Routinen des KERNAL.
//!
//! Spiele mit eigenem Schnelllader für die 1541 funktionieren damit nicht.

use d64::{Disk, Entry};

pub const STATUS_END: u8 = 0x40;
const STATUS_MISSING: u8 = 0x42;

#[derive(Clone, Default)]
struct Channel {
    data: Vec<u8>,
    position: usize,
}

#[derive(Clone, Default)]
pub struct Drive {
    disks: Vec<Disk>,
    current: usize,
    channels: [Option<Channel>; 16],
    secondary: u8,
    name: Option<Vec<u8>>,
    /// Geladene und vergeblich gesuchte Dateien in der Reihenfolge des Zugriffs.
    pub log: Vec<String>,
    /// Befehle an den Kommandokanal, zum Beispiel Programmcode für die 1541.
    pub commands: Vec<Vec<u8>>,
}

impl Drive {
    /// Legt einen Diskettensatz bereit. Die erste Diskette ist eingelegt.
    pub fn insert(&mut self, disks: Vec<Disk>) {
        self.disks = disks;
        self.current = 0;
    }

    /// Wechselt zu einer anderen Diskette des Satzes, gezählt ab 0.
    pub fn change_disk(&mut self, index: usize) {
        self.current = index;
    }

    /// Byte unter ATN. Meldet, ob sich ein Gerät angesprochen fühlt.
    pub fn attention(&mut self, byte: u8) -> bool {
        match byte & 0xF0 {
            0x20 | 0x40 => return byte & 0x1F == 8,
            0x30 | 0x50 => {
                if let Some(name) = self.name.take() {
                    self.open(&name);
                }
            }
            0x60 => self.secondary = byte & 0x0F,
            0xE0 => self.channels[usize::from(byte & 0x0F)] = None,
            0xF0 => {
                self.secondary = byte & 0x0F;
                self.name = Some(Vec::new());
            }
            _ => {}
        }
        true
    }

    pub fn send(&mut self, byte: u8) {
        if let Some(name) = &mut self.name {
            name.push(byte);
        } else if self.secondary == 15 {
            match self.commands.last_mut() {
                Some(command) if command.last() != Some(&b'\r') => command.push(byte),
                _ => self.commands.push(vec![byte]),
            }
        }
    }

    /// Nächstes Byte des offenen Kanals und der Status dazu.
    pub fn receive(&mut self) -> (u8, u8) {
        let Some(channel) = &mut self.channels[usize::from(self.secondary)] else {
            return (0, STATUS_MISSING);
        };
        let Some(&byte) = channel.data.get(channel.position) else {
            return (0, STATUS_MISSING);
        };
        channel.position += 1;
        let last = channel.position == channel.data.len();
        (byte, if last { STATUS_END } else { 0 })
    }

    fn open(&mut self, name: &[u8]) {
        let channel = usize::from(self.secondary);
        if channel == 15 {
            if !name.is_empty() {
                self.commands.push(name.to_vec());
            }
            self.channels[15] = Some(Channel { data: b"00, OK,00,00\r".to_vec(), position: 0 });
            return;
        }
        let pattern = name.split(|&c| c == b',').next().unwrap_or_default();
        let pattern = match pattern.iter().position(|&c| c == b':') {
            Some(colon) => &pattern[colon + 1..],
            None => pattern,
        };
        let found = self.disks.get(self.current).and_then(|disk| read_file(disk, pattern));
        let text = d64::to_text(pattern);
        self.channels[channel] = found.map(|(entry, data)| {
            self.log.push(format!("{} ({} Bytes)", d64::to_text(&entry.name), data.len()));
            Channel { data, position: 0 }
        });
        if self.channels[channel].is_none() {
            self.log.push(format!("{text} nicht gefunden"));
        }
    }
}

fn read_file(disk: &Disk, pattern: &[u8]) -> Option<(Entry, Vec<u8>)> {
    let entry = disk.find(pattern).ok()??;
    let data = disk.read(&entry).ok()?;
    Some((entry, data))
}
