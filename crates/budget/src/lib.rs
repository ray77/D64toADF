//! Rechenmodell: Was schafft ein unveränderter Amiga 500 pro Bild, wenn er ein C64-Spiel ausführt?
//!
//! Alle Taktzahlen entstehen aus Befehlslisten und den Tabellen der CPU-Handbücher.
//! Annahmen ohne Tabelle stehen als benannte Konstanten in [`model`].

pub mod clock;
pub mod kernels;
pub mod m68k;
pub mod model;
pub mod mos6510;

/// Zerlegt eine Assemblerzeile in Befehl, Operandentext und Kommentar.
/// Leere Zeilen und reine Marken ergeben `None`.
fn split_line(raw: &str) -> Option<(&str, &str, &str)> {
    let (code, comment) = raw.split_once(';').unwrap_or((raw, ""));
    let code = code.split_once(':').map_or(code, |(_, rest)| rest).trim();
    if code.is_empty() {
        return None;
    }
    let (head, tail) = code.split_once(char::is_whitespace).unwrap_or((code, ""));
    Some((head, tail.trim(), comment))
}

/// Ein Sprung mit diesem Kommentar zählt als nicht genommen.
const FALLS_THROUGH: &str = "fällt durch";
