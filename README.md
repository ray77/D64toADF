# D64toADF

C64-Spiele als Amiga-Fassung: Eine D64 wird auf dem Mac oder PC übersetzt und läuft danach auf einem unveränderten Amiga 500 (PAL, 512 KiB Chip-RAM, Laufwerk `DF0:`).

> **Stand: Analyse.** Es gibt noch keinen Konverter. Das Repository enthält den Projektbrief, die Machbarkeitsanalyse und das Rechenmodell dahinter.

## Zwei Ausgabewege

| | D642ADF | A64 |
|---|---|---|
| Ergebnis | `Spiel.adf`, startet direkt beim Booten | `Spiel.a64` für einen gemeinsamen Player |
| Gedacht für | Ein Spiel pro Diskette | Mehrere Spiele auf einer Diskette |

## Was möglich ist

Berechnete Last in der schwersten Szene. Über 100 % läuft ein Spiel zu langsam.

| Spielprinzip | Last | Urteil |
|---|---:|---|
| Feste Bildschirme, bis 8 Sprites | 51 % | Machbar |
| Scrolling, bis 8 Sprites | 86 % | Bedingt, muss gemessen werden |
| Scrolling mit Sprite-Multiplexer | 136 % | Automatisch nicht mit vollem Tempo |
| Animierter Vollbild-Zeichensatz, Parallaxe | 175 % | Nicht machbar |

Herleitung, Risiken und Vorschläge zum weiteren Vorgehen: [Machbarkeitsanalyse](docs/Machbarkeit.md). Anforderungen: [Projektbrief](A64_Claude_Ultracode.md).

## Rechenmodell ausführen

Benötigt nur Rust, keine weiteren Abhängigkeiten.

```bash
cargo run -p budget
cargo test
```

## Aufbau

| Pfad | Inhalt |
|---|---|
| `A64_Claude_Ultracode.md` | Projektbrief |
| `docs/Machbarkeit.md` | Machbarkeitsanalyse mit Quellen |
| `crates/budget` | Rechenmodell für Takte, Bildlast und Speicher |
| `experimente/rust-68000` | Stichprobe: Was rustc für den 68000 erzeugt |

## Nächster Schritt

Eine Lastprognose für echte D64-Dateien: Spiel im eingebauten C64-Emulator ausführen, Rechenzeit und Bildänderungen messen und vorab sagen, ob es auf dem A500 mit vollem Tempo laufen kann.

## Spiele, ROMs und Lizenz

Dieses Repository enthält keine Spiele und keine ROMs. `.gitignore` schließt die üblichen Abbildformate aus. Eine Lizenz ist noch nicht festgelegt.
