//! Führt ein C64-Spiel im Emulator aus und sagt voraus, wie stark es einen Amiga 500 auslastet.

mod cost;
mod picture;
mod report;
mod screen;
mod script;
mod trace;

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use c64::vic::{Cells, BLANK};
use c64::{Machine, Roms};
use cost::Facts;
use d64::Disk;
use report::{Frame, Measurement};
use screen::Changes;
use script::Script;
use trace::{Profile, Trace};

const USAGE: &str = "\
Aufruf: prognose --roms ORDNER [Optionen] SPIEL.d64 [WEITERE.d64 …]

  --roms ORDNER      C64-ROMs mit den Dateinamen von VICE
  --drehbuch DATEI   Eingaben und Messfenster
  --bilder ANZAHL    Laufzeit in Bildern zu 1/50 Sekunde (Vorgabe: Ende des Drehbuchs)
  --fotos ORDNER     Alle 50 Bilder ein Bildschirmfoto speichern
  --speicher DATEI   Die 64 KiB RAM am Ende des Laufs speichern";

#[derive(Default)]
struct Options {
    roms: PathBuf,
    disks: Vec<PathBuf>,
    script: Script,
    frames: u32,
    photos: Option<PathBuf>,
    memory: Option<PathBuf>,
}

fn parse_options() -> Result<Options, String> {
    let mut options = Options::default();
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let mut value = || arguments.next().ok_or(format!("{argument}: Wert fehlt"));
        match argument.as_str() {
            "--roms" => options.roms = value()?.into(),
            "--drehbuch" => {
                let path = value()?;
                let text = fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
                options.script = Script::parse(&text)?;
            }
            "--bilder" => {
                options.frames = value()?.parse().map_err(|_| "--bilder erwartet eine Zahl")?;
            }
            "--fotos" => options.photos = Some(value()?.into()),
            "--speicher" => options.memory = Some(value()?.into()),
            option if option.starts_with("--") => return Err(format!("{option} ist unbekannt")),
            _ => options.disks.push(argument.into()),
        }
    }
    if options.disks.is_empty() || options.roms.as_os_str().is_empty() {
        return Err(USAGE.to_string());
    }
    if options.frames == 0 {
        options.frames = options.script.end().max(1000);
    }
    Ok(options)
}

/// Das laufende Spiel samt den beiden zuletzt gezeigten Bildern.
#[derive(Clone)]
struct Session {
    machine: Machine<Trace>,
    shown: [Cells; 2],
    frame: u32,
}

/// Startpunkt eines Messfensters.
struct Window {
    name: String,
    start: Session,
}

impl Session {
    fn advance(&mut self, script: &Script) -> Result<Frame, String> {
        let machine = &mut self.machine;
        if let Some(disk) = script.disk_change(self.frame) {
            machine.drive.change_disk(disk);
        }
        machine.system.input = script.at(self.frame);
        let log = machine.run_frame();
        if machine.cpu.jammed {
            let (frame, pc) = (self.frame, machine.cpu.pc);
            return Err(format!("Bild {frame}: Programm bei ${pc:04X} abgestürzt"));
        }
        // Doppelpufferung: Der Amiga zeichnet in das vorletzte Bild.
        let before = &self.shown[0];
        let frame = Frame {
            work: machine.system.observer.take_frame(),
            redrawn: screen::changes(before, &log.cells, Changes::total).total(),
            layered: screen::changes(before, &log.cells, |changes| changes.replaced),
            sprites: screen::sprites(&log.sprites, log.narrow),
            raster_irqs: log.raster_irqs,
            late_badlines: log.late_badlines,
        };
        self.shown = [self.shown[1], log.cells];
        self.frame += 1;
        Ok(frame)
    }
}

/// Spielt das Drehbuch durch. Dabei sammelt die Beobachtung Fakten über den Code, und jedes
/// Messfenster hinterlässt einen Startpunkt.
fn play(options: &Options, mut session: Session) -> Result<(Session, Vec<Window>), String> {
    let mut windows: Vec<Window> = Vec::new();
    while session.frame < options.frames {
        let frame = session.frame;
        if let Some(name) = options.script.measurement(frame) {
            if windows.last().is_none_or(|last| last.name != name) {
                windows.push(Window { name: name.to_string(), start: session.clone() });
            }
        }
        session.advance(&options.script)?;
        if let Some(folder) = options.photos.as_ref().filter(|_| frame.is_multiple_of(50)) {
            let path = folder.join(format!("{frame:06}.bmp"));
            picture::save(&path, session.machine.system.vic.frame())
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok((session, windows))
}

/// Wiederholt ein Messfenster mit dem vollständigen Wissen über den Code.
fn measure(
    script: &Script,
    window: Window,
    facts: &[Facts],
) -> Result<(Measurement, Profile), String> {
    let Window { name, start: mut session } = window;
    session.machine.system.observer.adopt(facts);
    let mut frames = Vec::new();
    while script.measurement(session.frame) == Some(&name) {
        frames.push(session.advance(script)?);
    }
    Ok((Measurement { name, frames }, session.machine.system.observer.into_profile()))
}

fn run() -> Result<(), String> {
    let options = parse_options()?;
    let roms = Roms::load(&options.roms).map_err(|e| e.to_string())?;
    let mut disks = Vec::new();
    for path in &options.disks {
        let problem = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
        let bytes = fs::read(path).map_err(|e| problem(&e))?;
        disks.push(Disk::parse(bytes).map_err(|e| problem(&e))?);
    }
    let mut machine = Machine::new(roms, Trace::new());
    machine.drive.insert(disks);
    machine.type_text("LOAD\"*\",8,1\nRUN\n");
    let (session, windows) = play(&options, Session { machine, shown: [BLANK; 2], frame: 0 })?;

    let machine = &session.machine;
    if let Some(path) = &options.memory {
        fs::write(path, machine.system.ram.as_slice())
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    for line in &machine.drive.log {
        println!("Diskette: {line}");
    }
    for command in &machine.drive.commands {
        println!("Laufwerksbefehl: {}", d64::to_text(command));
    }
    if windows.is_empty() {
        println!("Keine Messung: Das Drehbuch enthält kein Messfenster („messen:<Name>“).");
        return Ok(());
    }

    // Die Messfenster sind unabhängig voneinander und laufen parallel.
    let facts = machine.system.observer.facts();
    let script = &options.script;
    let results = std::thread::scope(|scope| {
        let threads: Vec<_> = windows
            .into_iter()
            .map(|window| scope.spawn(move || measure(script, window, facts)))
            .collect();
        threads
            .into_iter()
            .map(|t| t.join().expect("Messung abgebrochen"))
            .collect::<Result<Vec<_>, _>>()
    })?;
    let mut profile = Profile::new();
    let mut measurements = Vec::new();
    for (measurement, more) in results {
        measurements.push(measurement);
        profile.merge(&more);
    }
    println!();
    report::print(&measurements);
    report::print_code(&profile, facts, &machine.system.observer.costs);
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
