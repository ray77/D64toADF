# D64toADF

C64-Spiele als Amiga-Fassung: Eine D64 wird auf dem Mac oder PC übersetzt und läuft danach auf einem unveränderten Amiga 500 (PAL, 512 KiB Chip-RAM, Laufwerk `DF0:`).

> **Stand: Lastprognose.** Es gibt noch keinen Konverter. Das Repository enthält die Machbarkeitsanalyse und ein Werkzeug, das ein C64-Spiel im eigenen Emulator ausführt und vorhersagt, wie schnell es auf dem Amiga 500 liefe.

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
| Scrolling, bis 8 Sprites | 88 % | Bedingt, muss gemessen werden |
| Scrolling mit Sprite-Multiplexer | 136 % | Automatisch nicht mit vollem Tempo |
| Animierter Vollbild-Zeichensatz, Parallaxe | 178 % | Nur mit zweitem Spielfeld |

Erster echter Testfall ist *Turrican*: In der Prognose erreichen die 13 gemessenen Levelanfänge zusammen 99,6 % des Originaltempos, wenn die Parallaxe auf ein zweites Spielfeld wandert und drei Bildspeicher schwere Bilder abfangen. Ohne das zweite Spielfeld fällt das schwerste Level auf 46 %. Auf einem echten A500 ist das noch nicht geprüft.

Herleitung, Risiken und Vorschläge zum weiteren Vorgehen: [Machbarkeitsanalyse](docs/Machbarkeit.md). Anforderungen: [Projektbrief](A64_Claude_Ultracode.md).

## Ausführen

Benötigt nur Rust ab Version 1.88, keine weiteren Abhängigkeiten.

Rechenmodell und Tests:

```bash
cargo run -p budget
cargo test
```

Lastprognose für ein Spiel:

```bash
cargo run --release -p prognose -- --roms ORDNER --drehbuch drehbuecher/turrican.txt SEITE1.d64 SEITE2.d64
```

`ORDNER` enthält die C64-ROMs mit den Dateinamen von VICE: `kernal-901227-03.bin`, `basic-901226-01.bin` und `chargen-901225-01.bin`. Ein Drehbuch steuert Joystick, Tasten und Diskettenwechsel und legt fest, welche Bilder gemessen werden. Das Format steht in [`script.rs`](crates/prognose/src/script.rs).

Die Prognose setzt Spiele voraus, die über das KERNAL laden. Schnelllader mit eigenem Code im Laufwerk laufen noch nicht. VSP und FLI meldet sie, bildet sie aber nicht ab.

## Aufbau

| Pfad | Inhalt |
|---|---|
| `A64_Claude_Ultracode.md` | Projektbrief |
| `docs/Machbarkeit.md` | Machbarkeitsanalyse mit Quellen |
| `crates/budget` | Rechenmodell für Takte, Bildlast und Speicher |
| `crates/d64` | Liest Verzeichnis und Dateien einer D64 |
| `crates/c64` | C64-Emulator, der jeden Befehl und jedes Bild protokolliert |
| `crates/prognose` | Lastprognose für echte Spiele |
| `drehbuecher` | Eingaben für reproduzierbare Messungen |
| `experimente/rust-68000` | Stichprobe: Was rustc für den 68000 erzeugt |

## Nächster Schritt

Ein kleines eigenes Testspiel übersetzen und als startfähige ADF auf einem emulierten A500 laufen lassen. Damit lassen sich die berechneten Takte zum ersten Mal nachmessen.

## Spiele, ROMs und Lizenz

Dieses Repository enthält keine Spiele und keine ROMs. `.gitignore` schließt die üblichen Abbildformate aus. Eine Lizenz ist noch nicht festgelegt.
