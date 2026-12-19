<p align="center">
  <img src="website/favicon.svg" width="96" alt="Syntax-Logo">
</p>

<h1 align="center">Syntax</h1>

<p align="center">
  <b>Der Code-Editor, der Fehler findet und deinen Code erklärt. Ganz ohne KI.</b><br>
  Zuerst für Rust, bald für Python, JavaScript und C#.
</p>

<p align="center">
  <a href="https://syntax-editor.app">syntax-editor.app</a> · <a href="README.md">English</a>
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
- Compilerfehler mit Code (z. B. `E0382`) bekommen eine deutsche Erklärung dazu, im Editor und in `syntax-check`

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

**Als MCP-Server** für Claude Code, Codex und andere MCP-Programme: `syntax-check --mcp` bietet die Werkzeuge `rust_check` (Projekt prüfen, wahlweise mit sicheren Korrekturen) und `rust_explain` (Zeilen erklären).

```text
claude mcp add syntax -s user -- C:\Pfad\zu\syntax-check.exe --mcp
```

Codex, in `~/.codex/config.toml`:

```toml
[mcp_servers.syntax]
command = "C:\\Pfad\\zu\\syntax-check.exe"
args = ["--mcp"]
```

## Selbst bauen

Du brauchst nur [Rust](https://rustup.rs). Clippy ist nicht nötig: Syntax prüft selbst **480 Stil-Regeln zu 272 Lints** von Clippy und Rust, auch über mehrere Zeilen, die meisten mit Korrektur per Klick: `.len() == 0` → `.is_empty()`, `== true`, `== None`, `if … { true } else { false }`, `.filter(…).next()` → `.find(…)`, `x + 0`, `x * -1` → `-x`, `std::u32::MAX` → `u32::MAX`, `3.14` → `PI`, `.unwrap_or_else(|| 0)` → `.unwrap_or(0)`, `.and_then(|x| Some(…))` → `.map(…)`, `match x { A => true, _ => false }` → `matches!`, `c >= 'a' && c <= 'z'` → `.is_ascii_lowercase()`, `println!("{}", x)` → `println!("{x}")`, `#[cfg(linux)]` → `#[cfg(target_os = "linux")]`, unnötiges `return`, `&String`/`&Vec` als Parameter, `let t = a; a = b; b = t;` → `std::mem::swap`, `let x; x = 5;` → `let x = 5;` und vieles mehr. Code mit `#[allow(clippy::…)]`, Makro-Code und der Rumpf von `macro_rules!` bleiben in Ruhe. Wer Clippy installiert hat, kann es in den Einstellungen zuschalten.

Die Gruppen sind dieselben wie im aktuellen Clippy. **Standard** ist immer an. **Streng** (`clippy::pedantic`), **Nursery** (`clippy::nursery`, noch nicht ausgereift) und **Einschränkungen** (`clippy::restriction`, z. B. „kein `unwrap()`“, „kein `println!`“) schaltest du in der `Cargo.toml` zu, genau wie bei Clippy:

```toml
[lints.clippy]
pedantic = "warn"      # alle strengen Regeln
unwrap_used = "warn"   # einzelne Einschränkung
len_zero = "allow"     # eine Regel ausschalten
```

`#![warn(clippy::…)]` und `#![allow(clippy::…)]` gehen auch: in `src/main.rs`/`src/lib.rs` für das ganze Projekt, oben in einer anderen Datei nur für diese Datei. Steht in der `Cargo.toml` eine `rust-version`, schlägt Syntax wie Clippy nichts vor, was es in dieser Rust-Version noch nicht gibt (z. B. `.is_some_and()` erst ab 1.70). Regeln, die sich widersprechen (`0u8` ↔ `0_u8`), schweigen, wenn beide nur über `restriction` an sind.

```sh
git clone https://github.com/Smokey-thc/syntax.git
cd syntax
cargo build --release
```

Danach liegen `syntax.exe` (der Editor) und `syntax-check.exe` in `target/release`.

Der Analysierer liest seine Datenbank (`methoden.json`, `syntax.json` und `index.json` mit den Fehlercode-Notizen daneben) aus `Dokumente\Rust Wissen Vault\_daten`. Den Ordner kannst du unter **Einstellungen › Analyse** ändern. Ohne Datenbank funktioniert alles außer den Erklärungen und der Autovervollständigung.

## Aufbau

| Datei | Inhalt |
|---|---|
| `src/main.rs` | Oberfläche: Editor, Seitenleisten, Einstellungen, Themes |
| `src/backend.rs` | Dateien, Terminal, `cargo check`, Git, Korrekturen, Ordner-Wächter |
| `src/analyse.rs` | Analysierer: Zeilen erklären, Meldungen übersetzen, Vorschläge |
| `src/neu.rs` | Neue Funktionen; ohne die Datei baut Syntax den alten Stand (`build.rs`) |
| `src/bin/syntax-check.rs` | Die kurze Fehlerliste für Menschen und KI |
| `website/` | Die Seite auf syntax-editor.app |

## Roadmap

**Fertig**
- [x] Editor mit Fehleranzeige in der Zeile und deutschen Meldungen
- [x] Analysierer mit Wissens-Datenbank, Erklär-Hinweise, Block-Zusammenfassung
- [x] Deutsche Erklärungen zu über 500 Fehlercodes aus dem Rust-Wissen-Vault
- [x] `syntax-check` für KI-Assistenten, mit `--fix` und `--erklaer datei:zeile`
- [x] Schlüsselwort-Erklärungen komplett auf Deutsch (`for`, `let`, `fn` …)
- [x] Eigene Stil-Prüfung mit 480 Regeln zu 272 Lints, auch über mehrere Zeilen, mit den Gruppen Standard/Streng/Nursery/Einschränkungen wie bei Clippy, inklusive `rust-version`. Clippy ist nicht mehr nötig
- [x] `--fix` repariert in mehreren Runden, der Code läuft danach unverändert weiter
- [x] Beheben per Klick, Neuladen bei Änderungen, Autovervollständigung
- [x] Einstellungen mit Farbschemas, Schriften, Tastenkürzeln, Sprache und GitHub
- [x] Website auf [syntax-editor.app](https://syntax-editor.app), mit Kategorie-Tabs auf dem Handy
- [x] Quellcode auf GitHub, Lizenz: nutzen ja, verkaufen nein
- [x] Stil-Regeln mit Typwissen: Vorschläge wie `.iter().count()` → `.len()` nur, wo der Typ in der Datei passt
- [x] Methoden-Erklärungen passend zum Typ (`HashMap::insert` statt `Vec::insert`)
- [x] Erklärung beim Drüberfahren mit der Maus
- [x] Vorschläge auch mit der Maus auswählen
- [x] Klammern und Anführungszeichen schließen sich automatisch (`()`, `[]`, `{}`, `""`)
- [x] Außerhalb gelöschte Dateien verschwinden aus Dateibaum und Tabs
- [x] Beheben für `let x: i32 = "5"` und Tipp bei Methode als Funktion
- [x] Eigener Code-Versteher (ohne Clippy und rust-analyzer): Regeln, die einen Typ brauchen, melden nur, wenn der Typ sicher feststeht
- [x] Typ beim Drüberfahren mit der Maus, wenn er sicher feststeht, auch bei `match`/`if` als Wert und std-Funktionen wie `fs::read_to_string`
- [x] Methoden-Texte passend zum sicheren Typ, auch bei Zahlen, `char` und `bool`

**Als Nächstes**
- [ ] `cargo fmt` beim Speichern und ein Test-Knopf für `cargo test`
- [ ] Umbenennen über mehrere Dateien hinweg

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
