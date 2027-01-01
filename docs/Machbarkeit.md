# Machbarkeit: C64-Spiele auf dem Amiga 500 mit 512 KiB

Stand: 1. Januar 2027. Grundlage ist der [Projektbrief](../A64_Claude_Ultracode.md).

Die Lastzahlen stammen aus einem Rechenmodell, nicht aus Messungen auf dem A500. Das Modell berechnet alle Takte aus echten 6510- und 68000-Befehlslisten und lässt sich mit `cargo run -p budget` nachvollziehen. Annahmen ohne Tabelle stehen als benannte Konstanten in [`model.rs`](../crates/budget/src/model.rs). Eine Abweichung von rund ±30 % ist einzuplanen.

## Ergebnis

Beide Ausgabewege lassen sich bauen. Originaltempo ist für einen Teil der Spiele erreichbar, aber nicht für alle. Der Engpass ist die Rechenzeit. Speicher und Diskette reichen aus.

| Klasse | Spielprinzip | Last in der schwersten Szene | Urteil |
|---|---|---:|---|
| A | Feste Bildschirme, bis 8 Sprites | 51 % | Machbar mit 100 % Tempo |
| B | Scrolling, bis 8 Sprites | 86 % | Bedingt machbar, muss gemessen werden |
| C | Scrolling mit Sprite-Multiplexer | 136 % | Automatisch nicht mit 100 % Tempo |
| D | Animierter Vollbild-Zeichensatz, Parallaxe | 175 % | Nicht machbar |
| – | Taktgenaue VIC-Tricks (FLI, VSP, offener Seitenrand) | nicht berechnet | Automatisch nicht abbildbar |

Nach dem Spielprinzip gehören *Lode Runner* und *Bruce Lee* vermutlich zu A, *The Great Giana Sisters* zu B, *Armalyte* und *Katakis* zu C. *Mayhem in Monsterland* nutzt VSP. Keines dieser Spiele wurde bisher vermessen.

Drei Folgerungen bestimmen den Entwurf:

1. **Ein Interpreter scheidet aus.** Schon Klasse A käme auf 186 % Last.
2. **Eine Übersetzung Befehl für Befehl reicht nicht.** Sie landet bei 90 % für Klasse A und 145 % für Klasse B. Nötig ist ein Übersetzer, der Flags, Zeiger und Sprungziele analysiert.
3. **Die App muss vorher sagen, ob ein Spiel passt.** Dafür genügt ein Probelauf auf dem Mac oder PC, der dieselben Größen misst, mit denen dieses Modell rechnet.

## 1. Zeit pro Bild

| Größe | C64 (PAL) | Amiga 500 (PAL) |
|---|---:|---:|
| CPU-Takt | 985.249 Hz | 7.093.790 Hz |
| Takte pro Bild | 19.656 | 141.648 |
| Bildfrequenz | 50,125 Hz | 50,080 Hz |

Auf einen 6510-Takt kommen genau 7,2 Takte des 68000. Dem 6510 bleiben mit acht Sprites etwa 18.257 Takte pro Bild, den Rest beansprucht der VIC-II.

Die Bildfrequenzen sind nicht gleich. Läuft pro Amiga-Bild ein Spielschritt, ist das Spiel bei 312 Zeilen um 0,09 % zu langsam, also 3,2 Sekunden pro Stunde. Bei 313 Zeilen sind es 0,41 %.

## 2. Übersetzung des 6510-Codes

68000-Takte je 6510-Takt. Verfügbar sind 7,2, und davon müssen auch Grafik und Ton bezahlt werden.

| Baustein | direkt | mit Analyse |
|---|---:|---:|
| Objekte bewegen | 6,6 | 3,2 |
| Kachelzeile zeichnen | 10,2 | 2,7 |
| Speicherblock kopieren | 6,9 | 2,9 |
| Kollision prüfen | 10,4 | 3,5 |
| 16-Bit-Addition | 4,7 | 3,6 |
| Musikroutine, eine Stimme | 6,6 | 4,8 |
| Sprung über Tabelle | 9,6 | 2,7 |
| **Mittel** | **7,9** | **3,3** |
| Reiner Interpreter | 25,4 | |

Für die Lastrechnung kommen 35 % Zuschlag für Hardwarezugriffe, ausgelagerte Register und Blockübergänge hinzu. Der Planwert liegt damit bei 4,5. Ein voll ausgelasteter C64 belegt dann 58 % eines A500-Bildes, bevor ein einziges Pixel gezeichnet ist.

Der größte Gewinn kommt aus drei Analysen: ungenutzte Flags weglassen, Zeiger in der Zeropage als 68000-Adressen führen und Sprungtabellen vorab auflösen.

## 3. Grafik

| Aufgabe | Takte | Anteil am Bild |
|---|---:|---:|
| Zelle 8×8 per Blitter | 344 | 0,2 % |
| Zelle 8×8 per CPU | 512 | 0,4 % |
| Ganzer Bildschirm, 1.000 Zellen per Blitter | 344.000 | 243 % |
| Ein Sprite als Blitterobjekt | 3.352 | 2,4 % |
| Bild- und Farbspeicher mit dem Vorbild vergleichen | 14.000 | 9,9 % |

- **Farben.** Vier Bitplanes mit der festen C64-Palette decken alle Farbkombinationen ab. Vier Bitplanes bremsen die CPU in niedriger Auflösung nicht zusätzlich.
- **Sprites.** Ein C64-Sprite ist 24 Pixel breit und braucht zwei Amiga-Sprites zu je 16 Pixeln. Ein solches Paar teilt sich drei Farben, genau wie ein Multicolor-Sprite. Vier C64-Sprites passen so in die Hardware, die übrigen zeichnet der Blitter.
- **Scrolling.** Ein kompletter Neuaufbau kostet 2,4 Bilder. Die Laufzeit muss deshalb erkennen, dass der Bildinhalt nur verschoben wurde, die Bitplanes per Hardware scrollen und nur die neuen Zellen zeichnen.
- **Rastereffekte.** Farbwechsel und geteilte Bildschirme lassen sich in Copperlisten übersetzen.

Nicht im Modell enthalten sind Kollisionsregister des VIC-II, vergrößerte Sprites und digitalisierte Samples.

## 4. Ton

Paula hat vier Kanäle, der SID drei Stimmen. Dass ein 68000 die Umsetzung schafft, zeigt PlaySID. Das steuerbare SID-Filter fehlt Paula dagegen. Musik und Effekte werden erkennbar sein, aber nicht identisch. Für eine exakte Nachbildung fehlt die Rechenzeit.

## 5. Speicher und Diskette

Plan für ein Spiel mit 24 KiB 6510-Code und 128 Sprite-Bildern:

| Bereich | KiB |
|---|---:|
| Vektoren und Systembereich | 1,0 |
| C64-Speicherabbild | 64,0 |
| Übersetzter Spielcode, großzügig mit Faktor 3 | 72,0 |
| Laufzeit für Grafik, Ton und Laden | 28,0 |
| Zwei Bildspeicher und sauberer Hintergrund | 107,2 |
| Zwei Zeichensätze, blitterfertig | 32,0 |
| 128 Sprite-Bilder in beiden Formaten | 107,0 |
| Copper- und Spritelisten | 8,0 |
| Paula-Wellenformen | 12,0 |
| Spurpuffer für das Laufwerk | 13,0 |
| Stapel und Tabellen | 8,0 |
| **Summe** | **452,2** |
| Reserve bis 512 KiB | 59,8 |

Eine D64 enthält höchstens 168.656 Bytes an Dateien, eine ADF fasst 901.120 Bytes. Selbst fünffach vergrößerte Daten passen auf eine Diskette. Ein Diskettensatz wird nur bei C64-Spielen mit mehreren Diskettenseiten nötig.

Das Amiga-Laufwerk liefert höchstens 28 KB/s. 400 KiB zu laden dauert damit mindestens 14,5 Sekunden.

## 6. Warum die App das Spiel ausführen muss

Die Dateien einer D64 zu lesen reicht nicht. Veröffentlichte Spiele sind meist komprimiert, Schnelllader führen eigenen Code in der 1541 aus, und Programmteile verändern sich zur Laufzeit. Der eigentliche Spielcode existiert erst im Speicher des laufenden C64.

Dieselbe Erfahrung beschreibt das NES-Projekt *Jamulator*: Statische Übersetzung scheiterte daran, dass sich ein Spiel ohne Ausführung nicht vollständig disassemblieren lässt. Am Ende steckte doch ein Interpreter im erzeugten Programm.

Der Recompiler braucht deshalb einen eingebauten C64-Emulator. Dieser protokolliert ausgeführten Code, Sprungziele, Selbstmodifikation und Hardwarezugriffe. Das Protokoll liefert zugleich die Lastprognose und die Referenz für spätere Vergleiche.

Eine Lücke bleibt: Code, den der Probelauf nie erreicht, kennt der Recompiler nur aus statischer Analyse. Ob eine Übersetzung vollständig ist, lässt sich im Allgemeinen nicht beweisen.

## 7. Rust auf dem 68000

Das Rust-Ziel `m68k-unknown-none-elf` erzeugt mit `-C target-cpu=M68000` gültigen Code. Ohne diese Angabe entsteht Code für den 68010. Das Ziel hat Tier 3, also keine Garantien.

Stichprobe mit rustc 1.99.1, eine 8×8-Zelle zeichnen ([Quelltext](../experimente/rust-68000/cell.rs)):

| Fassung | Takte | Faktor |
|---|---:|---:|
| Assembler, ausgerollt | 512 | 1,0 |
| rustc, `opt-level=3` | 1.084 | 2,1 |
| Assembler, Schleife | 1.024 | 1,0 |
| rustc, `opt-level=s` | 2.560 | 2,5 |

Empfehlung: Menü, Dateisystem und Ladelogik dürfen Rust mit `no_std` sein. Zeichnen, Ton und Interrupts gehören in 68000-Assembler. Der Codegenerator des Recompilers kodiert 68000-Befehle selbst, damit Anwender keine Entwicklungswerkzeuge brauchen.

## 8. Anpassungen am Projektbrief

| Vorgabe | Problem | Vorschlag |
|---|---|---|
| 100 % Tempo auch in den schwersten Szenen | Klassen C und D überschreiten das Bildbudget | Zusage pro Spiel nach Lastprognose. Passt ein Spiel nicht, nennt die App Szene und Ursache. |
| Keine Zeitabweichung und keine ausgelassenen Bilder | Die Bildfrequenzen unterscheiden sich um 0,09 % | Abweichung bis 0,1 % zulassen |
| Gleiche Eingabefolge auf C64 und A500 | Viele Spiele gewinnen Zufall aus Rasterzeile, Timern oder SID-Rauschen | Diese Lesewerte im Probelauf aufzeichnen und im Vergleichstest einspielen |
| Vollautomatisch und trotzdem alle Level | Code späterer Level erscheint erst beim Spielen | Optionale Spielsitzung im eingebauten Emulator |
| D642ADF ohne Compiler und JIT | Vollständigkeit ist nicht beweisbar, unbekannter Code führt zum Absturz | **Offen:** kleiner 6510-Interpreter als Notnetz oder Abbruch mit Meldung |
| A64 wird auf dem Amiga kompiliert | Kostet Speicher und einen zweiten Codegenerator, bringt aber kein Tempo | A64 zunächst nur mit fertigem, gepacktem 68000-Code. Der Brief erlaubt das bereits. |
| Musik und Effekte vollständig | Paula hat kein SID-Filter | „Erkennbar“ statt „identisch“ als Ziel |

Zwei weitere Punkte:

- **ROMs.** Der Export darf keine Teile der C64-ROMs enthalten. Genutzte KERNAL-Funktionen werden als eigene Amiga-Routinen nachgebaut.
- **Name.** „A64“ hieß bereits ein C64-Emulator für den Amiga von QuesTronix. Er enthielt 1994 sogar ein Werkzeug, das 6510- in 68000-Code umwandelte. Ein Testbericht bescheinigt ihm, auf 68000-Amigas nicht alle Programme brauchbar schnell auszuführen.

## 9. Empfohlener Weg

D642ADF kommt vor A64. Beide nutzen denselben Übersetzer und dieselbe Laufzeit, A64 ist danach vor allem eine andere Verpackung mit Player.

| Schritt | Ergebnis | Weiter, wenn |
|---|---|---|
| 1. Lastprognose | D64 einlesen, im eigenen Emulator ausführen, Klasse und Bildlast ausgeben | Prognosen für mehrere echte Spiele plausibel sind |
| 2. Übersetzer | Kleines eigenes Testspiel bootet als ADF mit 512 KiB im Emulator | höchstens 4,5 Takte je 6510-Takt gemessen sind |
| 3. Grafik und Ton | Ein Spiel der Klasse A läuft vollständig | 100 % Tempo im Emulator und auf einem echten A500 erreicht sind |
| 4. A64 und Player | Zwei Spiele laufen mit demselben Player | |
| 5. Oberfläche | App für macOS und Windows | |
| 6. Scroll-Erkennung | Erste Spiele der Klasse B | |

Als Referenz für den C64 eignet sich VICE, für den A500 vAmiga oder FS-UAE mit einem eigenen Kickstart-1.3-ROM.

## Quellen

- [68000-Befehlszeiten](https://wiki.neogeodev.org/index.php?title=68k_instructions_timings), NeoGeo Development Wiki
- [Blittergeschwindigkeit](https://amigadev.grimore.org/Hardware_Manual_guide/node012a.html), Amiga Hardware Reference Manual
- [Zeilen, Speicherfenster und DMA beim Amiga](https://git.applefritter.com/6502/CLK/wiki/Amiga-Graphics%3A-Fragments-of-Facts), Clock-Signal-Wiki
- [VIC-II-Timing](https://cebix.net/VIC-Article.txt), Christian Bauer
- [VSP und *Mayhem in Monsterland*](https://wiki.icomp.de/wiki/VSP-Fix), Wiki von individual Computers
- [Aufbau einer D64](https://www.c64-wiki.com/wiki/D64), C64-Wiki
- [Jamulator: NES-Spiele statisch übersetzen](https://andrewkelley.me/post/jamulator.html), Andrew Kelley
- [Testbericht zum A64 Package 3.0](https://www.math.uh.edu/~barrett/data/all/A64), 1994
- [playsid.library](https://github.com/koobo/playsid.library), enthält die ursprüngliche SID-Umsetzung für den 68000
- [Rust-Ziel `m68k-unknown-none-elf`](https://doc.rust-lang.org/nightly/rustc/platform-support/m68k-unknown-none-elf.html), rustc-Handbuch
