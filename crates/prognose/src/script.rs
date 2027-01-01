//! Eingaben nach Drehbuch: `<Bild> <Aktion>[+<Aktion>…] [<Dauer in Bildern>]`.
//!
//! Aktionen sind `hoch`, `runter`, `links`, `rechts`, `feuer` (Joystick in Port 2),
//! `taste:<Name>`, `diskette:<Nummer>` und `messen:<Name>`. Nur Bilder in einem Messfenster
//! gehen in die Prognose ein. Leerzeilen und Zeilen mit `#` zählen nicht.

use c64::machine::Input;

#[derive(Debug, PartialEq, Eq)]
struct Step {
    start: u32,
    end: u32,
    input: Input,
    disk: Option<usize>,
    measure: Option<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Script(Vec<Step>);

impl Script {
    pub fn parse(text: &str) -> Result<Script, String> {
        let lines = text.lines().enumerate().map(|(n, line)| (n + 1, line.trim()));
        lines
            .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
            .map(|(n, line)| step(line).map_err(|e| format!("Drehbuch, Zeile {n}: {e}")))
            .collect::<Result<_, _>>()
            .map(Script)
    }

    /// Alle Eingaben, die in diesem Bild gedrückt sind.
    pub fn at(&self, frame: u32) -> Input {
        let mut all = Input::default();
        for step in self.0.iter().filter(|step| (step.start..step.end).contains(&frame)) {
            merge(&mut all, &step.input);
        }
        all
    }

    /// Name des Messfensters, in dem dieses Bild liegt.
    pub fn measurement(&self, frame: u32) -> Option<&str> {
        let mut active = self.0.iter().filter(|step| (step.start..step.end).contains(&frame));
        active.find_map(|step| step.measure.as_deref())
    }

    /// Erstes Bild nach dem letzten Schritt.
    pub fn end(&self) -> u32 {
        self.0.iter().map(|step| step.end).max().unwrap_or(0)
    }

    /// Diskette, die zu Beginn dieses Bildes eingelegt wird, gezählt ab 0.
    pub fn disk_change(&self, frame: u32) -> Option<usize> {
        self.0.iter().filter(|step| step.start == frame).find_map(|step| step.disk)
    }
}

fn merge(all: &mut Input, more: &Input) {
    all.keys.iter_mut().zip(more.keys).for_each(|(a, b)| *a |= b);
    all.joysticks.iter_mut().zip(more.joysticks).for_each(|(a, b)| *a |= b);
}

fn step(line: &str) -> Result<Step, String> {
    let mut words = line.split_whitespace();
    let number = |word: &str| word.parse::<u32>().map_err(|_| format!("„{word}“ ist keine Zahl"));
    let start = number(words.next().unwrap_or_default())?;
    let actions = words.next().ok_or("Aktion fehlt")?;
    let duration = words.next().map_or(Ok(5), number)?;
    let mut input = Input::default();
    if let Some(disk) = actions.strip_prefix("diskette:") {
        let index = (number(disk)? as usize).checked_sub(1).ok_or("Disketten zählen ab 1")?;
        return Ok(Step { start, end: start, input, disk: Some(index), measure: None });
    }
    if let Some(name) = actions.strip_prefix("messen:") {
        let measure = Some(name.to_string());
        return Ok(Step { start, end: start + duration, input, disk: None, measure });
    }
    for name in actions.split('+') {
        merge(&mut input, &action(name).ok_or(format!("„{name}“ ist keine Aktion"))?);
    }
    Ok(Step { start, end: start + duration, input, disk: None, measure: None })
}

fn action(name: &str) -> Option<Input> {
    let mut input = Input::default();
    if let Some(key) = name.strip_prefix("taste:") {
        let (column, row) = key_position(key)?;
        input.keys[column] = 1 << row;
        return Some(input);
    }
    let bit = ["hoch", "runter", "links", "rechts", "feuer"].iter().position(|&n| n == name)?;
    input.joysticks[1] = 1 << bit;
    Some(input)
}

/// Platz einer Taste in der Tastaturmatrix als Spalte und Zeile.
fn key_position(name: &str) -> Option<(usize, usize)> {
    const MATRIX: [[&str; 8]; 8] = [
        ["entf", "return", "crsr-rechts", "f7", "f1", "f3", "f5", "crsr-runter"],
        ["3", "w", "a", "4", "z", "s", "e", "shift"],
        ["5", "r", "d", "6", "c", "f", "t", "x"],
        ["7", "y", "g", "8", "b", "h", "u", "v"],
        ["9", "i", "j", "0", "m", "k", "o", "n"],
        ["plus", "p", "l", "-", ".", ":", "@", ","],
        ["pfund", "*", ";", "home", "shift-rechts", "=", "pfeil-hoch", "/"],
        ["1", "pfeil-links", "ctrl", "2", "leer", "commodore", "q", "stop"],
    ];
    MATRIX.iter().enumerate().find_map(|(column, rows)| {
        rows.iter().position(|&key| key == name).map(|row| (column, row))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_steps_add_up() {
        let script = Script::parse("# Start\n10 rechts 20\n15 feuer+taste:leer 2\n").unwrap();
        assert_eq!(script.at(9), Input::default());
        assert_eq!(script.at(10).joysticks[1], 0b0_1000);
        assert_eq!(script.at(16).joysticks[1], 0b1_1000);
        assert_eq!(script.at(16).keys[7], 1 << 4);
        assert_eq!(script.at(17).keys[7], 0);
        assert_eq!(script.at(30), Input::default());
    }

    #[test]
    fn disks_change_once() {
        let script = Script::parse("40 diskette:2").unwrap();
        assert_eq!(script.disk_change(39), None);
        assert_eq!(script.disk_change(40), Some(1));
        assert_eq!(script.disk_change(41), None);
        assert!(Script::parse("40 diskette:0").is_err());
    }

    #[test]
    fn measurements_have_a_name_and_an_end() {
        let script = Script::parse("10 messen:Level-1 20").unwrap();
        assert_eq!(script.measurement(9), None);
        assert_eq!(script.measurement(29), Some("Level-1"));
        assert_eq!((script.measurement(30), script.end()), (None, 30));
    }

    #[test]
    fn mistakes_name_the_line() {
        let error = Script::parse("10 rechts\n20 springen").unwrap_err();
        assert_eq!(error, "Drehbuch, Zeile 2: „springen“ ist keine Aktion");
    }
}
