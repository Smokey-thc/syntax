//! Der Analysierer: erklärt Codezeilen und Blöcke mit der Rust-Datenbank (_daten/*.json).
//! Reiner Code, keine KI: Muster erkennen, in der Datenbank nachschlagen, Sätze bauen.

use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

/// Ein Eintrag aus methoden.json, nur was wir anzeigen.
#[derive(Clone)]
struct Methode {
    typ: String,
    wirkung: String,
    kategorie: String,
}

/// Eine Erklärung zu einem Stück Code.
#[derive(Clone, PartialEq, Debug)]
pub struct Hinweis {
    pub code: String,      // z. B. "fs::write" oder ".push()"
    pub text: String,      // "schreibt Daten in eine Datei"
    pub kategorie: String, // aus der Datenbank, für die Zusammenfassung
}

#[derive(Default)]
pub struct Wissen {
    nach_pfad: HashMap<String, Methode>,      // "Vec::push", "fs::write"
    nach_name: HashMap<String, Vec<Methode>>, // "push" -> alle push-Methoden
    syntax: HashMap<String, String>,          // "for" / "?" -> Wirkung
    pub methoden: usize,
}

/// Typen, die beim Raten einer Methode zuerst zählen (".push()" ist meistens Vec::push)
const BELIEBT: &[&str] = &[
    "Vec", "String", "str", "Option", "Result", "HashMap", "Iterator", "slice", "File", "Path", "PathBuf", "HashSet",
    "char", "BTreeMap", "VecDeque", "Command", "Box", "Rc", "Arc",
];

/// Makros, die in der Datenbank nicht als Methode stehen
const MAKROS: &[(&str, &str, &str)] = &[
    ("println", "gibt Text mit Zeilenumbruch in der Konsole aus", "ausgabe"),
    ("print", "gibt Text in der Konsole aus", "ausgabe"),
    ("eprintln", "gibt eine Fehlermeldung in der Konsole aus", "ausgabe"),
    ("format", "baut einen Text (String) aus Platzhaltern", "formatieren"),
    ("write", "schreibt formatierten Text in ein Ziel", "ausgabe"),
    ("writeln", "schreibt formatierten Text mit Zeilenumbruch in ein Ziel", "ausgabe"),
    ("vec", "erstellt einen Vec mit diesen Elementen", "erstellen"),
    ("panic", "bricht das Programm mit einer Fehlermeldung ab", "fehlerbehandlung"),
    ("assert", "bricht ab, wenn die Bedingung falsch ist", "pruefen"),
    ("assert_eq", "bricht ab, wenn die zwei Werte verschieden sind", "pruefen"),
    ("todo", "Platzhalter: bricht ab, weil hier noch Code fehlt", "sonstiges"),
    ("unimplemented", "Platzhalter: bricht ab, weil das noch nicht gebaut ist", "sonstiges"),
    ("dbg", "gibt den Wert zum Debuggen aus und gibt ihn zurück", "ausgabe"),
    ("include_str", "bindet eine Datei beim Kompilieren als Text ein", "datei_lesen"),
];

/// Kategorie -> Teil eines Satzes für die Block-Zusammenfassung
const VERBEN: &[(&str, &str)] = &[
    ("datei_schreiben", "schreibt Dateien"),
    ("datei_lesen", "liest Dateien"),
    ("ordner", "arbeitet mit Ordnern"),
    ("pfad", "arbeitet mit Pfaden"),
    ("netzwerk", "nutzt das Netzwerk"),
    ("prozess", "startet oder steuert Programme"),
    ("thread", "nutzt Threads"),
    ("synchronisation", "synchronisiert Threads"),
    ("eingabe", "liest Eingaben"),
    ("ausgabe", "gibt etwas aus"),
    ("erstellen", "erstellt Werte"),
    ("hinzufuegen", "fügt Elemente hinzu"),
    ("entfernen", "entfernt Elemente"),
    ("aendern", "ändert Werte"),
    ("lesen", "liest Werte aus"),
    ("suchen", "sucht etwas"),
    ("sortieren", "sortiert"),
    ("vergleichen", "vergleicht Werte"),
    ("pruefen", "prüft Bedingungen"),
    ("iterieren", "geht Elemente durch"),
    ("zaehlen", "zählt"),
    ("umwandeln", "wandelt Werte um"),
    ("formatieren", "formatiert Text"),
    ("fehlerbehandlung", "behandelt Fehler"),
    ("mathe", "rechnet"),
    ("zeit", "misst oder wartet Zeit"),
    ("speicher", "verwaltet Speicher"),
];

/// Schlüsselwörter auf Deutsch, kurz und für Einsteiger.
const SCHLUESSELWOERTER: &[(&str, &str)] = &[
    ("as", "wandelt in einen anderen Typ um, z. B. i32 as f64, oder benennt beim Import um"),
    ("async", "macht die Funktion asynchron: sie liefert ein Future statt sofort zu laufen"),
    ("await", "wartet, bis das Future fertig ist"),
    ("break", "beendet die Schleife sofort"),
    ("const", "legt eine Konstante an, die sich nie ändert"),
    ("continue", "springt direkt zur nächsten Runde der Schleife"),
    ("crate", "steht für die Wurzel des eigenen Projekts"),
    ("dyn", "Trait-Objekt: welcher Typ genau dahintersteckt, zeigt sich erst beim Ausführen"),
    ("else", "läuft, wenn die if-Bedingung nicht stimmt"),
    ("enum", "legt einen Typ mit festen Varianten an"),
    ("extern", "bindet Code von außerhalb ein, z. B. Funktionen aus C"),
    ("false", "der Wahrheitswert falsch"),
    ("fn", "legt eine Funktion an"),
    ("for", "wiederholt den Block für jedes Element"),
    ("if", "führt den Block nur aus, wenn die Bedingung stimmt"),
    ("impl", "gibt einem Typ Methoden oder setzt einen Trait für ihn um"),
    ("in", "gehört zur for-Schleife: woher die Elemente kommen"),
    ("let", "legt eine Variable an"),
    ("loop", "wiederholt den Block endlos, bis break kommt"),
    ("match", "vergleicht einen Wert mit Mustern und nimmt den passenden Zweig"),
    ("mod", "legt ein Modul an"),
    ("move", "die Closure übernimmt alle Variablen, die sie benutzt"),
    ("mut", "macht die Variable veränderbar"),
    ("pub", "macht es von außen sichtbar"),
    ("ref", "bindet per Referenz, statt den Wert zu verschieben"),
    ("return", "verlässt die Funktion und gibt den Wert zurück"),
    ("Self", "der Typ, für den gerade impl geschrieben wird"),
    ("self", "das eigene Objekt in einer Methode"),
    ("static", "globale Variable, die das ganze Programm lang lebt"),
    ("struct", "legt einen eigenen Datentyp mit Feldern an"),
    ("super", "das übergeordnete Modul"),
    ("trait", "legt fest, welche Methoden ein Typ haben muss"),
    ("true", "der Wahrheitswert wahr"),
    ("type", "gibt einem Typ einen zweiten Namen"),
    ("union", "wie struct, aber alle Felder teilen sich denselben Speicher"),
    ("unsafe", "Code, bei dem Rust die Speichersicherheit nicht prüft"),
    ("use", "holt Namen aus anderen Modulen her"),
    ("where", "Bedingungen für generische Typen"),
    ("while", "wiederholt den Block, solange die Bedingung stimmt"),
    ("?", "gibt einen Fehler sofort an den Aufrufer weiter, sonst geht es mit dem Wert weiter"),
];

static PFAD_AUFRUF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([A-Za-z_]\w*(?:::[A-Za-z_]\w*)+)\s*(?:::<[^>]*>)?\s*\(").unwrap());
static METHODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.([a-z_]\w*)\s*(?:::<[^>]*>)?\s*\(").unwrap());
static MAKRO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b([a-z_]\w*)!\s*[(\[{]").unwrap());
static WORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[a-z]+\b").unwrap());

impl Wissen {
    /// Standard-Ordner der Datenbank: Dokumente\Rust Wissen Vault\_daten des angemeldeten Nutzers.
    pub fn standard_ordner() -> std::path::PathBuf {
        let home = std::env::var_os("USERPROFILE").map_or_else(|| ".".into(), std::path::PathBuf::from);
        home.join("Documents").join("Rust Wissen Vault").join("_daten")
    }

    /// Liest methoden.json und syntax.json aus dem Datenbank-Ordner.
    pub fn laden(dir: &Path) -> Result<Wissen, String> {
        let lies = |name: &str| -> Result<Value, String> {
            let text = std::fs::read_to_string(dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
            serde_json::from_str(&text).map_err(|e| format!("{name}: {e}"))
        };
        let mut w = Wissen::default();
        for m in lies("methoden.json")?.as_array().into_iter().flatten() {
            let (Some(id), Some(wirkung)) = (m["id"].as_str(), m["wirkung"].as_str()) else { continue };
            let teile: Vec<&str> = id.split("::").collect();
            let name = teile[teile.len() - 1];
            let mut kategorie = m["kategorie"].as_str().unwrap_or("sonstiges").to_owned();
            // Die Datenbank sortiert fs-Funktionen oft als "erstellen"; für die Zusammenfassung zählt die Datei
            if id.contains("fs::") || m["typ"] == "File" {
                let schreibt = ["write", "create", "remove", "rename", "copy", "set_len", "write_all"];
                kategorie = if schreibt.iter().any(|s| name.starts_with(s)) { "datei_schreiben" } else { "datei_lesen" }.into();
            }
            let methode = Methode { typ: m["typ"].as_str().unwrap_or("").to_owned(), wirkung: wirkung.to_owned(), kategorie };
            let kurz = teile[teile.len().saturating_sub(2)..].join("::");
            w.nach_pfad.entry(kurz).or_insert_with(|| methode.clone());
            w.nach_name.entry(name.to_owned()).or_default().push(methode);
            w.methoden += 1;
        }
        // Eigene deutsche Texte zuerst: die Datenbank hat für viele Schlüsselwörter nur das englische Original
        w.syntax.extend(SCHLUESSELWOERTER.iter().map(|(k, t)| (k.to_string(), t.to_string())));
        for s in lies("syntax.json")?.as_array().into_iter().flatten() {
            let (Some(z), Some(wirkung)) = (s["zeichen"].as_str(), s["wirkung"].as_str()) else { continue };
            w.syntax.entry(z.to_owned()).or_insert_with(|| wirkung.to_owned());
        }
        Ok(w)
    }

    fn methode(&self, name: &str) -> Option<&Methode> {
        let alle = self.nach_name.get(name)?;
        BELIEBT.iter().find_map(|typ| alle.iter().find(|m| m.typ == *typ)).or_else(|| alle.first())
    }

    /// Methoden, die mit `prefix` anfangen: (Name, Wirkung). Häufige Typen (Vec, String, …) und kurze Namen zuerst.
    pub fn vorschlaege(&self, prefix: &str, max: usize) -> Vec<(&str, &str)> {
        let mut names: Vec<&String> = self.nach_name.keys().filter(|n| n.starts_with(prefix) && n.as_str() != prefix).collect();
        let beliebt = |n: &str| self.nach_name[n].iter().any(|m| BELIEBT.contains(&m.typ.as_str()));
        names.sort_by_key(|n| (!beliebt(n), n.len(), n.as_str()));
        names.into_iter().take(max).filter_map(|n| Some((n.as_str(), self.methode(n)?.wirkung.as_str()))).collect()
    }

    /// Erklärt eine Zeile. Kommentare und Textinhalte werden nicht als Code gelesen.
    pub fn zeile(&self, line: &str) -> Vec<Hinweis> {
        let (code, texte) = ohne_text(line);
        let mut out = Vec::new();
        let mut add = |code: String, text: String, kat: &str| {
            if !out.iter().any(|h: &Hinweis| h.code == code) {
                out.push(Hinweis { code, text, kategorie: kat.to_owned() });
            }
        };
        let trimmed = code.trim_start().trim_start_matches("pub ").trim_start_matches("pub(crate) ");
        let erstes_wort = |prefix: &str| trimmed.strip_prefix(prefix).map(|r| ident(r.trim_start_matches("mut ")));
        if let Some(n) = erstes_wort("fn ").or_else(|| erstes_wort("async fn ")) {
            add(format!("fn {n}"), format!("definiert die Funktion `{n}`"), "sonstiges");
        } else if let Some(n) = erstes_wort("let ") {
            let was = if trimmed.starts_with("let mut ") { "veränderbare Variable" } else { "Variable" };
            add(format!("let {n}"), format!("legt die {was} `{n}` an"), "sonstiges");
        } else if let Some(rest) = trimmed.strip_prefix("use ") {
            let was = rest.trim_end_matches(';').trim();
            add("use".into(), format!("holt `{was}` in diesen Bereich"), "sonstiges");
        } else {
            for (kw, was) in [("struct ", "Datentyp (struct)"), ("enum ", "Auswahl-Typ (enum)"), ("trait ", "Trait"), ("mod ", "Modul"), ("const ", "Konstante"), ("static ", "globale Variable"), ("type ", "Typ-Alias")] {
                if let Some(n) = erstes_wort(kw) {
                    add(format!("{}{n}", kw), format!("definiert den {was} `{n}`"), "sonstiges");
                }
            }
            if let Some(rest) = trimmed.strip_prefix("impl") {
                let rest = rest.trim_start_matches(|c: char| c == '<' || c.is_whitespace());
                let ziel = rest.split(" for ").last().map(ident).unwrap_or_default();
                add("impl".into(), format!("baut Funktionen für `{ziel}`"), "sonstiges");
            }
        }
        for c in MAKRO.captures_iter(&code) {
            if let Some((name, text, kat)) = MAKROS.iter().find(|m| m.0 == &c[1]) {
                add(format!("{name}!"), (*text).into(), kat);
            }
        }
        for c in PFAD_AUFRUF.captures_iter(&code) {
            let teile: Vec<&str> = c[1].split("::").collect();
            let kurz = teile[teile.len() - 2..].join("::");
            if let Some(m) = self.nach_pfad.get(&kurz) {
                add(kurz, m.wirkung.clone(), &m.kategorie);
            }
        }
        for c in METHODE.captures_iter(&code) {
            if let Some(m) = self.methode(&c[1]) {
                add(format!(".{}()", &c[1]), m.wirkung.clone(), &m.kategorie);
            }
        }
        for w in WORT.find_iter(&code) {
            let kw = w.as_str();
            let eigen = ["fn", "let", "use", "pub", "mut", "struct", "enum", "trait", "mod", "const", "static", "type", "impl", "self", "true", "false", "in", "as", "crate", "super"];
            if eigen.contains(&kw) {
                continue;
            }
            if let Some(text) = self.syntax.get(kw) {
                add(kw.into(), text.clone(), "sonstiges");
            }
        }
        if code.contains('?') {
            if let Some(text) = self.syntax.get("?") {
                add("?".into(), text.clone(), "fehlerbehandlung");
            }
        }
        for t in texte.iter().filter(|t| sieht_aus_wie_pfad(t)) {
            add(format!("\"{t}\""), format!("Pfad: {t}"), "pfadtext");
        }
        out
    }

    /// Ein Satz für mehrere Zeilen: "Dieser Block schreibt Dateien und gibt etwas aus (Pfad: …)."
    pub fn block(&self, lines: &[&str]) -> Option<String> {
        let hinweise: Vec<Hinweis> = lines.iter().flat_map(|l| self.zeile(l)).collect();
        let verben: Vec<&str> =
            VERBEN.iter().filter(|(k, _)| hinweise.iter().any(|h| h.kategorie == *k)).map(|(_, v)| *v).take(4).collect();
        if verben.is_empty() {
            return None;
        }
        let mut satz = String::from("Dieser Block ");
        for (i, v) in verben.iter().enumerate() {
            if i > 0 {
                satz += if i == verben.len() - 1 { " und " } else { ", " };
            }
            satz += v;
        }
        let pfade: Vec<&str> = hinweise.iter().filter(|h| h.kategorie == "pfadtext").map(|h| h.code.as_str()).collect();
        if !pfade.is_empty() {
            satz += &format!(" (Pfad: {})", pfade.join(", "));
        }
        Some(satz + ".")
    }
}

/// Code ohne Kommentar und ohne Textinhalte, dazu die Textinhalte selbst.
fn ohne_text(line: &str) -> (String, Vec<String>) {
    let (mut code, mut texte, mut cur) = (String::new(), Vec::new(), None::<String>);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (&mut cur, c) {
            (Some(t), '\\') => {
                t.push(c);
                if let Some(n) = chars.next() {
                    t.push(n);
                }
            }
            (Some(_), '"') => {
                texte.push(cur.take().unwrap_or_default());
                code.push_str("\"\"");
            }
            (Some(t), _) => t.push(c),
            (None, '"') => cur = Some(String::new()),
            (None, '/') if chars.peek() == Some(&'/') => break,
            (None, _) => code.push(c),
        }
    }
    (code, texte)
}

fn ident(s: &str) -> String {
    s.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect()
}

fn sieht_aus_wie_pfad(t: &str) -> bool {
    let endung = [".txt", ".json", ".toml", ".rs", ".csv", ".log", ".png", ".exe", ".md"];
    t.len() > 2 && (t.contains(":\\") || t.contains(":/") || t.starts_with('/') || t.starts_with("./") || t.contains("Downloads") || endung.iter().any(|e| t.ends_with(e)))
}

/// Eigene Stil-Prüfung, damit Syntax ohne Clippy auskommt: die häufigsten Clippy-Regeln, Zeile für Zeile.
/// Meldungen auf Englisch wie bei Clippy, `deutsch()` übersetzt sie.
// shortcut: reine Text-Muster ohne Typwissen, darum nur eindeutige Fälle; für mehr Regeln Clippy zuschalten
/// Steht ein Ausdruck nach diesem Text für sich? Davor nur Anfang, Klammer, Komma, `=`, `&&`, Closure-Kopf `|x|` …
/// sonst bindet z. B. `a + b == None` oder `y | x.len() == 0` anders.
fn steht_frei(v: &str) -> bool {
    static CLOSURE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\|[^|]*\|$").unwrap());
    let ok = ["(", ",", "=", "{", ";", "&&", "||", "=>", "if", "while", "return", "assert!("];
    (v.is_empty() || ok.iter().any(|e| v.ends_with(e)) || CLOSURE.is_match(v)) && !v.ends_with("else")
}

pub fn stil(path: &str, text: &str) -> Vec<crate::backend::Problem> {
    static RETURN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\s*)return (.+);\s*$").unwrap());
    static GET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.get\([^()]*\)$").unwrap());
    static PTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r":\s*&(String|Vec<([^<>]+)>|Box<([^<>]+)>)").unwrap());

    let lines: Vec<&str> = text.split('\n').collect();
    let art = textarten(text);
    let indent = |l: &str| l.len() - l.trim_start().len();
    let mut out = Vec::new();
    let mut anfang = 0; // Byte, an dem die Zeile im ganzen Text beginnt
    // Besondere Blöcke: (Klammertiefe davor, Art) mit Art ALLOW = `#[allow(clippy::…)]`, TRAIT = Trait oder `impl … for`,
    // IMPL = anderes `impl`, KONST = `const fn`
    const ALLOW: usize = 0;
    const TRAIT: usize = 1;
    const IMPL: usize = 2;
    const KONST: usize = 3;
    static FN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bfn (\w+)").unwrap());
    let mut aktuelle_fn = String::new();
    let mut bloecke: Vec<(usize, usize)> = Vec::new();
    // je Zeile: Code ohne Kommentar, derselbe Code mit Leerzeichen statt String-Inhalt, stumm?
    let mut zeilen: Vec<(&str, String, bool)> = Vec::new();
    let (mut tiefe, mut warte) = (0usize, [false; 4]);
    for (n, line) in lines.iter().enumerate() {
        let art = &art[anfang..anfang + line.len()];
        anfang += line.len() + 1;
        // Code bis zum Kommentar; Treffer, die in einem String oder Zeichen anfangen, zählen nicht
        let code = &line[..art.iter().position(|&a| a == KOMMENTAR).unwrap_or(line.len())];
        let im_text = |b: usize| art.get(b).is_some_and(|&a| a != CODE);
        let ch = |b: usize| line[..b].chars().count();
        // Klammertiefe mitzählen, um zu wissen, wann ein Block mit `allow` oder ein Trait endet
        let t = code.trim_start();
        let zaehl = |z: u8| code.bytes().enumerate().filter(|&(i, b)| b == z && !im_text(i)).count();
        let nach = (tiefe + zaehl(b'{')).saturating_sub(zaehl(b'}'));
        let allow = t.starts_with("#[allow(") && t.contains("clippy::");
        // Makro-Code (`$x` in macro_rules!, `#x` in quote!) ist kein echtes Rust
        let makro = code.char_indices().any(|(i, c)| !im_text(i) && (c == '$' || c == '#' && code[i + 1..].starts_with(|d: char| d.is_alphanumeric() || d == '(' || d == '{')));
        let in_block = |art: usize| bloecke.iter().any(|b| b.1 == art);
        let stumm = makro || warte[ALLOW] || allow || in_block(ALLOW);
        let im_trait = in_block(TRAIT);
        let im_impl = im_trait || in_block(IMPL);
        // in `const fn` und `const X = …` gehen nur const-Methoden, `(a..b).contains()` ist keine
        let im_const = in_block(KONST) || t.starts_with("const ") || t.starts_with("static ") || t.starts_with("pub const ");
        if let Some(c) = FN.captures(code) {
            aktuelle_fn = c[1].to_owned();
        }
        if t.starts_with("#![allow(") && t.contains("clippy::") {
            bloecke.push((tiefe, ALLOW));
        }
        warte[ALLOW] |= allow;
        let kopf = t.trim_start_matches("pub(crate) ").trim_start_matches("pub ").trim_start_matches("unsafe ");
        let ist_impl = kopf.starts_with("impl ") || kopf.starts_with("impl<");
        warte[TRAIT] |= kopf.starts_with("trait ") || ist_impl && t.contains(" for ");
        warte[IMPL] |= ist_impl;
        warte[KONST] |= t.contains("const fn ");
        if nach > tiefe {
            for (art, w) in warte.iter().enumerate() {
                if *w {
                    bloecke.push((tiefe, art));
                }
            }
        }
        if nach > tiefe || !t.is_empty() && !t.starts_with("#[") && !t.starts_with("impl") && !t.starts_with("where") && (t.ends_with(';') || t.ends_with('}')) {
            warte = [false; 4];
        }
        bloecke.retain(|b| nach > b.0 || b.0 == 0 && nach == 0 && b.1 == ALLOW && t.starts_with("#!"));
        tiefe = nach;
        zeilen.push((code, code.char_indices().map(|(i, c)| if im_text(i) { ' ' } else { c }).collect(), stumm));
        if stumm {
            continue;
        }
        // Steht der Treffer für sich? Davor nur Anfang, Klammer, Komma, `=`, `&&` … sonst bindet z. B. `a + b == None` anders
        let frei = |b: usize| {
            let v = line[..b].trim_end();
            steht_frei(v)
        };
        let mut add = |a: usize, b: usize, msg: &str, help: String, neu: Option<String>, sure: bool| {
            out.push(meldung(path, (n, ch(a)), (n, ch(b)), msg, help, neu.map(|t| (t, sure))));
        };
        for r in REGELN.iter() {
            for c in r.re.captures_iter(code) {
                let m = c.get(0).unwrap();
                if im_text(m.start()) || r.merk.contains('!') && !frei(m.start()) {
                    continue;
                }
                // `x == false.into()` oder `x == false as Bool` ist kein Vergleich mit dem Literal
                let rest = &code[m.end()..];
                let literal_am_ende = m.as_str().ends_with(|c: char| c.is_alphanumeric() || c == '"');
                if literal_am_ende && (rest.starts_with(['.', '(', ':']) || rest.trim_start().starts_with("as ")) {
                    continue;
                }
                let ausdruck = if r.re.as_str().starts_with(AUSDRUCK) || r.re.as_str().starts_with(&format!("!{AUSDRUCK}")) { c.get(1).map(|m| m.as_str()) } else { None };
                if ausdruck == Some("self") || c.get(1).is_some_and(|g| g.as_str().starts_with("let ")) {
                    continue; // `self.len() == 0` steckt oft in is_empty() selbst; `if let … { true }` ist kein bool
                }
                // `.map(|x| *x)` kopiert nur bei Referenzen, z. B. nach `.iter()`; `.map(|b| *b)` auf einer Box packt aus
                let davor = &code[..m.start()];
                if [".cloned()", ".copied()"].contains(&r.neu) && !(davor.ends_with(".iter()") || davor.ends_with(".first()") || davor.ends_with(".last()") || davor.ends_with(".peek()") || GET.is_match(davor)) {
                    continue;
                }
                // `e`: dahinter darf nichts mehr binden, sonst wird aus `x >= a + 1 * 2` Unsinn
                let t = rest.trim_start();
                if r.merk.contains('e') && !(t.is_empty() || [")", "{", ";", "&&", "||", ",", "}", "=>", "]"].iter().any(|e| t.starts_with(e))) {
                    continue;
                }
                // `'static` an Konstanten in Traits und `impl` ist nötig; `contains()` geht nicht in `const`
                if r.en.starts_with("constants have") && im_impl || r.en.starts_with("manual `Range") && im_const {
                    continue;
                }
                // Ersatz ruft die Funktion auf, in der man gerade steht (`or_default` in `fn or_default`): Endlos-Rekursion
                if !aktuelle_fn.is_empty() && r.neu.contains(&format!(".{aktuelle_fn}(")) {
                    continue;
                }
                let unsicher = r.merk.contains('?') || ausdruck.is_some_and(|a| a.contains('('));
                if let Some((x, y)) = r.merk.split_once('=').and_then(|(_, g)| Some((g[..1].parse::<usize>().ok()?, g[1..2].parse::<usize>().ok()?))) {
                    if c.get(x).map(|m| m.as_str()) != c.get(y).map(|m| m.as_str()) {
                        continue;
                    }
                }
                let mut neu = String::new();
                c.expand(r.neu, &mut neu);
                if r.merk.contains('k') {
                    add(m.start(), m.end(), r.en, String::new(), None, false); // nur Hinweis, kein Ersatz
                    continue;
                }
                let help = if neu.is_empty() { format!("remove this: `{}`", m.as_str()) } else { format!("try: `{}`", neu.trim()) };
                add(m.start(), m.end(), r.en, help, Some(neu), !unsicher);
            }
        }
        // in Traits und `impl … for` ist die Signatur vorgegeben
        if !im_trait && (line.trim_start().starts_with("fn ") || line.contains(" fn ")) {
            for c in PTR.captures_iter(code) {
                let m = c.get(1).unwrap();
                if im_text(m.start()) || m.as_str().contains(['\'', '+']) {
                    continue; // `&Box<'a, T>` (eigener Speicher) und `&Box<dyn A + B>` lassen sich nicht einfach umschreiben
                }
                let (alt, neu) = match (c.get(2), c.get(3)) {
                    (Some(t), _) => (format!("&Vec<{}>", t.as_str()), format!("&[{}]", t.as_str())),
                    (_, Some(t)) => (format!("&Box<{}>", t.as_str()), format!("&{}", t.as_str())),
                    _ => ("&String".to_owned(), "&str".to_owned()),
                };
                let msg = if alt.starts_with("&Box") {
                    format!("you seem to be trying to use `{alt}`. Consider using just `{neu}`")
                } else {
                    format!("writing `{alt}` instead of `{neu}` involves a new object where a slice will do")
                };
                add(m.start() - 1, m.end(), &msg, format!("change this to: `{neu}`"), Some(neu), false);
            }
        }
        // `return x;` als letzte Zeile einer Funktion
        if let Some(c) = RETURN.captures(code).filter(|c| !im_text(c[1].len())) {
            let i = c[1].len();
            let next = lines[n + 1..].iter().find(|l| !l.trim().is_empty());
            let zu = next.filter(|l| l.trim() == "}" && indent(l) < i).map(|l| indent(l));
            let auf = zu.and_then(|z| lines[..n].iter().rev().find(|l| !l.trim().is_empty() && indent(l) == z));
            if auf.is_some_and(|l| l.contains("fn ") && l.trim_end().ends_with('{')) {
                let expr = c[2].to_owned();
                add(i, code.trim_end().len(), "needless `return` statement", format!("remove `return`: `{expr}`"), Some(expr), true);
            }
        }
    }
    mehrzeilig(path, &zeilen, &mut out);
    out
}

/// Eine Stil-Meldung, mit Ersatz (Text, sicher?) oder nur als Hinweis. Spalten in Zeichen.
fn meldung(path: &str, von: (usize, usize), bis: (usize, usize), msg: &str, help: String, fix: Option<(String, bool)>) -> crate::backend::Problem {
    use crate::backend::{Edit, Fix, Problem};
    let edit = |text| Edit { path: path.to_owned(), line: von.0, col: von.1, end_line: bis.0, end_col: bis.1, text };
    Problem {
        path: path.to_owned(),
        line: von.0,
        end: bis.0,
        cols: von.1..if bis.0 > von.0 { usize::MAX } else { bis.1.max(von.1 + 1) },
        msg: msg.to_owned(),
        help: if help.is_empty() { Vec::new() } else { vec![help.clone()] },
        is_error: false,
        fixes: fix.map(|(t, sure)| Fix { label: help, sure, edits: vec![edit(t)] }).into_iter().collect(),
    }
}

/// Regeln über mehrere Zeilen. Geht von rustfmt-Form aus (eine Anweisung pro Zeile, Blöcke eingerückt);
/// alles andere wird einfach nicht erkannt.
fn mehrzeilig(path: &str, zeilen: &[(&str, String, bool)], out: &mut Vec<crate::backend::Problem>) {
    static LET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\s*)let (?:mut )?(\w+) = (.+);\s*$").unwrap());
    static IF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*?)\bif ([^{]+) \{\s*$").unwrap());
    static WHILE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\s*)while let Some\((\w+)\) = ([A-Za-z_][\w.]*)\.next\(\) \{\s*$").unwrap());
    static NUR: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("^{AUSDRUCK}$")).unwrap());
    let tr = |j: usize| zeilen[j].1.trim();
    let weiter = |n: usize| (n + 1..zeilen.len()).find(|&j| !tr(j).is_empty());
    let ein = |j: usize| zeilen[j].1.len() - zeilen[j].1.trim_start().len();
    let breite = |j: usize| zeilen[j].0.trim_end().chars().count();
    // Zeile, in der der Block aus Zeile n wieder zu ist
    let ende = |n: usize| {
        let mut d = 0i64;
        (n..zeilen.len()).find(|&j| {
            d += zeilen[j].1.matches('{').count() as i64 - zeilen[j].1.matches('}').count() as i64;
            d <= 0
        })
    };
    for (n, (code, maske, stumm)) in zeilen.iter().enumerate() {
        let (code, maske, stumm) = (*code, maske.as_str(), *stumm);
        let t = tr(n);
        if stumm || t.is_empty() {
            continue;
        }
        let a = weiter(n);
        let b = a.and_then(weiter);
        // let x = …;  x  }
        if let (Some(c), Some(a), Some(b)) = (LET.captures(code), a, b) {
            let attribut = (0..n).rev().find(|&j| !tr(j).is_empty()).is_some_and(|j| tr(j).starts_with("#["));
            if maske.matches(';').count() == 1 && !maske.contains(" else ") && !attribut && tr(a) == &c[2] && tr(b).starts_with('}') {
                let expr = c[3].to_owned();
                out.push(meldung(path, (n, c[1].len()), (a, breite(a)), "returning the result of a `let` binding from a block", format!("return the expression directly: `{expr}`"), Some((expr, false))));
            }
        }
        // if c {  true  } else {  false  }
        if let (Some(c), Some(a), Some(b)) = (IF.captures(maske), a, b) {
            let (d, e) = (weiter(b), weiter(b).and_then(weiter));
            let wahr = tr(a) == "true";
            if (wahr || tr(a) == "false") && tr(b) == "} else {" && d.is_some_and(|d| tr(d) == if wahr { "false" } else { "true" }) && e.is_some_and(|e| tr(e).starts_with('}')) && steht_frei(c[1].trim_end()) && !c[2].contains("let ") {
                let von = c[1].chars().count();
                let bed: String = code.chars().skip(von + 3).take(c[2].chars().count()).collect();
                let neu = if wahr { bed } else if NUR.is_match(&bed) { format!("!{bed}") } else { format!("!({bed})") };
                let e = e.unwrap_or(n);
                out.push(meldung(path, (n, von), (e, ein(e) + 1), "this if-then-else expression returns a bool literal", format!("you can reduce it to: `{neu}`"), Some((neu, true))));
            }
        }
        // while let Some(x) = iter.next() { … } ohne `iter` im Rumpf: geht als for-Schleife
        if let (Some(c), Some(j)) = (WHILE.captures(maske), ende(n)) {
            let name = &c[3];
            let im_rumpf = (n + 1..j).any(|x| zeilen[x].1.split(|z: char| !z.is_alphanumeric() && z != '_' && z != '.').any(|w| w == name || w.starts_with(&format!("{name}."))));
            // nur wenn sichtbar ist, dass es ein Iterator ist: `let mut it = v.iter();` kurz davor
            let quellen = [".iter()", ".iter_mut()", ".into_iter()", ".chars()", ".char_indices()", ".bytes()", ".lines()", ".split", ".enumerate()", ".peekable()"];
            let iterator = (n.saturating_sub(30)..n).any(|x| zeilen[x].0.contains(&format!("let mut {name} = ")) && quellen.iter().any(|q| zeilen[x].0.contains(q)));
            if !im_rumpf && iterator {
                let von = c[1].chars().count();
                let neu = format!("for {} in {name}.by_ref() {{", &c[2]);
                out.push(meldung(path, (n, von), (n, breite(n)), "this loop could be written as a `for` loop", format!("try: `{neu}`"), Some((neu, false))));
            }
        }
        // } else {  if … { … }  }
        if t == "} else {" {
            // direkt die nächste Zeile; steht ein Kommentar dazwischen, lässt Clippy es auch so
            if let Some(a) = a.filter(|&a| a == n + 1 && tr(a).starts_with("if ") && tr(a).ends_with('{')) {
                if let Some(k) = ende(a).and_then(weiter).filter(|&k| tr(k) == "}") {
                    out.push(meldung(path, (n, ein(n)), (k, breite(k)), "this `else { if .. }` block can be collapsed", String::new(), None));
                }
            }
        }
        // if a {  if b { … }  }  (ohne else)
        if t.starts_with("if ") && t.ends_with('{') && !t.contains("let ") {
            if let Some(a) = a.filter(|&a| a == n + 1 && tr(a).starts_with("if ") && tr(a).ends_with('{') && !tr(a).contains("let ")) {
                if let Some(j) = ende(a).filter(|&j| (a + 1..=j).filter(|&x| !tr(x).is_empty() && ein(x) == ein(a)).all(|x| x == j && tr(x) == "}")) {
                    if let Some(k) = weiter(j).filter(|&k| tr(k) == "}" && ein(k) == ein(n)) {
                        out.push(meldung(path, (n, ein(n)), (k, breite(k)), "this `if` statement can be collapsed", String::new(), None));
                    }
                }
            }
        }
        // match mit einem echten Fall und `_ => {}`
        if t.starts_with("match ") && t.ends_with(" {") {
            if let (Some(a), Some(j)) = (a, ende(n)) {
                let arme: Vec<&str> = (a..j).filter(|&x| ein(x) == ein(a) && tr(x).contains("=>")).map(tr).collect();
                let leer = ["_ => {}", "_ => {},", "_ => ()", "_ => (),", "None => {}", "None => {},", "None => ()", "None => (),"];
                let attribut = (a..j).any(|x| ein(x) == ein(a) && tr(x).starts_with("#["));
                if arme.len() == 2 && !attribut && arme.iter().any(|x| leer.contains(x)) && !arme.iter().any(|x| x.contains(" if ")) {
                    out.push(meldung(path, (n, ein(n)), (j, breite(j)), "you seem to be trying to use `match` for destructuring a single pattern. Consider using `if let`", String::new(), None));
                }
            }
        }
    }
}

/// Eine Stil-Regel: Muster, Meldung wie bei Clippy, deutsch, Ersatz, Merkmale.
struct Regel {
    re: Regex,
    en: &'static str,
    neu: &'static str,
    merk: &'static str,
}

/// `@` im Muster = einfacher Ausdruck wie `liste`, `self.werte` oder `a.b()` (Gruppe 1).
/// Merkmale: "!" Treffer muss für sich stehen, "?" nicht sicher (nur Hinweis, kein --fix), "=23" Gruppe 2 und 3 gleich.
/// Für alle `@`-Regeln gilt außerdem: bei `self` nie (oft steckt man gerade in `is_empty()` selbst, das gäbe eine
/// Endlos-Rekursion), und endet `@` mit einem Methodenaufruf, ist der Typ unbekannt, also nur Hinweis.
const AUSDRUCK: &str = r"([A-Za-z_][\w.]*(?:\(\))?)";
#[rustfmt::skip]
const REGELN_ROH: &[(&str, &str, &str, &str, &str)] = &[
    // Länge und Leere
    (r"@\.len\(\)\s*==\s*0\b", "length comparison to zero", "Statt Länge mit 0 vergleichen: `.is_empty()` nehmen", "$1.is_empty()", "!"),
    (r"@\.len\(\)\s*<\s*1\b", "length comparison to one", "Statt Länge mit 1 vergleichen: `.is_empty()` nehmen", "$1.is_empty()", "!"),
    (r"@\.len\(\)\s*(?:!=\s*0|>\s*0|>=\s*1)\b", "length comparison to zero", "Statt Länge mit 0 vergleichen: `.is_empty()` nehmen", "!$1.is_empty()", "!"),
    (r#"@\s*==\s*"""#, "comparison to empty slice", "Statt mit \"\" vergleichen: `.is_empty()` nehmen", "$1.is_empty()", "!"),
    (r#"@\s*!=\s*"""#, "comparison to empty slice", "Statt mit \"\" vergleichen: `.is_empty()` nehmen", "!$1.is_empty()", "!"),
    (r#"String::from\(""\)|""\.to_string\(\)|""\.to_owned\(\)"#, "empty String is being created manually", "Leerer String geht kürzer: `String::new()`", "String::new()", ""),
    // Wahrheitswerte
    (r"@\s*(?:==\s*true|!=\s*false)\b", "equality checks against true are unnecessary", "`== true` ist unnötig", "$1", "!"),
    (r"@\s*(?:==\s*false|!=\s*true)\b", "equality checks against false can be replaced by a negation", "Statt `== false` einfach `!` davor", "!$1", "!"),
    (r"\bif (.+?) \{ true \} else \{ false \}", "this if-then-else expression returns a bool literal", "`if … { true } else { false }` ist einfach die Bedingung", "$1", "!"),
    (r"\bif (.+?) \{ false \} else \{ true \}", "this if-then-else expression returns a bool literal", "`if … { true } else { false }` ist einfach die Bedingung", "!($1)", "!"),
    (r"!@\.is_some\(\)", "this boolean expression can be simplified", "Kürzer: `.is_none()` statt `!….is_some()`", "$1.is_none()", ""),
    (r"!@\.is_none\(\)", "this boolean expression can be simplified", "Kürzer: `.is_some()` statt `!….is_none()`", "$1.is_some()", ""),
    (r"!@\.is_ok\(\)", "this boolean expression can be simplified", "Kürzer: `.is_err()` statt `!….is_ok()`", "$1.is_err()", ""),
    (r"!@\.is_err\(\)", "this boolean expression can be simplified", "Kürzer: `.is_ok()` statt `!….is_err()`", "$1.is_ok()", ""),
    // Option und Result
    (r"@\s*==\s*None\b", "binary comparison to literal `Option::None`", "Statt `== None`: `.is_none()` nehmen", "$1.is_none()", "!"),
    (r"@\s*!=\s*None\b", "binary comparison to literal `Option::None`", "Statt `!= None`: `.is_some()` nehmen", "$1.is_some()", "!"),
    (r"\b(if|while) let Some\(_\) = ([A-Za-z_][^{]*?)\s*\{\s*$", "redundant pattern matching, consider using `is_some()`", "Kürzer: `.is_some()` statt `let Some(_) =`", "$1 $2.is_some() {", ""),
    (r"\b(if|while) let None = ([A-Za-z_][^{]*?)\s*\{\s*$", "redundant pattern matching, consider using `is_none()`", "Kürzer: `.is_none()` statt `let None =`", "$1 $2.is_none() {", ""),
    (r"\b(if|while) let Ok\(_\) = ([A-Za-z_][^{]*?)\s*\{\s*$", "redundant pattern matching, consider using `is_ok()`", "Kürzer: `.is_ok()` statt `let Ok(_) =`", "$1 $2.is_ok() {", ""),
    (r"\b(if|while) let Err\(_\) = ([A-Za-z_][^{]*?)\s*\{\s*$", "redundant pattern matching, consider using `is_err()`", "Kürzer: `.is_err()` statt `let Err(_) =`", "$1 $2.is_err() {", ""),
    (r"\.unwrap_or\((?:Vec::new\(\)|String::new\(\)|Default::default\(\)|vec!\[\])\)", "use of `unwrap_or` to construct default value", "Kürzer: `.unwrap_or_default()`", ".unwrap_or_default()", ""),
    (r"\.unwrap_or_else\((?:Vec::new|String::new|Default::default)\)", "use of `unwrap_or_else` to construct default value", "Kürzer: `.unwrap_or_default()`", ".unwrap_or_default()", ""),
    (r"\.ok\(\)\.expect\(", "called `ok().expect()` on a `Result` value", "`.ok()` vor `.expect(…)` ist unnötig", ".expect(", "?"),
    // Iteratoren
    (r"\.nth\(0\)", "called `.nth(0)` on a `std::iter::Iterator`, when `.next()` is equivalent", "`.nth(0)` ist einfach `.next()`", ".next()", ""),
    (r"\.filter\(((?:[^()]|\([^()]*\))*)\)\.next\(\)", "called `filter(..).next()` on an `Iterator`. This is more succinctly expressed by calling `.find(..)` instead", "`.filter(…).next()` ist einfach `.find(…)`", ".find($1)", ""),
    (r"\.map\(((?:[^()]|\([^()]*\))*)\)\.flatten\(\)", "called `map(..).flatten()` on `Iterator`", "`.map(…).flatten()` ist einfach `.flat_map(…)`", ".flat_map($1)", "?"),
    (r"\.find\((\|(?:[^()]|\([^()]*\))*)\)\.is_some\(\)", "called `is_some()` after searching an `Iterator` with `find`", "`.find(…).is_some()` ist einfach `.any(…)`", ".any($1)", "?"),
    (r"\.position\((\|(?:[^()]|\([^()]*\))*)\)\.is_some\(\)", "called `is_some()` after searching an `Iterator` with `position`", "`.position(…).is_some()` ist einfach `.any(…)`", ".any($1)", "?"),
    (r"\.collect::<Vec<_>>\(\)\.len\(\)", "avoid using `collect()` when not needed", "Erst sammeln, dann zählen ist unnötig: `.count()`", ".count()", ""),
    (r"\.iter\(\)\.count\(\)", "called `.iter().count()` on a collection", "`.iter().count()` ist einfach `.len()`", ".len()", "?"),
    (r"\.into_iter\(\)\.count\(\)", "called `.into_iter().count()` on a collection", "`.into_iter().count()` ist einfach `.len()`", ".len()", "?"),
    (r"\.map\(\|(\w+)\|\s*(\w+)\.clone\(\)\)", "you are using an explicit closure for cloning elements", "Kürzer: `.cloned()`", ".cloned()", "=12?"),
    (r"\.map\(\|(\w+)\|\s*\*(\w+)\)", "you are using an explicit closure for copying elements", "Kürzer: `.copied()`", ".copied()", "=12?"),
    (r"\.map\(\|(\w+)\|\s*(\w+)\)", "unnecessary map of the identity function", "`.map(|x| x)` tut nichts und kann weg", "", "=12?"),
    (r"\.skip\(0\)", "this call to `skip` does nothing", "`.skip(0)` tut nichts und kann weg", "", "?"),
    // Strings
    (r#"format!\("((?:[^"\\{}]|\\.)*)"\)"#, "useless use of `format!`", "`format!` ohne Platzhalter ist unnötig", r#""$1".to_string()"#, ""),
    (r"\.bytes\(\)\.count\(\)", "using long and hard to read `.bytes().count()`", "`.bytes().count()` ist einfach `.len()`", ".len()", ""),
    (r"\.as_bytes\(\)\.len\(\)", "needless call to `as_bytes()`", "`.as_bytes()` ist hier unnötig", ".len()", "?"),
    (r"\.trim\(\)\.split_whitespace\(\)", "found call to `str::trim` before `str::split_whitespace`", "`.trim()` vor `.split_whitespace()` ist unnötig", ".split_whitespace()", ""),
    (r"\.chars\(\)\.next\(\)\s*==\s*Some\(('(?:[^'\\]|\\.)')\)", "you should use the `starts_with` method", "Kürzer: `.starts_with(…)`", ".starts_with($1)", ""),
    (r"\.chars\(\)\.last\(\)\s*==\s*Some\(('(?:[^'\\]|\\.)')\)", "you should use the `ends_with` method", "Kürzer: `.ends_with(…)`", ".ends_with($1)", ""),
    (r#"\.push_str\("([^"\\']|\\[nt\\])"\)"#, "calling `push_str()` using a single-character string literal", "Ein Zeichen: `.push('…')` statt `.push_str(\"…\")`", ".push('$1')", ""),
    (r"\.to_string\(\)\.to_string\(\)", "redundant clone", "Das zweite `.to_string()` ist unnötig", ".to_string()", ""),
    (r"\.clone\(\)\.clone\(\)", "redundant clone", "Das zweite `.clone()` ist unnötig", ".clone()", ""),
    // Ausgabe
    (r#"\b(e?)println!\(""\)"#, "empty string literal in `println!`", "`println!(\"\")` geht kürzer: `println!()`", "${1}println!()", ""),
    (r#"\b(e?)print!\("((?:[^"\\]|\\.)*?)\\n""#, "using `print!()` with a format string that ends in a single newline", "Statt `\\n` am Ende: `println!` nehmen", r#"${1}println!("$2""#, ""),
    // Sonstiges
    // mit Zahl rechts sicher; mit Variable rechts nur Hinweis, eigene Typen haben oft `-` aber kein `-=`
    (r"^(\s*)([A-Za-z_][\w.]*) = ([A-Za-z_][\w.]*) ([-+*/%]) (\d[\w.]*);", "manual implementation of an assign operation", "Kürzer: `x += …` statt `x = x + …`", "$1$2 $4= $5;", "=23"),
    (r"^(\s*)([A-Za-z_][\w.]*) = ([A-Za-z_][\w.]*) ([-+*/%]) ([A-Za-z_][\w.]*);", "manual implementation of an assign operation", "Kürzer: `x += …` statt `x = x + …`", "$1$2 $4= $5;", "=23?"),
    (r"\b(?:std::)?mem::replace\(&mut ([A-Za-z_][\w.]*),\s*None\)", "replacing an `Option` with `None`", "Kürzer: `.take()`", "$1.take()", ""),
    (r"\b(?:std::)?mem::replace\((&mut [^,()]+),\s*(?:Default::default\(\)|Vec::new\(\)|String::new\(\))\)", "replacing a value of type `T` with `T::default()` is better expressed using `std::mem::take`", "Kürzer: `std::mem::take(…)`", "std::mem::take($1)", ""),
    (r"\b([a-z_]\w*): ([a-z_]\w*)(\s*[,}])", "redundant field names in struct initialization", "Feld und Variable heißen gleich: statt `x: x` reicht `x`", "$1$3", "!=12"),
    (r"\b(const|static)( mut)? ([A-Z_][A-Z0-9_]*): &'static ", "constants have by default a `'static` lifetime", "`'static` ist bei `const` und `static` automatisch und kann weg", "$1$2 $3: &", ""),
    (r"\.or_insert\((?:Vec::new\(\)|String::new\(\)|Default::default\(\)|vec!\[\])\)|\.or_insert_with\((?:Vec::new|String::new|Default::default)\)", "use of `or_insert_with` to construct default value", "Kürzer: `.or_default()`", ".or_default()", ""),
    (r"@ >= ([\w.]+) && @ < ([\w.]+)", "manual `Range::contains` implementation", "Kürzer: `(von..bis).contains(&x)`", "($2..$4).contains(&$1)", "!e=13"),
    (r"@ >= ([\w.]+) && @ <= ([\w.]+)", "manual `RangeInclusive::contains` implementation", "Kürzer: `(von..=bis).contains(&x)`", "($2..=$4).contains(&$1)", "!e=13"),
    (r"\b(debug_)?assert_eq!\(([^;]+), true\);", "used `assert_eq!` with a literal bool", "`assert_eq!(x, true)` ist einfach `assert!(x)`", "${1}assert!($2);", ""),
    (r"\b(debug_)?assert_eq!\(([^;]+), false\);", "used `assert_eq!` with a literal bool", "`assert_eq!(x, true)` ist einfach `assert!(x)`", "${1}assert!(!($2));", ""),
    (r#"\bwriteln!\(([^,()]+), ""\)"#, "empty string literal in `writeln!`", "`writeln!(f, \"\")` geht kürzer: `writeln!(f)`", "writeln!($1)", ""),
    (r"\.is_digit\(10\)", "use of `char::is_digit` with literal radix of 10", "Kürzer: `.is_ascii_digit()`", ".is_ascii_digit()", ""),
    (r"\.is_digit\(16\)", "use of `char::is_digit` with literal radix of 16", "Kürzer: `.is_ascii_hexdigit()`", ".is_ascii_hexdigit()", ""),
    (r"\.as_ref\(\)\.map\(\|(\w+)\| (\w+)\.as_str\(\)\)", "called `.as_ref().map(|x| x.as_str())` on an `Option` value", "Kürzer: `.as_deref()`", ".as_deref()", "=12"),
    (r"\.as_ref\(\)\.map\(String::as_str\)", "called `.as_ref().map(String::as_str)` on an `Option` value", "Kürzer: `.as_deref()`", ".as_deref()", ""),
    (r"\.filter_map\(\|(\w+)\| (\w+)\)", "use of `filter_map` with an identity function", "`.filter_map(|x| x)` ist einfach `.flatten()`", ".flatten()", "=12"),
    (r"\.flat_map\(\|(\w+)\| (\w+)\)", "use of `flat_map` with an identity function", "`.flat_map(|x| x)` ist einfach `.flatten()`", ".flatten()", "=12"),
    (r"!\(@ == ([\w.]+)\)", "this boolean expression can be simplified", "Kürzer: `a != b` statt `!(a == b)`", "$1 != $2", "!e"),
    (r"!\(@ != ([\w.]+)\)", "this boolean expression can be simplified", "Kürzer: `a == b` statt `!(a != b)`", "$1 == $2", "!e"),
    (r"@ (==|!=) @", "equal expressions as operands to a comparison", "Beide Seiten sind gleich, das Ergebnis steht immer fest. Tippfehler? (Für NaN gibt es `.is_nan()`)", "", "!ek=13"),
    (r"\.expect\(&?format!\(", "function call inside of `expect`", "`format!` in `.expect(…)` läuft auch, wenn alles klappt: besser `.unwrap_or_else(|| panic!(…))`", "", "k"),
    // nur Hinweis: ohne Typ unklar
    (r"\.iter\(\)\.any\(\|&?(\w+)\| \*?(\w+) == &?([A-Za-z_][\w.]*)\)", "using `contains()` instead of `iter().any()` is more efficient", "Kürzer: `.contains(&…)`", ".contains(&$3)", "=12?"),
    (r"\.map_or\(false, ", "this `map_or` can be simplified", "Kürzer: `.is_some_and(…)` (bei Result: `.is_ok_and(…)`)", ".is_some_and(", "?"),
    (r"\.(map|map_err|and_then|filter_map|ok_or_else|unwrap_or_else)\(\|(\w+)\| ([A-Z][\w:]*|\w+::[\w:]+)\((\w+)\)\)", "redundant closure", "Kürzer: Funktion direkt übergeben, ohne `|x| f(x)`", ".$1($3)", "=24?"),
];

static REGELN: LazyLock<Vec<Regel>> = LazyLock::new(|| {
    REGELN_ROH
        .iter()
        .map(|&(m, en, _, neu, merk)| Regel { re: Regex::new(&m.replace('@', AUSDRUCK)).unwrap(), en, neu, merk })
        .collect()
});

const CODE: u8 = 0;
const TEXT: u8 = 1;
const KOMMENTAR: u8 = 2;

/// Für jedes Byte: Code, Inhalt eines Strings/Zeichens oder Kommentar. Kennt "…", b"…", r#"…"#, 'x', '\n',
/// Lifetimes wie 'a, // und /* */ (auch verschachtelt und über mehrere Zeilen).
fn textarten(text: &str) -> Vec<u8> {
    let b = text.as_bytes();
    let mut art = vec![CODE; b.len()];
    let wort = |i: usize| i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_');
    let mut i = 0;
    while i < b.len() {
        let (von, bis, a) = match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                let e = b[i..].iter().position(|&c| c == b'\n').map_or(b.len(), |p| i + p);
                (i, e, KOMMENTAR)
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let (mut j, mut tiefe) = (i + 2, 1);
                while j < b.len() && tiefe > 0 {
                    if b[j..].starts_with(b"/*") {
                        tiefe += 1;
                        j += 2;
                    } else if b[j..].starts_with(b"*/") {
                        tiefe -= 1;
                        j += 2;
                    } else {
                        j += 1;
                    }
                }
                (i, j, KOMMENTAR)
            }
            b'r' | b'b' if !wort(i) && raw_string(b, i).is_some() => {
                let (inhalt, ende) = raw_string(b, i).unwrap();
                art[inhalt..ende].fill(TEXT);
                i = ende + 1;
                continue;
            }
            b'"' => {
                let mut j = i + 1;
                while j < b.len() && b[j] != b'"' {
                    j += if b[j] == b'\\' { 2 } else { 1 };
                }
                (i + 1, j.min(b.len()), TEXT)
            }
            b'\'' => {
                // 'x' oder '\n' ist ein Zeichen, 'a ohne zweites ' eine Lifetime
                let len = if b.get(i + 1) == Some(&b'\\') {
                    b[i + 2..].iter().take(10).position(|&c| c == b'\'').map(|p| p + 2)
                } else {
                    text[i + 1..].chars().next().map(char::len_utf8).filter(|&l| b.get(i + 1 + l) == Some(&b'\'')).map(|l| l + 1)
                };
                match len {
                    Some(l) => (i + 1, i + l, TEXT),
                    None => {
                        i += 1;
                        continue;
                    }
                }
            }
            _ => {
                i += 1;
                continue;
            }
        };
        art[von..bis.min(b.len())].fill(a);
        i = bis + 1;
    }
    art
}

/// r"…", r#"…"#, br"…" ab Position i: (Beginn des Inhalts, Position des schließenden ").
fn raw_string(b: &[u8], i: usize) -> Option<(usize, usize)> {
    let mut j = i + usize::from(b[i] == b'b');
    if b.get(j) != Some(&b'r') {
        return None;
    }
    j += 1;
    let hashes = b[j..].iter().take_while(|&&c| c == b'#').count();
    j += hashes;
    if b.get(j) != Some(&b'"') {
        return None;
    }
    let inhalt = j + 1;
    let mut k = inhalt;
    while k < b.len() {
        if b[k] == b'"' && b[k + 1..].iter().take(hashes).filter(|&&c| c == b'#').count() == hashes {
            return Some((inhalt, k));
        }
        k += 1;
    }
    Some((inhalt, b.len()))
}

/// Häufige rustc-/clippy-Meldungen auf Deutsch. None = unbekannt, dann bleibt das Original.
pub fn deutsch(msg: &str) -> Option<String> {
    static MUSTER: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        [
            (r"^unused variable: `(.+)`$", "Die Variable `$1` wird nie benutzt"),
            (r"^unused imports?: (.+)$", "Unnötiger Import: $1"),
            (r"^(function|method|associated function) `(.+)` should have a snake case name$", "Funktion `$2` sollte klein_mit_unterstrich heißen"),
            (r"^variable `(.+)` should have a snake case name$", "Variable `$1` sollte klein_mit_unterstrich heißen"),
            (r"^(structure field|field) `(.+)` should have a snake case name$", "Feld `$2` sollte klein_mit_unterstrich heißen"),
            (r"^(type|trait|variant|enum) `(.+)` should have an upper camel case name$", "`$2` sollte GroßAmAnfang heißen (CamelCase)"),
            (r"^(constant|static variable) `(.+)` should have an upper case name$", "`$2` sollte GANZ_GROSS heißen"),
            (r"^mismatched types$", "Die Typen passen nicht zusammen"),
            (r"^cannot find value `(.+)` in this scope$", "`$1` gibt es hier nicht. Tippfehler oder nicht angelegt?"),
            (r"^cannot find function `(.+)` in this scope$", "Die Funktion `$1` gibt es hier nicht"),
            (r"^cannot find type `(.+)` in this scope$", "Den Typ `$1` gibt es hier nicht. Fehlt ein `use`?"),
            (r"^cannot find macro `(.+)` in this scope$", "Das Makro `$1!` gibt es nicht"),
            (r"^unresolved import `(.+)`$", "Import `$1` nicht gefunden"),
            (r"^borrow of moved value: `(.+)`$", "`$1` wurde schon weitergegeben und kann hier nicht mehr benutzt werden"),
            (r"^use of moved value: `(.+)`$", "`$1` wurde schon weitergegeben und kann hier nicht mehr benutzt werden"),
            (r"^cannot borrow `(.+)` as mutable, as it is not declared as mutable$", "`$1` ist nicht veränderbar, mit `let mut` anlegen"),
            (r"^cannot assign twice to immutable variable `(.+)`$", "`$1` ist nicht veränderbar, mit `let mut` anlegen"),
            (r"^variable does not need to be mutable$", "Das `mut` ist hier unnötig"),
            (r"^(function|method|associated function|constant|static) `(.+)` is never used$", "`$2` wird nirgends benutzt"),
            (r"^(struct|enum) `(.+)` is never (constructed|used)$", "`$2` wird nirgends benutzt"),
            (r"^fields? (.+) (is|are) never read$", "Feld $1 wird nie gelesen"),
            (r"^variant `(.+)` is never constructed$", "Variante `$1` wird nie benutzt"),
            (r"^expected `;`, found (.+)$", "Hier fehlt ein `;`"),
            (r"^expected one of (.+), found (.+)$", "Hier stimmt die Schreibweise nicht: erwartet war $1"),
            (r"^unused `(.+)` that must be used$", "Das Ergebnis (`$1`) wird ignoriert, mögliche Fehler gehen unter"),
            (r"^unreachable statement$", "Dieser Code wird nie erreicht"),
            (r"^this file contains an unclosed delimiter$", "Hier fehlt eine schließende Klammer"),
            (r"^unexpected closing delimiter: `(.+)`$", "Eine `$1` zu viel"),
            (r"^no method named `(.+)` found for \w+(?: \w+)? `(.+)` in the current scope$", "`$2` hat keine Methode `$1`"),
            (r"^no method named `(.+)` found for (.+) in the current scope$", "`$2` hat keine Methode `$1`"),
            (r"^cannot borrow `(.+)` as mutable more than once at a time$", "`$1` wird hier zum zweiten Mal veränderbar ausgeliehen, die erste Ausleihe ist noch aktiv"),
            (r"^cannot borrow `(.+)` as (im)?mutable because it is also borrowed as (im)?mutable$", "`$1` ist schon ausgeliehen und kann hier nicht nochmal so ausgeliehen werden"),
            (r"^non-exhaustive patterns: (.+) not covered$", "Im `match` fehlt ein Fall: $1"),
            (r"^`(.+)` doesn't implement `std::fmt::Display`$", "`$1` kann man nicht mit `{}` ausgeben. `{:?}` nehmen oder `Display` einbauen"),
            (r"^`(.+)` doesn't implement `Debug`$", "`$1` kann man nicht mit `{:?}` ausgeben. `#[derive(Debug)]` drüber schreiben"),
            (r"^missing lifetime specifier$", "Hier fehlt eine Lebenszeit, z. B. `<'a>` an der Funktion und `&'a` am Rückgabewert"),
            (r"^returning the result of a `let` binding from a block$", "`let x = …; x` geht kürzer: gleich den Ausdruck zurückgeben"),
            (r"^return the expression directly: `(.+)`$", "direkt zurückgeben: `$1`"),
            (r"^you can reduce it to: `(.+)`$", "einfach: `$1`"),
            (r"^this `else \{ if \.\. \}` block can be collapsed$", "`else { if … }` geht kürzer als `else if …`"),
            (r"^this `if` statement can be collapsed$", "Zwei `if` ineinander: mit `&&` zu einem zusammenfassen"),
            (r"^you seem to be trying to use `match` for destructuring a single pattern. Consider using `if let`$", "`match` mit nur einem echten Fall: `if let` ist kürzer"),
            (r"^provide the arguments?: `(.+)`$", "Wert ergänzen: `$1`"),
            (r"^ensure that all possible cases are being handled by adding a match arm with a wildcard pattern(.*)$", "fehlenden Fall ergänzen oder `_ => …` anhängen"),
            (r"^no field `(.+)` on type `(.+)`$", "`$2` hat kein Feld `$1`"),
            (r"^missing field `(.+)` in initializer of `(.+)`$", "Beim Anlegen von `$2` fehlt das Feld `$1`"),
            (r"^this function takes (\d+) arguments? but (\d+) arguments? (was|were) supplied$", "Die Funktion will $1 Werte, bekommt aber $2"),
            (r"^redundant clone$", "Das `.clone()` ist unnötig"),
            (r"^this `if` has identical blocks$", "Beide Zweige vom `if` sind gleich"),
            (r"^needless `return` statement$", "Das `return` ist unnötig, der letzte Ausdruck wird eh zurückgegeben"),
            (r"^length comparison to zero$", "Statt Länge mit 0 vergleichen: `.is_empty()` nehmen"),
            (r"^equality checks against true are unnecessary$", "`== true` ist unnötig"),
            (r"^equality checks against false can be replaced by a negation$", "Statt `== false` einfach `!` davor"),
            (r"^useless use of `format!`$", "`format!` ohne Platzhalter ist unnötig"),
            (r"^writing `&(String|Vec)(.*)` instead of `(.+)` involves a new object where a slice will do$", "Parameter `&$1$2`: besser `$3`, das nimmt mehr an"),
            (r"^you seem to be trying to use `&Box<(.+)>`. Consider using just `&(.+)`$", "Parameter `&Box<$1>`: besser einfach `&$2`"),
            (r"^used `unwrap\(\)` on (.+)$", "`unwrap()` stürzt ab, wenn hier kein Wert ist"),
            (r"^called `(.+)` on (.+)$", "`$1` geht einfacher"),
            // Hilfe-Texte
            (r"^convert the identifier to snake case: `(.+)`$", "so schreiben: `$1`"),
            (r"^convert the identifier to upper camel case: `(.+)`$", "so schreiben: `$1`"),
            (r"^convert the identifier to upper case: `(.+)`$", "so schreiben: `$1`"),
            (r"^if this is intentional, prefix it with an underscore: `(.+)`$", "falls Absicht, mit Unterstrich: `$1`"),
            (r"^remove the whole `use` item$", "die ganze `use`-Zeile löschen"),
            (r"^remove the unused imports?$", "den Import löschen"),
            (r"^remove this `mut`$", "`mut` löschen"),
            (r"^consider changing this to be mutable: `(.+)`$", "veränderbar machen: `$1`"),
            (r"^try: `(.+)`$", "besser: `$1`"),
            (r"^change this to: `(.+)`$", "besser: `$1`"),
            (r"^try this: `(.+)`$", "besser: `$1`"),
            (r"^remove `return`: `(.+)`$", "`return` weglassen: `$1`"),
            (r"^remove this: `(.*)`$", "das hier löschen"),
            (r"^add `;` here: `(.+)`$", "hier `;` ergänzen"),
            (r"^a local variable with a similar name exists: `(.+)`$", "meintest du `$1`?"),
            (r"^a function with a similar name exists: `(.+)`$", "meintest du `$1`?"),
            (r"^there is a method `(.+)` with a similar name(.*)$", "meintest du `$1`?"),
            (r"^consider importing (this|one of these) .+: `(.+)`$", "importieren: `$2`"),
            (r"^expected `(.+)`, found `(.+)`$", "erwartet `$1`, gefunden `$2`"),
        ]
        .into_iter()
        .map(|(re, de)| (Regex::new(re).unwrap(), de))
        .collect()
    });
    let msg = msg.trim();
    // eigene Stil-Regeln zuerst: deren Text ist genauer als die allgemeinen Muster
    REGELN_ROH
        .iter()
        .find(|r| r.1 == msg)
        .map(|r| r.2.to_owned())
        .or_else(|| MUSTER.iter().find(|(re, _)| re.is_match(msg)).map(|(re, de)| re.replace(msg, *de).into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_wissen() -> Wissen {
        // eigener Ordner pro Test: parallele Tests würden sich die Dateien sonst halb überschreiben
        let name = std::thread::current().name().unwrap_or("x").replace("::", "_");
        let dir = std::env::temp_dir().join("syntax_analyse_test").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("methoden.json"),
            r#"[{"id":"std::fs::write","typ":null,"wirkung":"schreibt Daten in eine Datei","kategorie":"erstellen"},
               {"id":"std::vec::Vec::push","typ":"Vec","wirkung":"fügt ein Element hinten an","kategorie":"hinzufuegen"},
               {"id":"std::collections::BinaryHeap::push","typ":"BinaryHeap","wirkung":"fügt Element hinzu","kategorie":"hinzufuegen"},
               {"id":"str::len","typ":"str","wirkung":null,"kategorie":"zaehlen"}]"#,
        )
        .unwrap();
        std::fs::write(dir.join("syntax.json"), r#"[{"zeichen":"for","wirkung":"wiederholt für jedes Element"},{"zeichen":"?","wirkung":"gibt Fehler sofort weiter"}]"#).unwrap();
        Wissen::laden(&dir).unwrap()
    }

    #[test]
    fn zeilen_erklaeren() {
        let w = test_wissen();
        assert_eq!(w.methoden, 3, "Einträge ohne Wirkung werden übersprungen");
        let h = w.zeile(r#"    std::fs::write("C:/Users/x/Downloads/a.txt", text)?; // speichern"#);
        let codes: Vec<&str> = h.iter().map(|h| h.code.as_str()).collect();
        assert_eq!(codes, ["fs::write", "?", "\"C:/Users/x/Downloads/a.txt\""]);
        assert_eq!(h[0].kategorie, "datei_schreiben");
        let h = w.zeile("let mut v = Vec::new(); v.push(1); // .push() im Kommentar zählt nicht");
        assert_eq!(h[0].text, "legt die veränderbare Variable `v` an");
        assert_eq!(h.iter().find(|h| h.code == ".push()").unwrap().text, "fügt ein Element hinten an", "Vec vor BinaryHeap");
        assert_eq!(w.zeile(r#"println!("for x in y");"#).len(), 1, "Text in Anführungszeichen ist kein Code");
        let satz = w.block(&["for x in list {", r#"  std::fs::write("out.txt", x)?;"#, r#"  println!("ok");"#, "}"]).unwrap();
        assert_eq!(satz, "Dieser Block schreibt Dateien, gibt etwas aus und behandelt Fehler (Pfad: \"out.txt\").");
    }

    #[test]
    fn meldungen_deutsch() {
        assert_eq!(deutsch("function `FooBar` should have a snake case name").unwrap(), "Funktion `FooBar` sollte klein_mit_unterstrich heißen");
        assert_eq!(deutsch("convert the identifier to snake case: `foo_bar`").unwrap(), "so schreiben: `foo_bar`");
        assert_eq!(deutsch("unused variable: `x`").unwrap(), "Die Variable `x` wird nie benutzt");
        assert!(deutsch("something totally new").is_none());
    }

    #[test]
    fn stil_ohne_clippy() {
        let code = "fn f(v: &Vec<i32>, s: &String) -> bool {\n    if v.len() == 0 { return false; }\n    let ok = s.len() > 0 == true;\n    let t = format!(\"hallo\"); // v.len() == 0\n    return ok;\n}\n";
        let p = stil("src/main.rs", code);
        let msgs: Vec<_> = p.iter().map(|p| (p.line, p.msg.as_str(), p.fixes[0].edits[0].text.as_str())).collect();
        assert_eq!(
            msgs,
            [
                (0, "writing `&Vec<i32>` instead of `&[i32]` involves a new object where a slice will do", "&[i32]"),
                (0, "writing `&String` instead of `&str` involves a new object where a slice will do", "&str"),
                (1, "length comparison to zero", "v.is_empty()"),
                (2, "length comparison to zero", "!s.is_empty()"),
                (3, "useless use of `format!`", "\"hallo\".to_string()"),
                (4, "needless `return` statement", "ok"),
            ]
        );
        let sure: Vec<_> = p.iter().filter(|p| p.fixes[0].sure).map(|p| &p.fixes[0].edits[0]).collect();
        let fixed = crate::backend::apply_edits(code, &sure);
        assert!(fixed.contains("    ok\n}") && fixed.contains("if v.is_empty() { return false; }"), "{fixed}");
        assert!(stil("a.rs", "let x = y == true;\nlet z = a.b() != false;").iter().map(|p| &p.fixes[0].edits[0].text).eq(["y", "a.b()"]));
        assert!(deutsch("useless use of `format!`").is_some());
    }

    /// Wendet alle sicheren Korrekturen einer Zeile an.
    fn korrigiert(zeile: &str) -> String {
        let p = stil("a.rs", zeile);
        let e: Vec<_> = p.iter().filter_map(|p| p.fixes.first().filter(|f| f.sure)).map(|f| &f.edits[0]).collect();
        crate::backend::apply_edits(zeile, &e)
    }

    #[test]
    fn neue_regeln() {
        let faelle = [
            ("let p = P { x: x, y: 2 };", "let p = P { x, y: 2 };"),
            ("let p = P { a: a, b: b };", "let p = P { a, b };"),
            ("const NAME: &'static str = \"x\";", "const NAME: &str = \"x\";"),
            ("static mut L: &'static [u8] = &[];", "static mut L: &[u8] = &[];"),
            ("m.entry(k).or_insert(Vec::new()).push(1);", "m.entry(k).or_default().push(1);"),
            ("m.entry(k).or_insert_with(String::new);", "m.entry(k).or_default();"),
            ("let x = o.unwrap_or(vec![]);", "let x = o.unwrap_or_default();"),
            ("if x >= 1 && x < 5 {", "if (1..5).contains(&x) {"),
            ("let ok = c >= b'a' && c <= b'z';", "let ok = c >= b'a' && c <= b'z';"), // b'a' ist kein [\w.]+, bleibt
            ("let ok = n >= lo && n <= hi;", "let ok = (lo..=hi).contains(&n);"),
            ("    assert_eq!(a.is_ok(), true);", "    assert!(a.is_ok());"),
            ("    assert_eq!(f(1, true), false);", "    assert!(!(f(1, true)));"),
            ("writeln!(f, \"\")?;", "writeln!(f)?;"),
            ("if c.is_digit(10) {", "if c.is_ascii_digit() {"),
            ("let n = name.as_ref().map(|s| s.as_str());", "let n = name.as_deref();"),
            ("let a = old.take(); let b = std::mem::replace(&mut self.x, None);", "let a = old.take(); let b = self.x.take();"),
            ("let v: Vec<_> = it.filter_map(|x| x).collect();", "let v: Vec<_> = it.flatten().collect();"),
            ("if !(a == b) {", "if a != b {"),
        ];
        for (alt, neu) in faelle {
            assert_eq!(korrigiert(alt), neu, "{alt}");
        }
        // Fallen: hier darf nichts passieren
        for bleibt in [
            "fn f(x: u8, y: Y) {}",                         // Typen, keine Felder
            "let p = P { x: y, y: x };",                    // vertauscht, nicht gleich
            "let s: &'static str = \"x\";",                 // let, kein const
            "if x >= 1 && y < 5 {",                         // zwei Variablen
            "if x >= 1 && x < 5 * 2 {",                     // `* 2` bindet stärker
            "let z = a + x >= 1 && x < 5;",                 // `a + x` ist der Wert, nicht x
            "assert_eq!(x, true, \"Nachricht\");",          // mit Nachricht
            "if !(a == b) + 1 {",
            "let n = m.as_ref().map(|s| t.as_str());",
            "let y = x == x + 1;",                          // keine gleichen Seiten
            "let g = flag | v.len() == 0;",                 // `|` bindet stärker als `==`
        ] {
            assert_eq!(korrigiert(bleibt), bleibt, "darf nicht geändert werden");
        }
        assert!(stil("a.rs", "let g = flag | v.len() == 0;").is_empty());
        // Fehlalarme aus dem eigenen Code: Iterator im Rumpf benutzt, Closure wegen &&str nötig
        assert!(stil("a.rs", "while let Some(c) = chars.next() {\n    if c == '\\\\' {\n        chars.next();\n    }\n}").is_empty());
        assert!(stil("a.rs", "let zu = next.map(|l| indent(l));").is_empty());
        // Fehlalarme aus dem Korpus: Trait-Konstanten, const fn, Rekursion
        for still in [
            "trait T {\n    const S: &'static str;\n}",
            "impl X {\n    const S: &'static str = \"y\";\n}",
            "const fn f(u: u16) -> bool {\n    u >= 0xD800 && u <= 0xDFFF\n}",
            "pub const fn g(x: u8, a: u8, b: u8) -> bool {\n    x >= a && x < b\n}",
            "const OK: bool = X >= 1 && X < 5;",
            "pub fn or_default(self) -> &'a mut V {\n    self.or_insert_with(Default::default)\n}",
        ] {
            assert!(stil("a.rs", still).is_empty(), "{still}: {:?}", stil("a.rs", still).iter().map(|p| &p.msg).collect::<Vec<_>>());
        }
        assert_eq!(korrigiert("const S: &'static str = \"y\";\nfn f() -> bool {\n    x >= 1 && x < 5\n}"), "const S: &str = \"y\";\nfn f() -> bool {\n    (1..5).contains(&x)\n}");
        assert_eq!(korrigiert("let k = v.iter().filter(|x| x.len() == 0);"), "let k = v.iter().filter(|x| x.is_empty());");
        // nur Hinweis, ohne Ersatz
        for hinweis in ["if a.b == a.b {", "let f = x.expect(&format!(\"{}\", y));"] {
            let p = stil("a.rs", hinweis);
            assert!(p.len() == 1 && p[0].fixes.is_empty(), "{hinweis}: {:?}", p.iter().map(|p| &p.msg).collect::<Vec<_>>());
        }
        // Hinweis mit unsicherem Ersatz
        assert!(stil("a.rs", "while let Some(x) = cursor.next() {\n    f(x);\n}").is_empty()); // eigener Typ mit next()
        for unsicher in ["let mut it = v.iter();\nwhile let Some(x) = it.next() {\n    f(x);\n}", "let d = v.iter().any(|x| *x == y);", "let b = o.map_or(false, |x| x > 1);", "let e = r.map_err(|e| Fehler::from(e));"] {
            let p = stil("a.rs", unsicher);
            assert_eq!((p.len(), p[0].fixes[0].sure), (1, false), "{unsicher}");
        }
    }

    /// Wendet alle sicheren Ersatz-Stellen auf einen mehrzeiligen Text an.
    fn mehr(text: &str) -> (Vec<String>, String) {
        let p = stil("a.rs", text);
        let e: Vec<_> = p.iter().filter_map(|p| p.fixes.first().filter(|f| f.sure)).map(|f| &f.edits[0]).collect();
        (p.iter().map(|p| p.msg.clone()).collect(), crate::backend::apply_edits(text, &e))
    }

    #[test]
    fn mehrzeilige_regeln() {
        // if … { true } else { false } über fünf Zeilen
        let (m, neu) = mehr("fn f(a: u8) -> bool {\n    let x = if a > 2 {\n        true\n    } else {\n        false\n    };\n    x\n}");
        assert_eq!(m, ["this if-then-else expression returns a bool literal"]); // `let x = if` über mehrere Zeilen kennt die let-Regel nicht
        assert_eq!(neu, "fn f(a: u8) -> bool {\n    let x = a > 2;\n    x\n}");
        let (_, neu) = mehr("fn f(a: u8) -> bool {\n    if a > 2 {\n        false\n    } else {\n        true\n    }\n}");
        assert_eq!(neu, "fn f(a: u8) -> bool {\n    !(a > 2)\n}");
        // let x = …; x
        let p = stil("a.rs", "fn f() -> u8 {\n    let x = 5 + 1;\n    x\n}");
        assert_eq!((p.len(), p[0].fixes[0].edits[0].text.as_str(), p[0].fixes[0].edits[0].end_line), (1, "5 + 1", 2));
        // else { if }, if { if }, match mit einem Fall: nur Hinweise
        for (text, wort) in [
            ("if a {\n    x();\n} else {\n    if b {\n        y();\n    }\n}", "else { if"),
            ("if a {\n    if b {\n        y();\n    }\n}", "`if` statement can be collapsed"),
            ("match o {\n    Some(x) => {\n        y(x);\n    }\n    _ => {}\n}", "single pattern"),
        ] {
            let (m, neu) = mehr(text);
            assert!(m.len() == 1 && m[0].contains(wort) && neu == text, "{text}: {m:?}");
        }
        // Fallen
        for still in [
            "fn f() -> u8 {\n    let x = 5;\n    y(x);\n    x\n}",                         // x wird noch benutzt
            "fn f() -> u8 {\n    let x = a; let y = b;\n    x\n}",                          // zwei Anweisungen in einer Zeile
            "fn f() {\n    let Some(x) = o else { return };\n    x\n}",                     // let-else
            "fn f() -> u8 {\n    #[cfg(unix)]\n    let x = 5;\n    x\n}",                       // mit Bedingung
            "fn f() -> String {\n    let v: String = r.parse().unwrap();\n    v\n}",           // Typ wird gebraucht
            "if a {\n    // weil …\n    if b {\n        y();\n    }\n}",                     // Kommentar dazwischen
            "match o {\n    #[cfg(x)]\n    Some(x) => a(),\n    _ => {}\n}",                  // cfg-Fall
            "if a {\n    x();\n} else {\n    if b {\n        y();\n    }\n    z();\n}",   // nach dem if kommt noch was
            "if a {\n    if b {\n        y();\n    }\n    z();\n}",                       // dito
            "if a {\n    if b {\n        y();\n    } else {\n        w();\n    }\n}",      // inneres if hat else
            "if let Some(a) = o {\n    if b {\n        y();\n    }\n}",                    // if let lässt sich vor 2024 nicht verketten
            "match o {\n    Some(1) => a(),\n    Some(2) => b(),\n    _ => {}\n}",           // drei Fälle
            "match o {\n    Some(x) if x > 1 => a(),\n    _ => {}\n}",                     // mit Bedingung
            "} else if a > 2 {\n    true\n} else {\n    false\n}",                          // else if-Kette
        ] {
            assert!(stil("a.rs", still).is_empty(), "{still}: {:?}", stil("a.rs", still).iter().map(|p| &p.msg).collect::<Vec<_>>());
        }
    }

    #[test]
    fn stil_regeln() {
        let faelle = [
            ("if v.len() < 1 {", "if v.is_empty() {"),
            ("let a = name == \"\";", "let a = name.is_empty();"),
            ("let a = name != \"\";", "let a = !name.is_empty();"),
            ("let t = String::from(\"\");", "let t = String::new();"),
            ("let b = if x > 3 { true } else { false };", "let b = x > 3;"),
            ("let b = if ok { false } else { true };", "let b = !(ok);"),
            ("if !wert.is_some() {", "if wert.is_none() {"),
            ("if !r.is_ok() {", "if r.is_err() {"),
            ("if wert == None {", "if wert.is_none() {"),
            ("if self.wert != None {", "if self.wert.is_some() {"),
            ("if let Some(_) = map.get(&k) {", "if map.get(&k).is_some() {"),
            ("while let Ok(_) = rx.recv() {", "while rx.recv().is_ok() {"),
            ("let v = o.unwrap_or(Vec::new());", "let v = o.unwrap_or_default();"),
            ("let v = o.unwrap_or_else(String::new);", "let v = o.unwrap_or_default();"),
            ("let e = it.nth(0);", "let e = it.next();"),
            ("let g = v.iter().filter(|x| **x > 2).next();", "let g = v.iter().find(|x| **x > 2);"),
            ("let n = v.iter().map(|x| x * 2).collect::<Vec<_>>().len();", "let n = v.iter().map(|x| x * 2).count();"),
            ("let n = s.bytes().count();", "let n = s.len();"),
            ("let w = s.trim().split_whitespace();", "let w = s.split_whitespace();"),
            ("if s.chars().next() == Some('a') {", "if s.starts_with('a') {"),
            ("if s.chars().last() == Some('!') {", "if s.ends_with('!') {"),
            ("s.push_str(\"!\");", "s.push('!');"),
            ("let t = s.to_string().to_string();", "let t = s.to_string();"),
            ("println!(\"\");", "println!();"),
            ("print!(\"hallo {}\\n\", x);", "println!(\"hallo {}\", x);"),
            ("eprint!(\"kaputt\\n\");", "eprintln!(\"kaputt\");"),
            ("    zahl = zahl + 1;", "    zahl += 1;"),
            ("    self.summe = self.summe * 2;", "    self.summe *= 2;"),
            ("let alt = std::mem::replace(&mut self.liste, Vec::new());", "let alt = std::mem::take(&mut self.liste);"),
        ];
        for (rein, raus) in faelle {
            assert_eq!(korrigiert(rein), raus, "Regel für: {rein}");
        }
        // Fallen: hier darf sich nichts ändern
        for bleibt in [
            "let c = a + b == None;",                  // == bindet schwächer als +
            "} else if x { true } else { false }",      // `else x` wäre kaputt
            "x = x + y * 2;",                           // rechts mehr als ein Wert
            "let n = s.find(\"x\").is_some();",         // str::find, kein Iterator
            "let t = format!(\"{}\", x);",              // hat Platzhalter
            "let s = \"x.len() == 0\";",                // im Text
            "let a = x.len() == 0; // v.len() == 0",   // Kommentar zählt nicht, Code schon
            "let k = v.iter().map(|x| y).collect();",   // anderer Name: kein identity-map
        ] {
            let p = stil("a.rs", bleibt);
            let erlaubt = bleibt.starts_with("let a = x.len()") && p.len() == 1;
            assert!(p.is_empty() || erlaubt, "{bleibt}: {:?}", p.iter().map(|p| &p.msg).collect::<Vec<_>>());
        }
        // In Strings, Raw-Strings, Zeichen und Kommentaren wird nichts geprüft, auch über mehrere Zeilen
        let text = "let a = \"x.len() == 0\";\nlet b = r#\"y == None\"#;\n/* z == None\n   w.len() == 0 */\nlet c = '\"'; let d = q == None;\nfn f<'a>(s: &'a str) -> bool { s.len() == 0 }";
        let p = stil("a.rs", text);
        assert_eq!(p.iter().map(|p| (p.line, p.fixes[0].edits[0].text.as_str())).collect::<Vec<_>>(), [(4, "q.is_none()"), (5, "s.is_empty()")]);
        // Funde aus 36.000 fremden Dateien: hier darf --fix nichts ändern
        for bleibt in [
            "fn is_empty(&self) -> bool { self.len() == 0 }",       // wäre Endlos-Rekursion
            "fn is_err(&self) -> bool { !self.is_ok() }",           // dito
            "if status == false.into() {",                          // kein bool-Literal
            "if result == false as Boolean {",
            ".filter(|n| if let &Thread(_) = n { true } else { false });",
            "let v = a.map(|boxed| *boxed);",                       // Box auspacken, nicht kopieren
            "event.ready = event.ready - ready;",                   // eigener Typ ohne -=
            "let n = self.as_bytes().len();",                       // eigenes len() wäre etwas anderes
            "if arg.get_id() == \"\" {",                           // Typ der Rückgabe unbekannt
        ] {
            assert_eq!(korrigiert(bleibt), bleibt, "darf nicht geändert werden");
        }
        assert!(stil("a.rs", "fn f(b: &Box<'a, T>, d: &Box<dyn A + Send>) {}").is_empty());
        assert!(stil("a.rs", "let c = x as u8 as char;").is_empty());
        // Fehlalarme aus dem zweiten Durchlauf: vorgegebene Signaturen, bewusst abgeschaltete Regeln, Makro-Code
        for still in [
            "impl From<&String> for W {\n    fn from(s: &String) -> Self { W }\n}",
            "impl<T> X for Y<T>\nwhere\n    T: Clone,\n{\n    fn f(v: &Vec<T>) {}\n}",
            "trait Z {\n    fn z(&self, v: &Vec<i32>);\n}",
            "#[allow(clippy::len_zero)]\nfn f(v: &[u8]) -> bool {\n    v.len() == 0\n}",
            "#[allow(clippy::bool_comparison)]\nlet a = b == true;",
            "#![allow(clippy::len_zero)]\nfn f(v: &[u8]) -> bool { v.len() == 0 }",
            "macro_rules! m {\n    ($x:expr) => { $x.len() == 0 };\n}",
            "quote! { if #name.len() == 0 { } }",
            "let r = b.downcast().map(|boxed| *boxed);",
            "fn cloned(self) -> N<T> { self.map(|v| v.clone()) }",
        ] {
            assert!(stil("a.rs", still).is_empty(), "{still}: {:?}", stil("a.rs", still).iter().map(|p| &p.msg).collect::<Vec<_>>());
        }
        // … aber nach so einem Block wird wieder geprüft
        let p = stil("a.rs", "#[allow(clippy::len_zero)]\nfn f(v: &[u8]) -> bool {\n    v.len() == 0\n}\nfn g(v: &Vec<u8>) -> bool { v.len() == 0 }");
        assert_eq!(p.iter().map(|p| p.line).collect::<Vec<_>>(), [4, 4]);
        let p = stil("a.rs", "impl A for B {\n    fn f(&self) {}\n}\nfn g(s: &String) {}");
        assert_eq!(p.iter().map(|p| p.line).collect::<Vec<_>>(), [3]);
        assert_eq!(korrigiert("    i = i + 1;"), "    i += 1;");
        // Unsichere Regeln melden sich, ändern aber nichts
        for nur_hinweis in ["let n = v.iter().count();", "let k = v.iter().map(|s| s.clone());", "let k = v.iter().map(|x| *x);", "x = x * faktor;", "let n = s.as_bytes().len();", "for x in v.iter().skip(0) {", "let k = v.into_iter().map(|x| x);"] {
            let p = stil("a.rs", nur_hinweis);
            assert_eq!((p.len(), p[0].fixes[0].sure), (1, false), "{nur_hinweis}");
        }
        // Jede Meldung hat eine deutsche Übersetzung
        for r in REGELN_ROH {
            assert!(deutsch(r.1).is_some(), "keine Übersetzung: {}", r.1);
        }
        assert!(REGELN_ROH.len() >= 49);
        assert_eq!(deutsch("called `.nth(0)` on a `std::iter::Iterator`, when `.next()` is equivalent").unwrap(), "`.nth(0)` ist einfach `.next()`");
    }

    #[test]
    fn schluesselwoerter_deutsch() {
        let w = test_wissen(); // dort steht "for" -> "wiederholt für jedes Element", die eigene Tabelle gewinnt
        let h = w.zeile("    for x in liste { break; }");
        assert!(h.iter().any(|h| h.code == "for" && h.text == "wiederholt den Block für jedes Element"), "{h:?}");
        assert!(h.iter().any(|h| h.code == "break" && h.text == "beendet die Schleife sofort"));
    }

    #[test]
    fn vorschlaege() {
        let w = test_wissen();
        assert_eq!(w.vorschlaege("pu", 8), [("push", "fügt ein Element hinten an")]);
        assert!(w.vorschlaege("push", 8).is_empty(), "fertiges Wort braucht keinen Vorschlag");
        assert!(w.vorschlaege("xyz", 8).is_empty());
    }
}
