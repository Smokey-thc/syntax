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
pub fn stil(path: &str, text: &str) -> Vec<crate::backend::Problem> {
    use crate::backend::{Edit, Fix, Problem};
    static LEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([A-Za-z_][\w.]*(?:\(\))?)\.len\(\)\s*(==|!=|>)\s*0\b").unwrap());
    static BOOL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([A-Za-z_][\w.]*(?:\(\))?)\s*(==|!=)\s*(true|false)\b").unwrap());
    static FORMAT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"format!\("((?:[^"\\{}]|\\.)*)"\)"#).unwrap());
    static RETURN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\s*)return (.+);\s*$").unwrap());
    static PTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r":\s*&(String|Vec<([^<>]+)>)").unwrap());

    let lines: Vec<&str> = text.lines().collect();
    let indent = |l: &str| l.len() - l.trim_start().len();
    let mut out = Vec::new();
    for (n, line) in lines.iter().enumerate() {
        let code = code_teil(line);
        let ch = |b: usize| line[..b].chars().count();
        // vor dem Treffer darf nichts stehen, das zum Ausdruck gehört (sonst fehlt beim `!` der Anfang)
        let frei = |b: usize| !line[..b].ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | ')' | ']' | '!'));
        let mut add = |a: usize, b: usize, msg: &str, help: String, neu: String, sure: bool| {
            let (a, b) = (ch(a), ch(b));
            let edit = Edit { path: path.to_owned(), line: n, col: a, end_line: n, end_col: b, text: neu };
            out.push(Problem {
                path: path.to_owned(),
                line: n,
                end: n,
                cols: a..b,
                msg: msg.to_owned(),
                help: vec![help.clone()],
                is_error: false,
                fixes: vec![Fix { label: help, sure, edits: vec![edit] }],
            });
        };
        for c in LEN.captures_iter(code) {
            let (m, recv, op) = (c.get(0).unwrap(), &c[1], &c[2]);
            if op == "==" {
                let neu = format!("{recv}.is_empty()");
                add(m.start(), m.end(), "length comparison to zero", format!("try: `{neu}`"), neu, true);
            } else if frei(m.start()) {
                let neu = format!("!{recv}.is_empty()");
                add(m.start(), m.end(), "length comparison to zero", format!("try: `{neu}`"), neu, true);
            }
        }
        for c in BOOL.captures_iter(code) {
            let (m, x) = (c.get(0).unwrap(), &c[1]);
            let positiv = (&c[2] == "==") == (&c[3] == "true");
            if !frei(m.start()) {
                continue;
            }
            let msg = if &c[3] == "true" { "equality checks against true are unnecessary" } else { "equality checks against false can be replaced by a negation" };
            let neu = if positiv { x.to_owned() } else { format!("!{x}") };
            add(m.start(), m.end(), msg, format!("try: `{neu}`"), neu, true);
        }
        for c in FORMAT.captures_iter(code) {
            let m = c.get(0).unwrap();
            let neu = format!("\"{}\".to_string()", &c[1]);
            add(m.start(), m.end(), "useless use of `format!`", format!("try: `{neu}`"), neu, true);
        }
        if line.trim_start().starts_with("fn ") || line.contains(" fn ") {
            for c in PTR.captures_iter(code) {
                let m = c.get(1).unwrap();
                let (alt, neu) = match c.get(2) {
                    Some(t) => (format!("&Vec<{}>", t.as_str()), format!("&[{}]", t.as_str())),
                    None => ("&String".to_owned(), "&str".to_owned()),
                };
                let msg = format!("writing `{alt}` instead of `{neu}` involves a new object where a slice will do");
                add(m.start() - 1, m.end(), &msg, format!("change this to: `{neu}`"), neu, false);
            }
        }
        // `return x;` als letzte Zeile einer Funktion
        if let Some(c) = RETURN.captures(code) {
            let i = c[1].len();
            let next = lines[n + 1..].iter().find(|l| !l.trim().is_empty());
            let zu = next.filter(|l| l.trim() == "}" && indent(l) < i).map(|l| indent(l));
            let auf = zu.and_then(|z| lines[..n].iter().rev().find(|l| !l.trim().is_empty() && indent(l) == z));
            if auf.is_some_and(|l| l.contains("fn ") && l.trim_end().ends_with('{')) {
                let expr = c[2].to_owned();
                add(i, code.trim_end().len(), "needless `return` statement", format!("remove `return`: `{expr}`"), expr, true);
            }
        }
    }
    out
}

/// Zeile ohne Kommentar am Ende; Zeilen mit offenem String (mehrzeilig) werden nicht geprüft.
fn code_teil(line: &str) -> &str {
    let mut in_str = false;
    let mut prev = ' ';
    for (i, c) in line.char_indices() {
        match c {
            '"' if prev != '\\' => in_str = !in_str,
            '/' if !in_str && prev == '/' => return &line[..i - 1],
            _ => {}
        }
        prev = c;
    }
    if in_str { "" } else { line }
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
            (r"^no method named `(.+)` found for (.+) in the current scope$", "`$2` hat keine Methode `$1`"),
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
    MUSTER.iter().find(|(re, _)| re.is_match(msg)).map(|(re, de)| re.replace(msg, *de).into_owned())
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
