//! C64-Emulatorkern (PAL) für die Analyse von Spielen.
//!
//! Der Kern arbeitet taktgenau auf Ebene der Buszugriffe. Das Bild entsteht zeilenweise,
//! Registerwechsel mitten in einer Zeile wirken deshalb auf die ganze Zeile.

pub mod cia;
pub mod cpu;
pub mod decode;
pub mod drive;
pub mod machine;
pub mod vic;

pub use machine::{Machine, Observer, Roms};
