//! Fasst Messfenster zusammen und rechnet sie in A500-Last um.

use budget::clock::A500_FRAME;
use budget::model;
use c64::decode::decode;

use crate::cost::{CostTable, Facts};
use crate::screen::{Changes, Sprites};
use crate::trace::{FrameWork, Profile};

/// Annahme: Zuschlag für ausgelagerte Register und Blockübergänge. Hardwarezugriffe zählt
/// die Messung einzeln, deshalb ist er kleiner als `model::TRANSLATION_OVERHEAD`.
const BLOCK_OVERHEAD: f64 = 1.15;

pub struct Frame {
    pub work: FrameWork,
    /// Zellen, wenn jede Änderung neu gezeichnet wird.
    pub redrawn: u32,
    /// Änderungen, wenn animierte Zeichen auf einer eigenen Ebene liegen.
    pub layered: Changes,
    pub sprites: Sprites,
    pub raster_irqs: u32,
    pub late_badlines: u32,
}

/// Wie der Amiga animierte Zeichen darstellt.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Display {
    /// Jede geänderte Zelle wird neu gezeichnet.
    Cells,
    /// Animierte Zeichen liegen auf einem zweiten Spielfeld, das sich per Hardware bewegt.
    Layers,
}

impl Frame {
    /// Spielcode in Prozent eines A500-Bildes.
    fn game_load(&self) -> f64 {
        self.work.busy.cost as f64 * BLOCK_OVERHEAD / f64::from(A500_FRAME) * 100.0
    }

    /// Spielcode, Grafik und Dienste in Prozent eines A500-Bildes.
    fn load(&self, display: Display) -> f64 {
        let (cells, layer) = match display {
            Display::Cells => (self.redrawn, 0),
            Display::Layers => (self.layered.replaced, model::DUAL_PLAYFIELD),
        };
        let graphics = cells * model::cell_blitter() + model::screen_diff() + layer;
        let services = model::SOUND + model::FRAME_BASE + self.raster_irqs * model::RASTER_IRQ;
        let fixed = f64::from(graphics + self.sprites.cycles + services);
        self.game_load() + fixed / f64::from(A500_FRAME) * 100.0
    }

    /// Genutzter Anteil der 6510-Zeit in Prozent.
    fn c64_load(&self) -> f64 {
        let busy = self.work.busy.cycles as f64;
        busy / (busy + self.work.idle as f64).max(1.0) * 100.0
    }
}

pub struct Measurement {
    pub name: String,
    pub frames: Vec<Frame>,
}

/// Mittelwert, 95-Prozent-Wert und Höchstwert.
struct Spread([f64; 3]);

impl Spread {
    fn of(values: impl Iterator<Item = f64>) -> Spread {
        let mut values: Vec<f64> = values.collect();
        values.sort_by(f64::total_cmp);
        let Some(&highest) = values.last() else { return Spread([0.0; 3]) };
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        Spread([mean, values[(values.len() - 1) * 95 / 100], highest])
    }
}

impl std::fmt::Display for Spread {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [mean, high, highest] = self.0;
        write!(f, "{mean:.0} / {high:.0} / {highest:.0}")
    }
}

/// Tempo in Prozent des Originals bei `buffers` Bildspeichern.
///
/// Ein Bild beginnt erst, wenn ein Bildspeicher frei ist. Ein dritter Speicher fängt einzelne
/// schwere Bilder ab, hilft aber nicht gegen dauerhafte Überlast.
fn speed(loads: &[f64], buffers: usize) -> f64 {
    let mut shown: Vec<f64> = Vec::with_capacity(loads.len());
    let mut finished = 0.0;
    for (frame, load) in loads.iter().enumerate() {
        let free = frame.checked_sub(buffers - 1).map_or(0.0, |earlier| shown[earlier]);
        finished = f64::max(finished, free) + load / 100.0;
        let next = shown.last().map_or(0.0, |last| last + 1.0);
        shown.push(finished.ceil().max(next));
    }
    match shown[..] {
        [first, .., last] => (shown.len() - 1) as f64 / (last - first) * 100.0,
        _ => 100.0,
    }
}

/// Last und Tempo mit zwei und drei Bildspeichern als Tabellenzellen.
fn verdict(loads: &[f64]) -> String {
    let spread = Spread::of(loads.iter().copied());
    format!("{spread} | {:.1} / {:.1}", speed(loads, 2), speed(loads, 3))
}

fn loads(frames: &[&Frame], display: Display) -> Vec<f64> {
    frames.iter().map(|frame| frame.load(display)).collect()
}

/// Die Darstellung mit dem höheren Tempo, bei Gleichstand die mit weniger Last.
fn better(a: Vec<f64>, b: Vec<f64>) -> Vec<f64> {
    let rank = |loads: &[f64]| (speed(loads, 3), -loads.iter().sum::<f64>());
    if rank(&a) >= rank(&b) {
        a
    } else {
        b
    }
}

/// Alle Messfenster und die Gesamtzeile.
pub fn print(measurements: &[Measurement]) {
    let all: Vec<&Frame> = measurements.iter().flat_map(|m| &m.frames).collect();
    let single = measurements.iter().map(|m| (m.name.as_str(), m.frames.iter().collect()));
    let rows: Vec<(&str, Vec<&Frame>)> = single.chain([("**Gesamt**", all.clone())]).collect();

    println!("Dreierwerte: Mittel / 95 % der Bilder bleiben darunter / Maximum\n");
    println!(
        "| Abschnitt | C64-Last % | Zellen neu | Zellen animiert | Zeichen dafür | Sprites \
         | per Blitter |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|");
    for (name, frames) in &rows {
        let spread = |value: fn(&Frame) -> f64| Spread::of(frames.iter().map(|f| value(f)));
        println!(
            "| {name} | {} | {} | {} | {} | {} | {} |",
            spread(Frame::c64_load),
            spread(|f| f64::from(f.layered.replaced)),
            spread(|f| f64::from(f.layered.animated)),
            spread(|f| f64::from(f.layered.animated_characters())),
            spread(|f| f64::from(f.sprites.visible)),
            spread(|f| f64::from(f.sprites.blitted)),
        );
    }

    println!(
        "\nA500-Last in Prozent eines Bildes. Tempo in Prozent mit zwei / drei Bildspeichern.\n"
    );
    println!("| Abschnitt | nur Spielcode | Zellen einzeln | Tempo | zwei Ebenen | Tempo |");
    println!("|---|---:|---:|---:|---:|---:|");
    for (name, frames) in &rows {
        println!(
            "| {name} | {} | {} | {} |",
            Spread::of(frames.iter().map(|frame| frame.game_load())),
            verdict(&loads(frames, Display::Cells)),
            verdict(&loads(frames, Display::Layers)),
        );
    }

    let best: Vec<f64> = measurements
        .iter()
        .flat_map(|measurement| {
            let frames: Vec<&Frame> = measurement.frames.iter().collect();
            better(loads(&frames, Display::Cells), loads(&frames, Display::Layers))
        })
        .collect();
    println!("| **Bessere Wahl je Abschnitt** | | | | {} |", verdict(&best));
    let [a, b, c] = [1.1, 1.2, 1.3].map(|factor| {
        let heavier: Vec<f64> = best.iter().map(|load| load * factor).collect();
        speed(&heavier, 3)
    });
    println!("\nBei 10 / 20 / 30 % mehr Last als berechnet bleibt ein Tempo von {a:.1} / {b:.1} / {c:.1} %.");

    let sum = |value: fn(&Frame) -> i64| all.iter().map(|f| value(f)).sum::<i64>() as f64;
    let (cost, cycles) = (sum(|f| f.work.busy.cost), sum(|f| f.work.busy.cycles));
    println!("68000-Takte je genutztem 6510-Takt: {:.1}", cost * BLOCK_OVERHEAD / cycles.max(1.0));
    let hardware = sum(|f| f.work.busy.hardware) / cost.max(1.0) * 100.0;
    println!("Anteil der Hardwarezugriffe am Spielcode: {hardware:.0} %");

    let tricks = all.iter().filter(|frame| frame.late_badlines > 0).count();
    if tricks > 0 {
        println!("\nAchtung: {tricks} Bilder mit VSP oder FLI. Der Emulator bildet sie nicht ab.");
    }
}

/// Umfang der Übersetzung, teuerste Codebereiche und Warteschleifen.
pub fn print_code(profile: &Profile, facts: &[Facts], costs: &CostTable) {
    let (mut original, mut translated, mut instructions) = (0, 0, 0);
    let (mut operands, mut opcodes) = (0, 0);
    for (&opcode, &facts) in profile.opcodes.iter().zip(facts) {
        let Some(opcode) = opcode else { continue };
        instructions += 1;
        original += usize::from(decode(opcode).1.size());
        translated += costs.of(opcode, facts, false).bytes;
        operands += u32::from(facts.has(Facts::PATCHED_OPERAND));
        opcodes += u32::from(facts.has(Facts::PATCHED_OPCODE));
    }
    let cost: i64 = profile.costs.iter().sum();
    println!("\nAusgeführter Code: {instructions} Befehle, {original} Bytes");
    println!(
        "Übersetzt: {translated} Bytes, Faktor {:.1}",
        f64::from(translated) / original.max(1) as f64
    );
    println!("Zur Laufzeit verändert: {operands} Operanden, {opcodes} Befehle");

    const GAP: usize = 8;
    let mut blocks: Vec<(usize, usize, i64)> = Vec::new();
    for (address, &cost) in profile.costs.iter().enumerate().filter(|(_, &cost)| cost > 0) {
        match blocks.last_mut() {
            Some((_, end, sum)) if address - *end <= GAP => {
                *end = address;
                *sum += cost;
            }
            _ => blocks.push((address, address, cost)),
        }
    }
    blocks.sort_by_key(|&(_, _, cost)| -cost);
    println!("\n| Codebereich | Anteil am Spielcode |\n|---|---:|");
    for (start, end, part) in blocks.iter().take(12) {
        println!("| ${start:04X}–${end:04X} | {:.1} % |", percent(*part, cost));
    }

    let idle: i64 = profile.waits.iter().sum();
    let mut waits: Vec<(usize, i64)> = profile.waits.iter().copied().enumerate().collect();
    waits.sort_by_key(|&(_, cycles)| -cycles);
    println!("\n| Warteschleife | Anteil am Leerlauf |\n|---|---:|");
    for (start, cycles) in waits.iter().take(8).filter(|(_, cycles)| *cycles > 0) {
        println!("| ${start:04X} | {:.1} % |", percent(*cycles, idle));
    }
}

fn percent(part: i64, total: i64) -> f64 {
    part as f64 / total.max(1) as f64 * 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_third_buffer_absorbs_single_heavy_frames() {
        let light = [90.0; 50];
        assert_eq!((speed(&light, 2), speed(&light, 3)), (100.0, 100.0));
        let alternating = [106.0, 70.0].repeat(50);
        assert!((speed(&alternating, 2) - 67.0).abs() < 1.0);
        assert_eq!(speed(&alternating, 3), 100.0);
    }

    #[test]
    fn constant_overload_slows_the_game_down() {
        let heavy = [125.0; 400];
        assert!((speed(&heavy, 2) - 50.0).abs() < 1.0);
        assert!((speed(&heavy, 3) - 80.0).abs() < 1.0);
    }
}
