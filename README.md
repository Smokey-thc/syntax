<p align="center">
  <img src="website/favicon.svg" width="96" alt="Syntax-Logo">
</p>

<h1 align="center">Syntax</h1>

<p align="center">
  <b>Der Code-Editor, der Fehler findet und deinen Code erklärt. Ganz ohne KI.</b><br>
  Zuerst für Rust, bald für Python, JavaScript und C#.
</p>

<p align="center">
  <a href="https://syntax-editor.app">syntax-editor.app</a>
</p>

---

## Was ist Syntax?

Syntax ist ein schlichter, schneller Editor für Rust, gebaut mit [egui](https://github.com/emilk/egui). Er prüft deinen Code bei jedem Speichern und zeigt jeden Fehler genau dort, wo er passiert ist: Die Zeile wird rot, und daneben steht auf Deutsch, was falsch ist und wie du es behebst.

Der eingebaute Analysierer erklärt dir außerdem, was eine Zeile oder ein ganzer Block tut. Das macht er nicht mit KI, sondern mit einer Wissens-Datenbank von über 2800 Funktionen und Methoden aus der Rust-Standardbibliothek. Darum gibt er immer dieselbe nachvollziehbare Antwort.

## Funktionen

**Fehler finden und beheben**
- Fehler und Warnungen direkt in der Zeile, rot oder gelb hinterlegt, mit Lösungsvorschlag
- Fehlermeldungen von Rust und Clippy ins Deutsche übersetzt, z. B. „Variable `Name` sollte klein_mit_unterstrich heißen“
- 🔧 **Beheben** per Klick: Syntax setzt die Korrektur von Rust selbst ein, Umbenennungen gelten für die ganze Datei
- Fehler über mehrere Zeilen werden komplett markiert
- Merkt sofort, wenn Dateien von außen geändert werden (z. B. von einer KI), lädt sie neu und prüft erneut

**Code verstehen**
- Graue Erklär-Hinweise hinter der aktuellen Zeile. Die landen nie in deiner Datei.
- Block-Zusammenfassung in einem Satz: „Dieser Block liest Dateien, gibt etwas aus …“
- Autovervollständigung aus der Datenbank: `.pu` → `.push()` mit Erklärung

**Editor**
- Neue Dateien werden automatisch `.rs`, direkt im Dateibaum benannt
- `cargo check` oder Clippy beim Speichern, F5 startet das Programm
- Git: Änderungen ansehen, bereitstellen, committen, Push und Pull
- 21 Farbschemas, eigene Code- und Oberflächen-Schrift, alle Tastenkürzel änderbar
- Oberfläche auf Deutsch oder Englisch

## Für KI-Assistenten: `syntax-check`

Jedes KI-Modell, das Befehle ausführen kann, nutzt Syntax mit einem Befehl. Die KI muss keine Fehler mehr suchen: Syntax findet sie, sagt die Lösung und zeigt die betroffene Codezeile. Die KI repariert nur noch. Das spart viele Tokens.

```text
> syntax-check
src/main.rs:6:9 Warnung: Das `mut` ist hier unnötig | Lösung: `mut` löschen
    let mut Name = 5;
src/main.rs:1:4 Warnung: Funktion `Rechnen` sollte klein_mit_unterstrich heißen | Lösung: so schreiben: `rechnen`
    fn Rechnen(zahl: i32) -> i32 {
0 Fehler, 2 Warnungen.
```

Für denselben Code gibt der Compiler roh 26 Zeilen aus, `syntax-check` nur das Nötige.

```text
syntax-check [ordner] [--fix] [--en] [--clippy]

--fix      sichere Korrekturen selbst einsetzen, danach nur zeigen, was übrig ist
--en       Original-Meldungen auf Englisch
--clippy   zusätzlich Clippy nutzen (muss installiert sein)
```

Exit-Code: `0` keine Fehler, `1` Fehler gefunden, `2` Prüfen ging nicht.

**Code erklären lassen**, statt dass die KI Doku liest:

```text
> syntax-check --erklaer src/main.rs:4
src/main.rs:4  let text = fs::read_to_string("notizen.txt")?;
    let text: legt die Variable `text` an
    fs::read_to_string: Liest Dateiinhalt als String
    ?: gibt einen Fehler sofort an den Aufrufer weiter, sonst geht es mit dem Wert weiter
    "notizen.txt": Pfad: notizen.txt
```

Mit `datei:von-bis` kommt dazu ein Satz, was der ganze Block tut.

**So bringst du es deiner KI bei**, z. B. in `AGENTS.md`:

```text
Prüfe Rust-Code mit syntax-check. Such Fehler nicht selbst und lies keine
Dateien zur Fehlersuche. Behebe nur die gemeldeten Zeilen und starte
syntax-check erneut, bis "Keine Probleme." kommt.
```

## Selbst bauen

Du brauchst nur [Rust](https://rustup.rs). Clippy ist nicht nötig: Syntax prüft über 75 Stil-Regeln selbst, auch über mehrere Zeilen, die meisten mit Korrektur per Klick: `.len() == 0` → `.is_empty()`, `== true`, `== None`, `if … { true } else { false }`, `.filter(…).next()` → `.find(…)`, `.map(|x| *x)` → `.copied()`, `x = x + 1` → `x += 1`, `print!("…\n")` → `println!`, unnötiges `return`, `&String`/`&Vec`/`&Box` als Parameter, `P { x: x }` → `P { x }`, `x >= a && x < b` → `(a..b).contains(&x)`, `let x = …; x`, `else { if … }`, `match` mit nur einem Fall und mehr. Code mit `#[allow(clippy::…)]` und Makro-Code bleiben in Ruhe. Wer Clippy installiert hat, kann es in den Einstellungen zuschalten.

```sh
git clone https://github.com/Smokey-thc/syntax.git
cd syntax
cargo build --release
```

Danach liegen `syntax.exe` (der Editor) und `syntax-check.exe` in `target/release`.

Der Analysierer liest seine Datenbank (`methoden.json` und `syntax.json`) aus `Dokumente\Rust Wissen Vault\_daten`. Den Ordner kannst du unter **Einstellungen › Analyse** ändern. Ohne Datenbank funktioniert alles außer den Erklärungen und der Autovervollständigung.

## Aufbau

| Datei | Inhalt |
|---|---|
| `src/main.rs` | Oberfläche: Editor, Seitenleisten, Einstellungen, Themes |
| `src/backend.rs` | Dateien, Terminal, `cargo check`, Git, Korrekturen, Ordner-Wächter |
| `src/analyse.rs` | Analysierer: Zeilen erklären, Meldungen übersetzen, Vorschläge |
| `src/bin/syntax-check.rs` | Die kurze Fehlerliste für Menschen und KI |
| `website/` | Die Seite auf syntax-editor.app |

## Roadmap

**Fertig**
- [x] Editor mit Fehleranzeige in der Zeile und deutschen Meldungen
- [x] Analysierer mit Wissens-Datenbank, Erklär-Hinweise, Block-Zusammenfassung
- [x] `syntax-check` für KI-Assistenten, mit `--fix` und `--erklaer datei:zeile`
- [x] Schlüsselwort-Erklärungen komplett auf Deutsch (`for`, `let`, `fn` …)
- [x] Eigene Stil-Prüfung mit über 75 Regeln, auch über mehrere Zeilen, Clippy ist nicht mehr nötig
- [x] `--fix` repariert in mehreren Runden, der Code läuft danach unverändert weiter
- [x] Beheben per Klick, Neuladen bei Änderungen, Autovervollständigung
- [x] Einstellungen mit Farbschemas, Schriften, Tastenkürzeln, Sprache und GitHub
- [x] Website auf [syntax-editor.app](https://syntax-editor.app), mit Kategorie-Tabs auf dem Handy
- [x] Quellcode auf GitHub, Lizenz: nutzen ja, verkaufen nein

**Als Nächstes**
- [ ] Stil-Regeln mit Typwissen (z. B. `.iter().count()` → `.len()` nur, wo es `.len()` wirklich gibt)
- [ ] Datenbank-Texte schärfen, z. B. `.is_empty()` passend zum Typ statt immer „Vector“
- [ ] Erklärung beim Drüberfahren mit der Maus
- [ ] Vorschläge auch mit der Maus auswählen
- [ ] `cargo fmt` beim Speichern und ein Test-Knopf für `cargo test`
- [ ] Umbenennen über mehrere Dateien hinweg
- [ ] Gelöschte Dateien automatisch aus dem Dateibaum nehmen

**Später**
- [ ] Datenbank vom Server laden: `api.syntax-editor.app`
- [ ] Plugin-Store auf `plugins.syntax-editor.app`
- [ ] Unterstützung für **Python**, **JavaScript** und **C#**
- [ ] Download und Updates über die Website
- [ ] Impressum und Datenschutz für die Website

## Mitgemacht

Die Idee zu Syntax ist zusammen mit [@RaZeNMaster](https://github.com/RaZeNMaster) entstanden. Er baut damit sein eigenes Projekt, und das hier ist meins.

## Lizenz

Syntax steht unter der [PolyForm Noncommercial License 1.0.0](LICENSE.md).

- ✅ **Erlaubt:** Syntax kostenlos nutzen, den Code lesen, ändern und weitergeben, für private Projekte, zum Lernen, an Schulen und Unis und in gemeinnützigen Organisationen
- ❌ **Nicht erlaubt:** Syntax oder Teile davon kommerziell nutzen, also verkaufen, in bezahlte Produkte einbauen oder in einer Firma für Geld damit arbeiten
- Wer Syntax weitergibt, muss die Lizenz und den Copyright-Hinweis mitgeben

Für eine kommerzielle Nutzung frag einfach an.
