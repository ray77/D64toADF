# A64 und D642ADF – C64-Spiele für den Amiga 500

**Projektbrief für Claude Ultracode · Rust · macOS und Windows**

> Ich öffne auf dem Mac oder PC eine D64 und wähle, wie ich das Spiel auf dem Amiga nutzen möchte. Für meine Spielesammlung erstelle ich eine A64-Datei. Für eine eigenständig bootende Spiel-Diskette wähle ich D642ADF. In beiden Fällen ist der Zielrechner ein originaler Amiga 500 mit insgesamt 512 KiB RAM.

## 1. Ein Programm mit zwei Ausgabewegen

| Merkmal | A64-Datei für den Player | D642ADF – direkt bootfähiges Spiel |
|---|---|---|
| Eingabe auf dem Mac oder PC | `Spiel.d64` | `Spiel.d64` |
| Ergebnis | `Spiel.a64` | `Spiel.adf` |
| Arbeit auf dem Mac oder PC | Analysieren, optimieren, vorübersetzen und für den gemeinsamen Player aufbereiten | Das vollständige Spiel übersetzen, alle benötigten Amiga-Routinen einbinden, Daten aufbereiten und die Bootdiskette erzeugen |
| Start auf dem A500 | Datei im A64-Player auswählen | Diskette einlegen und booten |
| Kompilierung auf dem A500 | Vorkompilierung ins Chip-RAM beim Start, bei Bedarf auch für später veränderten Code | **Keine. Die gesamte Übersetzung erfolgt auf dem Mac oder PC.** |
| A64-Player erforderlich | Ja, ein gemeinsamer Player für viele Spiele | Nein, das Spiel startet eigenständig |
| Typischer Einsatz | Mehrere A64-Spiele auf einer Diskette | Eine direkt startende Amiga-Fassung eines Spiels |

Die Original-D64 wird in beiden Fällen nur auf dem Mac oder PC benötigt. Der Amiga kommt nach der Konvertierung ohne Verbindung zum Entwicklungsrechner aus.

## 2. Unveränderliche Zielvorgaben

| Merkmal | Vorgabe |
|---|---|
| Rechner | Originaler PAL-Amiga 500 mit OCS und Motorola 68000 bei rund 7,09 MHz |
| Gesamter Arbeitsspeicher | **512 KiB Chip-RAM, also 524.288 Bytes** |
| Speichererweiterungen | **0 KiB Slow RAM und 0 KiB Fast RAM** |
| Laufwerk | Das interne Diskettenlaufwerk `DF0:` genügt |
| Vorbereitung im A64-Modus | Rund zehn Sekunden für die einmalige Kompilierung beim Start sind akzeptabel |
| Start im D642ADF-Modus | Nur Booten, Laden und Initialisieren des fertigen Spiels. Kein Compiler und kein JIT auf dem A500 |
| Spielgeschwindigkeit | **100 % des PAL-C64-Originals**, auch in den anspruchsvollsten Szenen |
| Betrieb | Der Mac oder PC kann während des Spielens ausgeschaltet sein |

Native 68000-Routinen und die Emulation einzelner Hardwarefunktionen dürfen kombiniert werden. Für D642ADF müssen sämtliche benötigten Routinen bereits auf dem Host fertig erzeugt sein. Entscheidend ist, dass das vollständige Spiel mit seiner Steuerung, Grafik, Musik, seinen Soundeffekten und allen benötigten Nachladevorgängen funktioniert.

## 3. Umsetzung in Rust

**Rust ist die verbindliche Implementierungssprache für die Desktop-Anwendung, den Recompiler und beide Exportwege.** Nutze eine gemeinsame Codebasis für macOS und Windows. Für die grafische Oberfläche bietet sich egui mit eframe an. Die konkrete GUI-Bibliothek ist ein Vorschlag.

- Teile die Rust-Anwendung in D64-Leser, 6510-Analyse, Optimierung, 68000-Codegenerator, Datenaufbereitung und die beiden Exporte auf. Die Oberfläche ruft denselben Kern für beide Ausgabewege auf.
- Halte die gemeinsame interne Darstellung unabhängig vom A64-Dateiformat. D642ADF kann direkt aus den Analyseergebnissen eine vollständige Amiga-Fassung erzeugen. Der Anwender muss keine A64-Zwischendatei erstellen.
- Der erzeugte Maschinencode muss auf dem originalen Motorola 68000 laufen. Prüfe für den A64-Player und die kleinen Amiga-Laufzeitroutinen Rust ohne Standardbibliothek (`no_std`) auf tatsächliche 68000-Kompatibilität, Codegröße und Laufzeit. Dokumentiere bei Bedarf gezielt eingesetzte 68000-Assemblerteile. Auf dem A500 wird keine Rust-Entwicklungsumgebung benötigt.

## 4. Die Oberfläche auf dem Mac oder PC

Die grafische Oberfläche soll ohne technische Vorkenntnisse bedienbar sein.

1. **D64 öffnen** oder die Datei ins Fenster ziehen.
2. **Spiel auswählen**, falls die Diskette mehrere unabhängige Spiele enthält. Bei einem eindeutigen Spiel entfällt dieser Schritt.
3. **A64 für den Player** oder **D642ADF – bootfähige Diskette** wählen.
4. **Erstellen** anklicken und die fertige Datei speichern. Die Dateiendung ergibt sich aus der Auswahl.

Der Recompiler ermittelt selbstständig, welche Dateien, Lader, Programmteile und Daten zusammengehören. Er übernimmt möglichst viel der aufwendigen Analyse und Optimierung. Der Anwender muss weder Einsprungadressen eingeben noch Assemblercode bearbeiten. Kann der Recompiler eine benötigte Routine nicht übersetzen, nennt er den konkreten Grund und den betroffenen Spielabschnitt, soweit bekannt.

## 5. A64 – eine Datei pro Spiel

A64 ist der Arbeitsname für ein eigenes, auf den Amiga 500 zugeschnittenes Spieleformat. Eine A64-Datei enthält die für **dieses Spiel** benötigten Bestandteile. Die genaue binäre Anordnung bleibt zunächst offen.

| Inhalt | Verwendung auf dem Amiga |
|---|---|
| Spielname, Formatversion und Startinformationen | Der Player kann das Spiel auflisten, die Kompatibilität prüfen und den Einstieg finden. |
| Analysierter 6510-Code | Bekannte Programmblöcke, Einsprünge und veränderliche Codebereiche sind bereits identifiziert. |
| Optimierter 68000-Code oder kompaktes Zwischenformat | Fertige Blöcke können direkt ausgeführt werden. Vorbereitete Blöcke kann der Player beim Laden ins RAM übersetzen. Beide Formen dürfen im selben Spiel vorkommen. |
| Vorverarbeitete Grafikdaten | Zeichensätze, Grafiken und Sprites liegen, wo sinnvoll, bereits in einer für den Amiga günstigen Darstellung vor. |
| SID-Informationen | Der Player erhält die benötigten Informationen und vorbereiteten Daten für Musik und Effekte über Paula. |
| Speicherbelegungsplan | Beschreibt die benötigten Speicherbereiche und wann sie wiederverwendet werden dürfen. |
| Sprungtabellen und Hardwarezuordnungen | Verbinden Programmblöcke mit ihren Zielen und den benötigten Diensten für Grafik, Ton, Eingaben und Zeitsteuerung. |
| Nachladedaten | Level, weitere Programmteile und Ressourcen lassen sich gezielt von Diskette laden. |

Der Player muss einzelne Teile der Datei lesen können. Dadurch kann ein Spiel mehr Daten auf Diskette enthalten, als gleichzeitig ins RAM passen. Die vollständige Analyse des Recompilers bleibt auf dem Mac oder PC, soweit der Player sie zur Ausführung nicht benötigt.

### Der gemeinsame A64-Player auf dem Amiga 500

1. **Öffnen.** Der Player zeigt die A64-Dateien auf der Diskette an. Der Spieler wählt einen Titel aus.
2. **Laden.** Der Player liest den Speicherplan und lädt die für den Start erforderlichen Programmteile, Daten und Dienste.
3. **Im Chip-RAM vorkompilieren.** Ein kleiner Codegenerator übersetzt vorbereitete Blöcke in ausführbaren 68000-Code und verbindet die Sprungziele. Bereits fertiger Maschinencode überspringt diesen Schritt.
4. **Speicher zurückgewinnen.** Der Player gibt entbehrliche Compilerteile, Zwischendaten und Arbeitsbereiche frei. Diesen Platz können anschließend Grafik, Audio oder Leveldaten belegen.
5. **Spielen.** Erst jetzt beginnt die Spielzeit. Später benötigte Daten lädt der Player bei Bedarf von Diskette nach.

**Die zehn Sekunden Vorlauf sind bewusst eingeplant.** Bekannte zeitkritische Routinen sollen vor dem ersten Spielbild fertig sein. Falls später veränderter oder nachgeladener Code einen kleinen Just-in-time-Compiler benötigt, muss dessen Speicherbedarf berücksichtigt werden. Sein erster Einsatz darf das Spiel nicht zum Stocken bringen.

### Nur benötigte Funktionen laden

Der Recompiler kennzeichnet, welche Dienste das gesamte Spiel benötigt. Der Player lädt sie selektiv. Verwendet ein Spiel in keinem Abschnitt Sprites, bleibt der Sprite-Renderer außerhalb des RAM. Tauchen Sprites erst in einem späteren Level auf, muss der Renderer rechtzeitig verfügbar sein. Der Startbildschirm allein reicht für diese Entscheidung nicht aus.

### Mehrere A64-Spiele auf einer Diskette

Eine bootfähige Amiga-Diskette könnte den A64-Player einmal sowie `Spiel_A.a64`, `Spiel_B.a64` und `Spiel_C.a64` enthalten, sofern genügend Platz vorhanden ist. Beim Booten erscheint die Spieleauswahl. Nur der ausgewählte Titel wird geladen. Die übrigen Spiele belegen währenddessen keinen Arbeitsspeicher für ihren Code oder ihre Spieldaten.

Der Nutzer kann so eine eigene Spielesammlung zusammenstellen. Bereits erzeugte A64-Dateien lassen sich auf eine andere kompatible Player-Diskette übernehmen, ohne die D64 erneut zu konvertieren.

## 6. D642ADF – die vollständige Konvertierung auf dem Mac oder PC

**D642ADF ist ein eigenständiger Direktexport.** Die fertige Diskette bootet ohne Spielauswahl unmittelbar in die Amiga-Fassung. Auch beim ersten Start und beim Nachladen eines Levels muss der A500 keinen Code übersetzen.

Der Rust-Recompiler erledigt auf dem Mac oder PC den vollständigen Build.

1. Das gewählte Spiel einschließlich Startprogramm, Lader, Codevarianten und benötigter Nachladedaten analysieren.
2. Alle erforderlichen Programmteile in ausführbaren 68000-Code übersetzen. Bekannte Varianten von selbstmodifizierendem oder nachgeladenem Code vorab erzeugen und die Auswahl der passenden Variante vorbereiten.
3. Die für dieses Spiel benötigten Routinen für Grafik, Ton, Zeitsteuerung, Eingaben und Nachladen fest einbinden. Daten für den Amiga aufbereiten und den Speicherplan festlegen.
4. Bootblock, Lader, Spielcode und Ressourcen zu einer eigenständig bootfähigen DD-ADF mit 901.120 Bytes zusammenstellen. Prüfsumme, Sektorbelegung und Ladegrenzen kontrollieren. Falls ein einzelnes Abbild zu klein ist, den Platzbedarf melden und gegebenenfalls einen Diskettensatz vorsehen.
5. Das fertige Abbild als `Spiel.adf` speichern. Beim Start lädt der A500 die vorbereiteten Programmteile und initialisiert die Hardware. Auch spätere Level werden als fertig erzeugter Code und vorbereitete Daten geladen.

**Abgrenzung zur A64-Sammlung.** Eine ADF mit dem universellen A64-Player und einer oder mehreren A64-Dateien ist eine Player-Diskette. Bei D642ADF enthält die ADF das fertig übersetzte Spiel mit seinem eigenen Lader. Ein automatischer Start des A64-Players mit einer eingebetteten A64-Datei erfüllt diese Anforderung nicht.

Kann der Recompiler eine erst zur Laufzeit entstehende Routine noch nicht vorab abbilden, muss er für D642ADF den Grund nennen. Die App darf den A64-Modus anbieten, wenn dieser den Fall unterstützt. Sie darf den gewählten Exportweg nicht stillschweigend wechseln.

## 7. Was Claude Ultracode nachweisen soll

Erzeuge aus derselben Test-D64 eine A64-Datei und über D642ADF eine direkt bootende Spiel-ADF. Vergleiche beide Ergebnisse mit dem PAL-C64-Original. Dokumentiere Startzeit, Speicherbedarf und Spieltempo für jeden Weg getrennt. Beide Exportoptionen bleiben für den Anwender verfügbar.

| Prüfung | Erforderlicher Nachweis |
|---|---|
| Desktop-App | Beide Exportwege funktionieren in der Rust-Oberfläche unter macOS und Windows ohne manuelle Compileraufrufe. |
| D642ADF | Die Spiel-ADF startet direkt von `DF0:` und lädt auch spätere Level ohne A64-Player, Zwischenformat-Übersetzer oder JIT. |
| Austauschbarkeit | Derselbe Player lädt mindestens zwei unabhängig konvertierte A64-Spiele ohne Änderung am Player. |
| Startzeit | Diskettenzugriffe, Entpacken, gegebenenfalls A64-Kompilierung und gesamte Zeit bis zur Spielbereitschaft getrennt ausweisen. Bei D642ADF muss die Kompilierzeit auf dem Amiga null sein. |
| Speicher | Höchste gleichzeitige Belegung beim Booten, während der Kompilierung, im Spiel und beim Levelwechsel messen. Auch vor der Freigabe des Compilers gilt die Grenze von 524.288 Bytes. |
| Spieltempo | Gleiche Eingabefolge auf PAL-C64 und A500 vergleichen. Bewegungen, Timer, Kollisionen und Audio dürfen auch bei Spitzenlast nicht zurückfallen. Spielzeit und Bildausgabe getrennt messen. Prüfe längere Läufe auf schleichende Zeitabweichungen. Keine Spielschritte oder Bilder auslassen, um Überlastung zu kaschieren. |
| Vollständigkeit | Start, Steuerung, anspruchsvollste Szenen, Nachladen, spätere Level und Neustart überprüfen. Den tatsächlich geprüften Umfang benennen. |
| Zielhardware | Zuerst mit exakt 512 KiB Chip-RAM und ausgeschalteten Erweiterungen im Emulator prüfen. Die endgültige Bestätigung erfolgt auf einem unveränderten Amiga 500. |

**Das Projekt ist erfolgreich, wenn beide Wege das Spiel auf dem unveränderten A500 in Originalgeschwindigkeit ausführen.** Bis zur Messung auf der Zielhardware bleibt das ein Entwicklungsziel.
