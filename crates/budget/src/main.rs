//! Gibt das Rechenmodell als Markdown aus.

use budget::clock::{a500_fps, c64_fps, c64_usable, A500_FRAME, A500_HZ, C64_FRAME, C64_HZ};
use budget::kernels::{interpreter_factor, mean_factor, KERNELS};
use budget::{m68k, model, mos6510};

fn main() {
    let optimized = mean_factor(|k| k.optimized);
    let direct = mean_factor(|k| k.direct);
    frame_timing();
    translation(optimized, direct);
    drawing();
    frame_load(optimized, direct);
    memory();
}

fn frame_timing() {
    println!("## Zeit pro Bild\n");
    println!("| Größe | C64 | Amiga 500 |\n|---|---:|---:|");
    println!(
        "| CPU-Takt | {} Hz | {} Hz |",
        de(C64_HZ, 0),
        de(A500_HZ, 0)
    );
    println!(
        "| Takte pro Bild | {} | {} |",
        de(C64_FRAME, 0),
        de(A500_FRAME, 0)
    );
    println!(
        "| Bildfrequenz | {} Hz | {} Hz |",
        de(c64_fps(), 3),
        de(a500_fps(312), 3)
    );
    let drift = |lines| (1.0 - a500_fps(lines) / c64_fps()) * 100.0;
    println!("\n- 68000-Takte je 6510-Takt: {}", de(A500_HZ / C64_HZ, 2));
    println!(
        "- Für den 6510 nutzbar mit 8 Sprites: {} Takte",
        de(c64_usable(1), 0)
    );
    for lines in [312, 313] {
        println!(
            "- Ein Spielschritt pro Bild bei {lines} Zeilen: {} % zu langsam, {} s pro Stunde",
            de(drift(lines), 2),
            de(drift(lines) * 36.0, 1)
        );
    }
}

fn translation(optimized: f64, direct: f64) {
    println!("\n## 68000-Takte je 6510-Takt\n");
    println!("| Baustein | 6510-Takte | direkt | mit Analyse | Codegröße mit Analyse |");
    println!("|---|---:|---:|---:|---:|");
    for kernel in KERNELS {
        let c64 = mos6510::listing(kernel.c64);
        let code = m68k::listing(kernel.optimized);
        println!(
            "| {} | {} | {} | {} | {} → {} Bytes |",
            kernel.name,
            c64.cycles,
            de(kernel.factor(kernel.direct), 1),
            de(kernel.factor(kernel.optimized), 1),
            c64.bytes,
            code.bytes
        );
    }
    println!(
        "| **Mittel** | | **{}** | **{}** | |",
        de(direct, 1),
        de(optimized, 1)
    );
    println!(
        "\n- Interpreter: {} Takte je 6510-Takt",
        de(interpreter_factor(), 1)
    );
}

fn drawing() {
    let rust = model::rust_cell();
    let cpu = model::cell_cpu().bus_cycles;
    println!("\n## Zeichnen\n");
    println!("| Aufgabe | Takte | Anteil am Bild |\n|---|---:|---:|");
    for (name, cycles) in [
        ("Zelle 8×8, Blitter", model::cell_blitter()),
        ("Zelle 8×8, CPU", cpu),
        ("1.000 Zellen, Blitter", 1_000 * model::cell_blitter()),
        ("Sprite als Blitterobjekt", model::blitter_object()),
        ("Bild- und Farbspeicher vergleichen", model::screen_diff()),
    ] {
        let share = f64::from(cycles) / f64::from(A500_FRAME) * 100.0;
        println!("| {name} | {} | {} % |", de(cycles, 0), de(share, 1));
    }
    println!("\n| Zelle 8×8 per CPU | Takte | Faktor |\n|---|---:|---:|");
    for (name, cycles, reference) in [
        ("Assembler, ausgerollt", cpu, cpu),
        ("rustc, opt-level=3", rust.speed.bus_cycles, cpu),
        (
            "Assembler, Schleife",
            rust.hand_loop.bus_cycles,
            rust.hand_loop.bus_cycles,
        ),
        (
            "rustc, opt-level=s",
            rust.size.bus_cycles,
            rust.hand_loop.bus_cycles,
        ),
    ] {
        println!(
            "| {name} | {} | {} |",
            de(cycles, 0),
            de(f64::from(cycles) / f64::from(reference), 1)
        );
    }
}

fn frame_load(optimized: f64, direct: f64) {
    println!("\n## Last in der anspruchsvollsten Szene, in Prozent eines A500-Bildes\n");
    println!("| Klasse | Spielprinzip | Interpreter | direkt | mit Analyse |");
    println!("|---|---|---:|---:|---:|");
    for scenario in model::SCENARIOS {
        let percent = |factor: f64| de(scenario.load(factor).percent(), 0);
        println!(
            "| {} | {} | {} | {} | {} |",
            scenario.class,
            scenario.description,
            percent(interpreter_factor()),
            percent(direct * model::TRANSLATION_OVERHEAD),
            percent(optimized * model::TRANSLATION_OVERHEAD)
        );
    }
    println!("\nAufteilung mit Analyse:\n");
    println!("| Klasse | Spielcode | Grafik | Ton | Verwaltung |\n|---|---:|---:|---:|---:|");
    for scenario in model::SCENARIOS {
        let load = scenario.load(optimized * model::TRANSLATION_OVERHEAD);
        println!(
            "| {} | {} | {} | {} | {} |",
            scenario.class,
            de(load.game_code, 0),
            de(load.graphics, 0),
            de(load.sound, 0),
            de(load.management, 0)
        );
    }
}

fn memory() {
    println!("\n## Speicherplan\n");
    println!("| Bereich | KiB |\n|---|---:|");
    let plan = model::memory_plan();
    for (name, bytes) in &plan {
        println!("| {name} | {} |", de(f64::from(*bytes) / 1024.0, 1));
    }
    let used: u32 = plan.iter().map(|(_, bytes)| bytes).sum();
    println!("| **Summe** | **{}** |", de(f64::from(used) / 1024.0, 1));
    println!(
        "| Reserve bis 512 KiB | {} |",
        de(f64::from(model::CHIP_RAM - used) / 1024.0, 1)
    );
}

/// Zahl mit Dezimalkomma und Tausenderpunkten.
fn de(value: impl Into<f64>, decimals: usize) -> String {
    let text = format!("{:.decimals$}", value.into());
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let (sign, digits) = whole
        .strip_prefix('-')
        .map_or(("", whole), |digits| ("-", digits));
    let groups: Vec<&str> = digits
        .as_bytes()
        .rchunks(3)
        .rev()
        .map(|group| std::str::from_utf8(group).expect("nur Ziffern"))
        .collect();
    let comma = if fraction.is_empty() { "" } else { "," };
    format!("{sign}{}{comma}{fraction}", groups.join("."))
}
