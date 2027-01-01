//! Liest D64-Abbilder: Verzeichnis und Dateien einer 1541-Diskette.

use std::fmt;

const SECTOR_SIZE: usize = 256;
const DIRECTORY: (u8, u8) = (18, 1);

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// Die Dateigröße passt zu keinem D64-Format.
    Size(usize),
    /// Ein Verweis zeigt auf einen Sektor, den es nicht gibt.
    Sector { track: u8, sector: u8 },
    /// Eine Sektorkette läuft im Kreis.
    Loop,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Size(bytes) => write!(f, "{bytes} Bytes sind keine gültige D64-Größe"),
            Error::Sector { track, sector } => {
                write!(f, "Spur {track}, Sektor {sector} gibt es nicht")
            }
            Error::Loop => write!(f, "eine Sektorkette läuft im Kreis"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Deleted,
    Seq,
    Prg,
    Usr,
    Rel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Dateiname in PETSCII, ohne Füllzeichen.
    pub name: Vec<u8>,
    pub kind: FileKind,
    pub blocks: u16,
    start: (u8, u8),
}

#[derive(Clone)]
pub struct Disk {
    bytes: Vec<u8>,
    tracks: u8,
}

impl Disk {
    /// Nimmt Abbilder mit 35 oder 40 Spuren an, jeweils mit oder ohne Fehlertabelle.
    pub fn parse(bytes: Vec<u8>) -> Result<Disk, Error> {
        let tracks = [35, 40]
            .into_iter()
            .find(|&tracks| {
                let sectors = sectors_before(tracks + 1);
                bytes.len() == sectors * SECTOR_SIZE || bytes.len() == sectors * (SECTOR_SIZE + 1)
            })
            .ok_or(Error::Size(bytes.len()))?;
        Ok(Disk { bytes, tracks })
    }

    pub fn sector(&self, track: u8, sector: u8) -> Result<&[u8], Error> {
        if track == 0 || track > self.tracks || sector >= sectors_on(track) {
            return Err(Error::Sector { track, sector });
        }
        let start = (sectors_before(track) + usize::from(sector)) * SECTOR_SIZE;
        Ok(&self.bytes[start..start + SECTOR_SIZE])
    }

    pub fn directory(&self) -> Result<Vec<Entry>, Error> {
        let mut entries = Vec::new();
        for sector in self.chain(DIRECTORY)? {
            for slot in sector.as_chunks::<32>().0 {
                let kind = match slot[2] & 0x0F {
                    _ if slot[2] == 0 => continue,
                    1 => FileKind::Seq,
                    2 => FileKind::Prg,
                    3 => FileKind::Usr,
                    4 => FileKind::Rel,
                    _ => FileKind::Deleted,
                };
                let name = slot[5..21].split(|&c| c == 0xA0).next().unwrap_or_default();
                entries.push(Entry {
                    name: name.to_vec(),
                    kind,
                    blocks: u16::from_le_bytes([slot[30], slot[31]]),
                    start: (slot[3], slot[4]),
                });
            }
        }
        Ok(entries)
    }

    /// Sucht die erste passende Datei. `*` und `?` wirken wie bei der 1541.
    pub fn find(&self, pattern: &[u8]) -> Result<Option<Entry>, Error> {
        let entries = self.directory()?;
        Ok(entries
            .into_iter()
            .find(|entry| entry.kind != FileKind::Deleted && matches(pattern, &entry.name)))
    }

    pub fn read(&self, entry: &Entry) -> Result<Vec<u8>, Error> {
        let mut data = Vec::new();
        for sector in self.chain(entry.start)? {
            // Im letzten Sektor steht statt der Folgespur die Nummer des letzten Bytes.
            let end = if sector[0] == 0 { usize::from(sector[1]) + 1 } else { SECTOR_SIZE };
            data.extend_from_slice(&sector[2.min(end)..end]);
        }
        Ok(data)
    }

    fn chain(&self, start: (u8, u8)) -> Result<Vec<&[u8]>, Error> {
        let mut sectors = Vec::new();
        let (mut track, mut sector) = start;
        while track != 0 {
            if sectors.len() * SECTOR_SIZE > self.bytes.len() {
                return Err(Error::Loop);
            }
            let data = self.sector(track, sector)?;
            sectors.push(data);
            (track, sector) = (data[0], data[1]);
        }
        Ok(sectors)
    }
}

fn sectors_on(track: u8) -> u8 {
    match track {
        1..=17 => 21,
        18..=24 => 19,
        25..=30 => 18,
        _ => 17,
    }
}

fn sectors_before(track: u8) -> usize {
    (1..track).map(|t| usize::from(sectors_on(t))).sum()
}

fn matches(pattern: &[u8], name: &[u8]) -> bool {
    for (index, &wanted) in pattern.iter().enumerate() {
        match (wanted, name.get(index)) {
            (b'*', _) => return true,
            (b'?', Some(_)) => {}
            (_, Some(&found)) if found == wanted => {}
            _ => return false,
        }
    }
    pattern.len() == name.len()
}

/// PETSCII für die Anzeige. Zeichen ohne Entsprechung erscheinen als Punkt.
pub fn to_text(petscii: &[u8]) -> String {
    let letter = |c: u8| match c {
        0x20..=0x5B | 0x5D => char::from(c).to_ascii_lowercase(),
        0xC1..=0xDA => char::from(c - 0x80),
        _ => '.',
    };
    petscii.iter().map(|&c| letter(c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Diskette mit einer 300 Bytes langen Datei „SPIEL“ auf Spur 1.
    fn sample() -> Disk {
        let mut bytes = vec![0; 174_848];
        let directory = sectors_before(18) * SECTOR_SIZE + SECTOR_SIZE;
        bytes[directory..directory + 2].copy_from_slice(&[0, 0xFF]);
        bytes[directory + 2..directory + 5].copy_from_slice(&[0x82, 1, 0]);
        bytes[directory + 5..directory + 21].fill(0xA0);
        bytes[directory + 5..directory + 10].copy_from_slice(b"SPIEL");
        bytes[directory + 30] = 2;
        bytes[0..2].copy_from_slice(&[1, 1]);
        bytes[2..256].fill(7);
        bytes[256..258].copy_from_slice(&[0, 47]);
        bytes[258..304].fill(9);
        Disk::parse(bytes).unwrap()
    }

    #[test]
    fn lists_and_reads_a_file() {
        let disk = sample();
        let entry = disk.find(b"SPIEL").unwrap().unwrap();
        assert_eq!((entry.kind, entry.blocks), (FileKind::Prg, 2));
        let data = disk.read(&entry).unwrap();
        assert_eq!(data.len(), 254 + 46);
        assert_eq!((data[0], data[299]), (7, 9));
    }

    #[test]
    fn wildcards_follow_the_1541() {
        assert!(matches(b"*", b"SPIEL"));
        assert!(matches(b"SP*", b"SPIEL"));
        assert!(matches(b"?PIEL", b"SPIEL"));
        assert!(!matches(b"SPIE", b"SPIEL"));
        assert!(!matches(b"SPIELE", b"SPIEL"));
    }

    #[test]
    fn rejects_broken_images() {
        assert_eq!(Disk::parse(vec![0; 1000]).err(), Some(Error::Size(1000)));
        let disk = sample();
        assert_eq!(disk.sector(36, 0), Err(Error::Sector { track: 36, sector: 0 }));
        assert_eq!(disk.sector(18, 19), Err(Error::Sector { track: 18, sector: 19 }));
    }
}
