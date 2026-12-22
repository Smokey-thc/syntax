//! Der Analysierer: erklärt Codezeilen und Blöcke mit der Rust-Datenbank (_daten/*.json).
//! Reiner Code, keine KI: Muster erkennen, in der Datenbank nachschlagen, Sätze bauen.

use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

#[path = "englisch.rs"]
mod englisch;

/// Ein Eintrag aus methoden.json, nur was wir anzeigen.
#[derive(Clone)]
struct Methode {
    typ: String,
    wirkung: String,
    doku: String, // dasselbe auf Englisch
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
    fehler: HashMap<String, (String, String)>, // "E0382" -> (Kurzfassung, Erklärung) aus den Vault-Notizen
    pub methoden: usize,
    /// aus der .exe statt aus dem Ordner (der Ordner fehlte)
    pub eingebaut: bool,
    /// Erklärungen auf Englisch statt Deutsch
    pub englisch: bool,
}

/// Text in der gewählten Sprache; nur der gebrauchte wird gebaut
macro_rules! satz {
    ($w:expr, $de:literal, $en:literal $(, $arg:expr)*) => {
        if $w.englisch { format!($en $(, $arg)*) } else { format!($de $(, $arg)*) }
    };
}

/// Beim Bauen eingepackte Datenbank (build.rs); leer, wenn beim Bauen kein Vault da war
const EIN_METHODEN: &str = include_str!(concat!(env!("OUT_DIR"), "/methoden.json"));
const EIN_SYNTAX: &str = include_str!(concat!(env!("OUT_DIR"), "/syntax.json"));
const EIN_FEHLER: &str = include_str!(concat!(env!("OUT_DIR"), "/fehler.json"));

/// Typen, die beim Raten einer Methode zuerst zählen (".push()" ist meistens Vec::push)
const BELIEBT: &[&str] = &[
    "Vec", "String", "Clone", "Mutex", "str", "Option", "Result", "HashMap", "Iterator", "slice", "File", "Path", "PathBuf", "HashSet",
    "char", "BTreeMap", "VecDeque", "Command", "Box", "Rc", "Arc",
];

/// Häufige Crates (Discord-Bots, Web, async), die nicht in der Std-Datenbank stehen.
/// Schlüssel wie bei Pfad-Aufrufen die letzten zwei Teile ("tokio::spawn", "Shard::new"), ein Typname ("Intents"),
/// ein Attribut ("#[tokio::main]") oder eine Methode (".json()", nur wenn die Std-Datenbank sie nicht kennt).
/// Zuletzt die Crates, aus denen es kommen muss (neu.rs prüft das; leer = immer richtig).
const CRATES: &[(&str, &str, &str, &[&str])] = &[
    // tokio
    ("#[tokio::main]", "startet die async-Laufzeit von tokio, damit `main` async sein darf", "thread", &["tokio"]),
    ("#[tokio::test]", "Test, der in der async-Laufzeit von tokio läuft", "pruefen", &["tokio"]),
    ("tokio::spawn", "startet eine async-Aufgabe, die nebenher läuft", "thread", &["tokio"]),
    ("signal::ctrl_c", "wartet, bis Strg+C gedrückt wird", "eingabe", &["tokio"]),
    ("time::sleep", "wartet async die angegebene Zeit, ohne den Thread zu blockieren", "zeit", &["tokio"]),
    ("tokio::select", "wartet auf mehrere Futures und nimmt das, das zuerst fertig ist", "thread", &["tokio"]),
    ("tokio::join", "wartet auf mehrere Futures gleichzeitig, bis alle fertig sind", "thread", &["tokio"]),
    ("task::spawn_blocking", "führt blockierenden Code in einem eigenen Thread aus", "thread", &["tokio"]),
    ("time::interval", "Taktgeber, der in festen Abständen weiterläuft", "zeit", &["tokio"]),
    ("mpsc::channel", "legt einen Kanal an, um Nachrichten zwischen Aufgaben zu schicken", "synchronisation", &["tokio"]),
    // twilight
    ("Shard::new", "baut die Verbindung zum Discord-Gateway (Bot-Token und Intents)", "netzwerk", &["twilight_gateway", "twilight_model"]),
    ("Shard", "Verbindung zum Discord-Gateway, über die die Ereignisse kommen", "netzwerk", &["twilight_gateway", "twilight_model"]),
    ("ShardId", "Nummer der Gateway-Verbindung (bei kleinen Bots nur eine)", "netzwerk", &["twilight_gateway", "twilight_model"]),
    ("Intents", "legt fest, welche Discord-Ereignisse der Bot bekommt", "netzwerk", &["twilight_gateway", "twilight_model"]),
    ("GatewayIntents", "legt fest, welche Discord-Ereignisse der Bot bekommt", "netzwerk", &["twilight_gateway", "twilight_model"]),
    ("Event", "ein Ereignis von Discord, z. B. neue Nachricht oder Mitglied beigetreten", "netzwerk", &["twilight_gateway", "twilight_model"]),
    // serenity / poise
    ("Client::builder", "baut den Discord-Client aus Token und Intents", "netzwerk", &["serenity", "poise"]),
    ("EventHandler", "Trait mit den Funktionen, die bei Discord-Ereignissen aufgerufen werden", "netzwerk", &["serenity", "poise"]),
    ("#[async_trait]", "erlaubt async-Funktionen in Traits", "sonstiges", &["async_trait", "serenity", "poise"]),
    ("#[poise::command]", "macht die Funktion zu einem Discord-Befehl", "netzwerk", &["serenity", "poise"]),
    ("Framework::builder", "baut das Befehls-Framework des Bots", "netzwerk", &["serenity", "poise"]),
    // reqwest
    ("Client::new", "legt einen HTTP-Client an, der Verbindungen wiederverwendet", "netzwerk", &["reqwest"]),
    ("reqwest::get", "schickt eine GET-Anfrage an die URL", "netzwerk", &["reqwest"]),
    (".json()", "liest die Antwort als JSON oder hängt JSON an die Anfrage", "umwandeln", &["reqwest"]),
    (".bearer_auth()", "setzt den Authorization-Header mit Token", "netzwerk", &["reqwest"]),
    (".header()", "setzt einen HTTP-Header der Anfrage", "netzwerk", &["reqwest"]),
    (".error_for_status()", "macht aus HTTP-Fehlern (4xx/5xx) einen Err", "fehlerbehandlung", &["reqwest"]),
    (".multipart()", "hängt Dateien und Felder als Formular an die Anfrage", "netzwerk", &["reqwest"]),
    // serde und derive
    ("#[serde]", "steuert, wie serde dieses Feld oder diesen Typ liest und schreibt", "umwandeln", &["serde"]),
    ("#[derive(Debug)]", "der Typ kann mit {:?} ausgegeben werden", "ausgabe", &[]),
    ("#[derive(Clone)]", "der Typ kann mit .clone() kopiert werden", "erstellen", &[]),
    ("#[derive(Copy)]", "der Typ wird beim Zuweisen kopiert statt verschoben", "speicher", &[]),
    ("#[derive(Default)]", "der Typ bekommt Standardwerte mit Default::default()", "erstellen", &[]),
    ("#[derive(PartialEq)]", "der Typ kann mit == verglichen werden", "vergleichen", &[]),
    ("#[derive(Eq)]", "der Vergleich mit == ist immer eindeutig", "vergleichen", &[]),
    ("#[derive(Hash)]", "der Typ kann Schlüssel in einer HashMap sein", "sonstiges", &[]),
    ("#[derive(Serialize)]", "der Typ kann in JSON und andere Formate geschrieben werden", "umwandeln", &["serde"]),
    ("#[derive(Deserialize)]", "der Typ kann aus JSON und anderen Formaten gelesen werden", "umwandeln", &["serde"]),
    ("serde_json::from_str", "liest JSON-Text in einen Rust-Wert", "umwandeln", &["serde_json"]),
    ("serde_json::to_string", "schreibt einen Rust-Wert als JSON-Text", "umwandeln", &["serde_json"]),
    ("serde_json::to_string_pretty", "schreibt einen Rust-Wert als eingerückten JSON-Text", "umwandeln", &["serde_json"]),
    ("serde_json::from_value", "wandelt einen JSON-Wert in einen Rust-Typ um", "umwandeln", &["serde_json"]),
    ("serde_json::json", "baut einen JSON-Wert direkt im Code", "erstellen", &["serde_json"]),
    // anyhow, dotenvy, chrono, rand
    ("anyhow::bail", "bricht die Funktion mit einem Fehler ab", "fehlerbehandlung", &["anyhow"]),
    ("anyhow::anyhow", "baut einen Fehler aus einem Text", "fehlerbehandlung", &["anyhow"]),
    (".context()", "hängt eine Beschreibung an den Fehler", "fehlerbehandlung", &["anyhow"]),
    (".with_context()", "hängt eine Beschreibung an den Fehler, erst wenn er passiert", "fehlerbehandlung", &["anyhow"]),
    ("dotenvy::dotenv", "lädt Variablen aus der .env-Datei (z. B. das Bot-Token)", "datei_lesen", &["dotenvy"]),
    ("dotenvy::var", "liest eine Variable aus der Umgebung oder der .env-Datei", "lesen", &["dotenvy"]),
    ("Utc::now", "die aktuelle Zeit in UTC", "zeit", &["chrono"]),
    ("Local::now", "die aktuelle Zeit in der eigenen Zeitzone", "zeit", &["chrono"]),
    ("rand::rng", "Zufallsgenerator des aktuellen Threads", "mathe", &["rand"]),
    ("rand::thread_rng", "Zufallsgenerator des aktuellen Threads", "mathe", &["rand"]),
    (".random_range()", "Zufallszahl aus dem Bereich", "mathe", &["rand"]),
    (".gen_range()", "Zufallszahl aus dem Bereich", "mathe", &["rand"]),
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
    ("matches", "prüft, ob der Wert zu dem Muster passt: true oder false", "pruefen"),
    ("macro_rules", "legt ein eigenes Makro an", "sonstiges"),
    ("assert_ne", "bricht ab, wenn die zwei Werte gleich sind", "pruefen"),
    ("unreachable", "bricht ab: diese Stelle sollte nie erreicht werden", "sonstiges"),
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

/// Gibt es schon einen Hinweis zu diesem Namen (als Funktion, Methode oder Pfad)?
fn out_hat(out: &[Hinweis], name: &str) -> bool {
    out.iter().any(|h| h.code == name || h.code == format!(".{name}()") || h.code.ends_with(&format!("::{name}")) || h.code == format!("{name}!"))
}

/// Fehlercode-Notizen aus `index.json` und dem Vault daneben. Fehlt etwas, gibt es eben keine Erklärung.
fn fehlercodes(dir: &Path) -> HashMap<String, (String, String)> {
    let Some(index) = std::fs::read_to_string(dir.join("index.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else {
        return HashMap::new();
    };
    let vault = dir.parent().unwrap_or(dir);
    let mut out = HashMap::new();
    for (pfad, n) in index["notizen"].as_object().into_iter().flatten() {
        let (Some("fehlercode"), Some(code), Some(kurz)) = (n["art"].as_str(), n["pfad"].as_str(), n["kurz"].as_str()) else { continue };
        let text = std::fs::read_to_string(vault.join(pfad)).unwrap_or_default();
        let erklaerung = text.split_once("## Erklärung").map_or("", |(_, r)| r.split("\n## ").next().unwrap_or("")).trim();
        out.insert(code.to_owned(), (kurz.trim().to_owned(), if erklaerung.is_empty() { kurz.trim() } else { erklaerung }.to_owned()));
    }
    out
}

static PFAD_AUFRUF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([A-Za-z_]\w*(?:::[A-Za-z_]\w*)+)\s*(?:::<[^>]*>)?\s*\(").unwrap());
static METHODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.([a-z_]\w*)\s*(?:::<[^>]*>)?\s*\(").unwrap());
static MAKRO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b([a-z_]\w*)!\s*[(\[{]").unwrap());
static ATTRIBUT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#\[([\w:]+)(?:\(([^)]*)\))?\]").unwrap());
static TYPNAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[A-Z]\w*\b").unwrap());
static FELD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:pub(?:\([^)]*\))?\s+)?([a-z_]\w*)\s*:\s*([^=;]+?),?\s*$").unwrap());
static TYP_ANFANG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:&|\[|[A-Z]|(?:u|i)(?:8|16|32|64|128|size)\b|f32\b|f64\b|bool\b|char\b|str\b)").unwrap());
static AUFRUF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(^|[^\w.:!])([a-z_]\w*)\s*\(").unwrap());
static ZUWEISUNG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([\w.\[\]]+)\s*([-+*/])=\s*[^=]").unwrap());
/// Varianten aus der Prelude: großgeschrieben, darum nicht in der Schlüsselwort-Liste
const VARIANTEN: &[(&str, &str)] = &[
    ("Ok", "Erfolg: enthält das Ergebnis"),
    ("Err", "Fehlschlag: enthält den Fehler"),
    ("Some", "ein Wert ist da"),
    ("None", "kein Wert da"),
];
static WORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[a-z]+\b").unwrap());

impl Wissen {
    /// Standard-Ordner der Datenbank: Dokumente\Rust Wissen Vault\_daten des angemeldeten Nutzers.
    pub fn standard_ordner() -> std::path::PathBuf {
        let home = std::env::var_os("USERPROFILE").map_or_else(|| ".".into(), std::path::PathBuf::from);
        home.join("Documents").join("Rust Wissen Vault").join("_daten")
    }

    /// Liest methoden.json und syntax.json aus dem Datenbank-Ordner.
    pub fn laden(dir: &Path) -> Result<Wissen, String> {
        let eingebaut = !dir.join("methoden.json").exists() && !EIN_METHODEN.is_empty();
        let lies = |name: &str| -> Result<Value, String> {
            let text = match (eingebaut, name) {
                (true, "methoden.json") => EIN_METHODEN.to_owned(),
                (true, _) => EIN_SYNTAX.to_owned(),
                _ => std::fs::read_to_string(dir.join(name)).map_err(|e| format!("{name}: {e}"))?,
            };
            serde_json::from_str(&text).map_err(|e| format!("{name}: {e}"))
        };
        let mut w = Wissen { eingebaut, ..Wissen::default() };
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
            let methode = Methode { typ: m["typ"].as_str().unwrap_or("").to_owned(), wirkung: wirkung.to_owned(), doku: m["doku"].as_str().unwrap_or(wirkung).to_owned(), kategorie };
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
        w.fehler = if eingebaut {
            let fehler: HashMap<String, (String, String)> = serde_json::from_str(EIN_FEHLER).unwrap_or_default();
            fehler
        } else {
            fehlercodes(dir)
        };
        Ok(w)
    }

    /// Deutsche Erklärung zu einem rustc-Fehlercode: (ein Satz, ein Absatz).
    pub fn fehlercode(&self, code: &str) -> Option<(&str, &str)> {
        self.fehler.get(code).map(|(k, e)| (k.as_str(), e.as_str()))
    }

    /// Fester Text in der gewählten Sprache
    fn t<'a>(&self, de: &'a str) -> &'a str {
        if self.englisch { englisch::en(de) } else { de }
    }

    fn wirkung<'a>(&self, m: &'a Methode) -> &'a str {
        if self.englisch { &m.doku } else { &m.wirkung }
    }

    fn methode(&self, name: &str) -> Option<&Methode> {
        self.methode_mit(name, "")
    }

    /// Wie `methode`, aber das erste Argument hilft raten: `|x|` gehört zu Iteratoren, `"…"` zu Strings.
    fn methode_mit(&self, name: &str, arg: &str) -> Option<&Methode> {
        let alle = self.nach_name.get(name)?;
        let zuerst: &[&str] = match arg.trim_start().chars().next() {
            Some('|') => &["Iterator", "slice", "Option", "Result"],
            Some('"' | '\'') => &["str", "String"],
            _ => &[],
        };
        zuerst.iter().chain(BELIEBT).find_map(|typ| alle.iter().find(|m| m.typ == *typ)).or_else(|| alle.first())
    }

    /// Methoden, die mit `prefix` anfangen: (Name, Wirkung). Häufige Typen (Vec, String, …) und kurze Namen zuerst.
    pub fn vorschlaege(&self, prefix: &str, max: usize) -> Vec<(&str, &str)> {
        let mut names: Vec<&String> = self.nach_name.keys().filter(|n| n.starts_with(prefix) && n.as_str() != prefix).collect();
        let beliebt = |n: &str| self.nach_name[n].iter().any(|m| BELIEBT.contains(&m.typ.as_str()));
        names.sort_by_key(|n| (!beliebt(n), n.len(), n.as_str()));
        names.into_iter().take(max).filter_map(|n| Some((n.as_str(), self.wirkung(self.methode(n)?)))).collect()
    }

    /// Wie `zeile`, aber mit Blick auf die ganze Datei (mit neu.rs: Methoden nach dem sichtbaren Typ erklären).
    /// `ort`: Projektordner und Pfad der Datei darin, dann zählen auch Typen aus anderen Dateien.
    pub fn zeile_in(&self, line: &str, datei: &str, ort: Option<(&Path, &str)>) -> Vec<Hinweis> {
        #[cfg(neu)]
        return crate::neu::zeile(self, line, datei, ort);
        #[cfg(not(neu))]
        {
            let _ = (datei, ort);
            self.zeile(line)
        }
    }

    /// Die Methode `name` genau von Typ `typ`: (Wirkung, Kategorie)
    #[cfg(neu)]
    pub fn methode_von(&self, name: &str, typ: &str) -> Option<(&str, &str)> {
        self.nach_name.get(name)?.iter().find(|m| m.typ == typ).map(|m| (self.wirkung(m), m.kategorie.as_str()))
    }

    /// Alle Typen, die eine Methode `name` haben, häufige zuerst
    #[cfg(neu)]
    pub fn methoden_typen(&self, name: &str) -> Vec<&str> {
        let mut t: Vec<&str> = self.nach_name.get(name).map(|v| v.iter().map(|m| m.typ.as_str()).filter(|t| !t.is_empty()).collect()).unwrap_or_default();
        t.sort_by_key(|x| BELIEBT.iter().position(|b| b == x).unwrap_or(usize::MAX));
        t.dedup();
        t
    }

    /// Methoden der Typen `typen` (in dieser Reihenfolge), die mit `prefix` anfangen
    #[cfg(neu)]
    pub fn methoden_mit(&self, prefix: &str, typen: &[String]) -> Vec<(&str, &str)> {
        fn platz<'a>(w: &Wissen, v: &'a [Methode], typen: &[String]) -> Option<(usize, &'a str)> {
            v.iter().filter_map(|m| typen.iter().position(|t| *t == m.typ).map(|p| (p, w.wirkung(m)))).min_by_key(|(p, _)| *p)
        }
        let mut out: Vec<(usize, &str, &str)> = self.nach_name.iter().filter(|(n, _)| n.starts_with(prefix)).filter_map(|(n, v)| platz(self, v, typen).map(|(p, w)| (p, n.as_str(), w))).collect();
        out.sort_by_key(|(p, n, _)| (*p, n.len(), *n));
        out.into_iter().map(|(_, n, w)| (n, w)).collect()
    }

    /// Crates, aus denen ein Hinweis stammen muss, damit er stimmt; None: kein Crate-Hinweis
    #[cfg(neu)]
    pub fn crate_herkunft(&self, h: &Hinweis) -> Option<&'static [&'static str]> {
        let code = h.code.trim_end_matches('!');
        CRATES.iter().find(|c| c.0 == code && self.t(c.1) == h.text).map(|c| c.3).filter(|c| !c.is_empty())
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
            add(format!("fn {n}"), satz!(self, "definiert die Funktion `{}`", "defines the function `{}`", n), "sonstiges");
        } else if let Some(n) = erstes_wort("let ").filter(|n| n.starts_with(char::is_uppercase)) {
            // let Some(x) = … else { … }: Muster statt Variablenname
            add("let".into(), satz!(self, "packt den Wert aus dem Muster `{}(…)` aus", "unpacks the value from the pattern `{}(…)`", n), "sonstiges");
            if code.contains(" else ") || code.trim_end().ends_with(" else {") {
                add("else".into(), self.t("läuft, wenn das Muster nicht passt, und muss die Funktion oder Schleife verlassen").into(), "fehlerbehandlung");
            }
        } else if let Some(n) = erstes_wort("let ") {
            let text = if trimmed.starts_with("let mut ") {
                satz!(self, "legt die veränderbare Variable `{}` an", "creates the mutable variable `{}`", n)
            } else {
                satz!(self, "legt die Variable `{}` an", "creates the variable `{}`", n)
            };
            add(format!("let {n}"), text, "sonstiges");
        } else if let Some(rest) = trimmed.strip_prefix("use ") {
            let was = rest.trim_end_matches(';').trim();
            add("use".into(), satz!(self, "holt `{}` in diesen Bereich", "brings `{}` into this scope", was), "sonstiges");
        } else {
            for (kw, was, en) in [
                ("struct ", "den Datentyp (struct)", "data type (struct)"),
                ("enum ", "den Auswahl-Typ (enum)", "choice type (enum)"),
                ("trait ", "den Trait", "trait"),
                ("mod ", "das Modul", "module"),
                ("const ", "die Konstante", "constant"),
                ("static ", "die globale Variable", "global variable"),
                ("type ", "den Typ-Alias", "type alias"),
            ] {
                if let Some(n) = erstes_wort(kw) {
                    add(format!("{}{n}", kw), if self.englisch { format!("defines the {en} `{n}`") } else { format!("definiert {was} `{n}`") }, "sonstiges");
                }
            }
            if let Some(rest) = trimmed.strip_prefix("impl") {
                let rest = rest.trim_start_matches(|c: char| c == '<' || c.is_whitespace());
                let ziel = rest.split(" for ").last().map(ident).unwrap_or_default();
                add("impl".into(), satz!(self, "baut Funktionen für `{}`", "adds functions to `{}`", ziel), "sonstiges");
            }
        }
        for c in MAKRO.captures_iter(&code) {
            if let Some((name, text, kat)) = MAKROS.iter().find(|m| m.0 == &c[1]) {
                add(format!("{name}!"), self.t(text).into(), kat);
            }
        }
        let krate = |k: &str| CRATES.iter().find(|c| c.0 == k).map(|c| (c.0, self.t(c.1), c.2));
        for c in ATTRIBUT.captures_iter(line) {
            // #[derive(Debug, Serialize)] einzeln nachsehen, sonst das ganze Attribut
            let schluessel: Vec<String> = match c.get(2).filter(|_| &c[1] == "derive") {
                Some(a) => a.as_str().split(',').map(|d| format!("#[derive({})]", d.trim().rsplit("::").next().unwrap_or(""))).collect(),
                None => vec![format!("#[{}]", &c[1])],
            };
            let schluessel = if schluessel.iter().any(|k| krate(k).is_some()) { schluessel } else { vec![format!("#[{}]", c[1].split("::").next().unwrap_or(""))] };
            for k in schluessel {
                if let Some((k, text, kat)) = krate(&k) {
                    add(k.into(), text.into(), kat);
                }
            }
        }
        for c in MAKRO.captures_iter(&code) {
            if let Some((k, text, kat, _)) = CRATES.iter().find(|m| m.0.rsplit("::").next() == Some(&c[1]) && m.0.contains("::")) {
                add(format!("{k}!"), self.t(text).into(), kat);
            }
        }
        for c in PFAD_AUFRUF.captures_iter(&code) {
            let teile: Vec<&str> = c[1].split("::").collect();
            let kurz = teile[teile.len() - 2..].join("::");
            if let Some(m) = self.nach_pfad.get(&kurz) {
                add(kurz, self.wirkung(m).to_owned(), &m.kategorie);
            } else if let Some((k, text, kat)) = krate(&kurz) {
                add(k.into(), text.into(), kat);
            } else if !["std", "core", "alloc", "Self", "self"].contains(&teile[0]) {
                // nicht in der Datenbank: eigener Code oder eine Crate, wenigstens sagen, was aufgerufen wird
                let (von, f) = (teile[..teile.len() - 1].join("::"), teile[teile.len() - 1]);
                let text = if f == "new" { satz!(self, "erstellt ein neues `{}`", "creates a new `{}`", von) } else if f == "default" { satz!(self, "erstellt `{}` mit Standardwerten", "creates `{}` with default values", von) } else { satz!(self, "ruft `{}` aus `{}` auf", "calls `{}` from `{}`", f, von) };
                add(kurz, text, "sonstiges");
            }
        }
        for t in TYPNAME.find_iter(&code) {
            if let Some((k, text, kat)) = krate(t.as_str()) {
                add(k.into(), text.into(), kat);
            }
        }
        for c in METHODE.captures_iter(&code) {
            let arg = &code[c.get(0).map_or(0, |m| m.end())..];
            if let Some(m) = self.methode_mit(&c[1], arg) {
                add(format!(".{}()", &c[1]), self.wirkung(m).to_owned(), &m.kategorie);
            } else if let Some((k, text, kat)) = krate(&format!(".{}()", &c[1])) {
                add(k.into(), text.into(), kat);
            }
        }
        for w in WORT.find_iter(&code) {
            let kw = w.as_str();
            let eigen = ["fn", "let", "use", "pub", "mut", "struct", "enum", "trait", "mod", "const", "static", "type", "impl", "self", "true", "false", "in", "as", "crate", "super"];
            if eigen.contains(&kw) {
                continue;
            }
            if let Some(text) = self.syntax.get(kw) {
                add(kw.into(), self.t(text).to_owned(), "sonstiges");
            }
        }
        // Struct-Feld (`pub name: Typ,`) oder Feld beim Anlegen (`name: wert,`)
        if let Some(c) = FELD.captures(&code).filter(|_| !trimmed.starts_with("let ") && !code.contains("=>") && !code.contains("::<")) {
            let wert = c[2].trim();
            if TYP_ANFANG.is_match(wert) && !wert.contains('(') || wert.starts_with('(') && !wert.contains("::") {
                add(c[1].to_owned(), satz!(self, "Feld `{}` vom Typ `{}`", "field `{}` of type `{}`", &c[1], wert), "sonstiges");
            } else {
                add(c[1].to_owned(), satz!(self, "setzt das Feld `{}`", "sets the field `{}`", &c[1]), "aendern");
            }
        }
        if trimmed.starts_with("Self {") || trimmed.starts_with("Self{") {
            add("Self {".into(), self.t("baut einen neuen Wert vom eigenen Typ").into(), "erstellen");
        }
        // Muster aus der Originalzeile: in `code` sind die Texte ausgeblendet
        if let Some((muster, _)) = line.trim().split_once("=>").filter(|(m, _)| !m.contains('(') && !m.contains("matches!") && trimmed.contains("=>")) {
            add("=>".into(), satz!(self, "Fall `{}` im match", "case `{}` in the match", muster.trim()), "vergleichen");
        }
        if let Some((links, _)) = trimmed.strip_suffix(';').and_then(|t| t.split_once(" = ")).filter(|(l, _)| !l.starts_with("let ") && !l.starts_with("const ") && !l.starts_with("static ") && !l.starts_with("type ") && !l.contains(['<', '>', '!', '|', '+', '-', '*', '/'])) {
            add("=".into(), satz!(self, "gibt `{}` einen neuen Wert", "gives `{}` a new value", links.trim()), "aendern");
        }
        for c in ZUWEISUNG.captures_iter(&code) {
            let text = match &c[2] {
                "+" => satz!(self, "`{}` zählt etwas dazu", "adds something to `{}`", &c[1]),
                "-" => satz!(self, "`{}` zieht etwas ab", "subtracts something from `{}`", &c[1]),
                "*" => satz!(self, "`{}` multipliziert", "multiplies `{}`", &c[1]),
                _ => satz!(self, "`{}` teilt", "divides `{}`", &c[1]),
            };
            add(format!("{}=", &c[2]), text, "aendern");
        }
        for w in TYPNAME.find_iter(&code) {
            if let Some((v, text)) = VARIANTEN.iter().find(|v| v.0 == w.as_str()) {
                add((*v).into(), self.t(text).into(), "sonstiges");
            }
        }
        if code.contains('?') {
            if let Some(text) = self.syntax.get("?") {
                add("?".into(), self.t(text).to_owned(), "fehlerbehandlung");
            }
        }
        for t in texte.iter().filter(|t| sieht_aus_wie_pfad(t)) {
            add(format!("\"{t}\""), satz!(self, "Pfad: {}", "Path: {}", t), "pfadtext");
        }
        // Eigene Funktionen und Methoden, die nirgends in der Datenbank stehen: wenigstens sagen, was aufgerufen wird
                let mut neu = Vec::new();
        for c in AUFRUF.captures_iter(&code).filter(|_| !trimmed.starts_with('#')) {
            let n = &c[2];
            if !["if", "while", "match", "for", "return", "fn", "in", "as", "move", "loop"].contains(&n) && !out_hat(&out, n) && !trimmed.starts_with("fn ") && !trimmed.contains(&format!("fn {n}")) {
                neu.push((n.to_owned(), satz!(self, "ruft die Funktion `{}` auf", "calls the function `{}`", n)));
            }
        }
        for c in METHODE.captures_iter(&code) {
            let n = &c[1];
            if !out_hat(&out, n) {
                neu.push((format!(".{n}()"), satz!(self, "ruft die Methode `{}` auf", "calls the method `{}`", n)));
            }
        }
        for (code, text) in neu {
            if !out.iter().any(|h| h.code == code) {
                out.push(Hinweis { code, text, kategorie: "sonstiges".into() });
            }
        }
        out
    }

    /// Ein Satz für mehrere Zeilen: "Dieser Block schreibt Dateien und gibt etwas aus (Pfad: …)."
    #[cfg(test)]
    pub fn block(&self, lines: &[&str]) -> Option<String> {
        self.block_aus(&lines.iter().flat_map(|l| self.zeile(l)).collect::<Vec<_>>())
    }

    /// Wie `block`, aus schon bekannten Hinweisen (mit sicheren Typen aus `zeile_in`)
    pub fn block_aus(&self, hinweise: &[Hinweis]) -> Option<String> {
        let verben: Vec<&str> =
            VERBEN.iter().filter(|(k, _)| hinweise.iter().any(|h| h.kategorie == *k)).map(|(_, v)| self.t(v)).take(4).collect();
        if verben.is_empty() {
            return None;
        }
        let mut satz = String::from(if self.englisch { "This block " } else { "Dieser Block " });
        for (i, v) in verben.iter().enumerate() {
            if i > 0 {
                satz += if i == verben.len() - 1 { if self.englisch { " and " } else { " und " } } else { ", " };
            }
            satz += v;
        }
        let pfade: Vec<&str> = hinweise.iter().filter(|h| h.kategorie == "pfadtext").map(|h| h.code.as_str()).collect();
        if !pfade.is_empty() {
            satz += &satz!(self, " (Pfad: {})", " (path: {})", pfade.join(", "));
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

/// Für die Tests: alles außer den Einschränkungen an, damit auch Streng und Nursery mitgeprüft werden
#[cfg(test)]
pub fn stil(path: &str, text: &str) -> Vec<crate::backend::Problem> {
    stil_mit(path, text, &Lints { streng: true, nursery: true, ..Default::default() })
}

pub fn stil_mit(path: &str, text: &str, lints: &Lints) -> Vec<crate::backend::Problem> {
    // `#![allow(clippy::…)]` oben in dieser Datei gilt für die ganze Datei (wie bei Clippy für Modul und Test-Crate)
    let eigene;
    let lints = if text.contains("#![") {
        eigene = { let mut l = lints.clone(); l.attribute(text); l };
        &eigene
    } else {
        lints
    };
    let aktiv: Vec<bool> = REGELN.iter().map(|r| lints.aktiv(r.name, r.gruppe) && lints.kann(r.ab)).collect();
    let (ptr_arg, needless_return) = (lints.aktiv("ptr_arg", 's'), lints.aktiv("needless_return", 's'));
    static RETURN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\s*)return(?: (.+))?;\s*$").unwrap());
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
    const MAKRO: usize = 4; // Rumpf von `macro_rules!`: `$x` und Muster, kein echtes Rust
    static FN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bfn (\w+)").unwrap());
    let mut aktuelle_fn = String::new();
    let mut bloecke: Vec<(usize, usize)> = Vec::new();
    // je Zeile: Code ohne Kommentar, derselbe Code mit Leerzeichen statt String-Inhalt, stumm?
    let mut zeilen: Vec<(&str, String, bool)> = Vec::new();
    let (mut tiefe, mut warte) = (0usize, [false; 5]);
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
        let stumm = makro || warte[ALLOW] || allow || in_block(ALLOW) || in_block(MAKRO);
        let im_trait = in_block(TRAIT);
        let im_impl = im_trait || in_block(IMPL);
        // in `const fn` und `const X = …` gehen nur const-Methoden, `(a..b).contains()` ist keine
        let im_const = in_block(KONST) || t.starts_with("const ") || t.starts_with("static ") || t.starts_with("pub const ");
        if let Some(c) = FN.captures(code) {
            aktuelle_fn = c[1].to_owned();
        }
        // `#![allow(clippy::…)]` in einem inneren `mod x { … }` stellt das Modul still; oben in der Datei regelt das `Lints::attribute`
        if tiefe > 0 && t.starts_with("#![allow(") && t.contains("clippy::") {
            bloecke.push((tiefe - 1, ALLOW)); // gilt, bis das umschließende `{` wieder zu ist
        }
        warte[ALLOW] |= allow;
        let kopf = t.trim_start_matches("pub(crate) ").trim_start_matches("pub ").trim_start_matches("unsafe ");
        let ist_impl = kopf.starts_with("impl ") || kopf.starts_with("impl<");
        warte[TRAIT] |= kopf.starts_with("trait ") || ist_impl && t.contains(" for ");
        warte[IMPL] |= ist_impl;
        warte[KONST] |= t.contains("const fn ");
        warte[MAKRO] |= t.starts_with("macro_rules!");
        if nach > tiefe {
            for (art, w) in warte.iter().enumerate() {
                if *w {
                    bloecke.push((tiefe, art));
                }
            }
        }
        if nach > tiefe || !t.is_empty() && !t.starts_with("#[") && !t.starts_with("impl") && !t.starts_with("where") && (t.ends_with(';') || t.ends_with('}')) {
            warte = [false; 5];
        }
        bloecke.retain(|b| nach > b.0);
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
        // Vorfilter nur auf ASCII: Zeichen wie 뇔 lassen den Automaten der 460 Muster sonst bei jeder Zeile neu bauen (Faktor 20)
        let ascii: String;
        let probe = if code.is_ascii() {
            code
        } else {
            ascii = code.chars().map(|c| match c {
                c if c.is_ascii() => c,
                c if c.is_numeric() => '0',
                c if c.is_alphanumeric() => 'a',
                c if c.is_whitespace() => ' ',
                _ => '~',
            }).collect();
            &ascii
        };
        for r in ALLE.matches(probe).into_iter().filter(|&i| aktiv[i]).map(|i| &REGELN[i]) {
            for c in r.re.captures_iter(code) {
                let m = c.get(0).unwrap();
                // auch das zweite Zeichen: manche Muster fangen mit dem Zeichen davor an (`[^-]--x`), das ist oft das `"` eines Strings
                let zweites = m.start() + m.as_str().chars().next().map_or(0, char::len_utf8);
                if im_text(m.start()) || m.len() > 1 && im_text(zweites) || r.merk.contains('!') && !frei(m.start()) {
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
                // "f": sicher, auch wenn ein Aufruf drinsteckt (`f(x) == true` kompiliert nur mit `bool`)
                let unsicher = r.merk.contains('?') || !r.merk.contains('f') && ausdruck.is_some_and(|a| a.contains('('));
                // "=xy": Gruppen x und y gleich, ">xy": Zahl in x größer als in y
                let gruppe = |i: usize| c.get(i).map(|m| m.as_str());
                let paare = |z: char| r.merk.match_indices(z).filter_map(|(i, _)| Some((r.merk.get(i + 1..i + 2)?.parse().ok()?, r.merk.get(i + 2..i + 3)?.parse().ok()?)));
                if paare('=').any(|(x, y)| gruppe(x) != gruppe(y)) || paare('>').any(|(x, y)| gruppe(x).and_then(|g| g.parse::<f64>().ok()) <= gruppe(y).and_then(|g| g.parse().ok())) {
                    continue;
                }
                // "i": nur in einem eigenen `impl Typ { … }`, wie Clippy (freie Funktionen und Trait-Impls nicht)
                if r.merk.contains('t') && im_trait || r.merk.contains('i') && (im_trait || !im_impl) || besonders(r.name, &c, text) {
                    continue;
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
        if ptr_arg && !im_trait && (line.trim_start().starts_with("fn ") || line.contains(" fn ")) {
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
        if let Some(c) = RETURN.captures(code).filter(|c| needless_return && !im_text(c[1].len())) {
            let i = c[1].len();
            let next = lines[n + 1..].iter().find(|l| !l.trim().is_empty());
            let zu = next.filter(|l| l.trim() == "}" && indent(l) < i).map(|l| indent(l));
            let auf = zu.and_then(|z| lines[..n].iter().rev().find(|l| !l.trim().is_empty() && indent(l) == z));
            if auf.is_some_and(|l| l.contains("fn ") && l.trim_end().ends_with('{')) {
                if let Some(expr) = c.get(2).map(|e| e.as_str().to_owned()) {
                    add(i, code.trim_end().len(), "needless `return` statement", format!("remove `return`: `{expr}`"), Some(expr), true);
                } else {
                    // `return;` am Ende: ganze Zeile weg
                    out.push(meldung(path, (n, 0), (n + 1, 0), "needless `return` statement", "remove `return`".to_owned(), Some((String::new(), true))));
                }
            }
        }
    }
    mehrzeilig(path, &zeilen, lints, &mut out);
    #[cfg(neu)]
    crate::neu::stil(path, &zeilen, lints, &mut out);
    // folgt noch die Typ-Prüfung, erst danach: sonst verdrängt ein Kandidat, der dort wegfällt, eine echte Meldung
    #[cfg(neu)]
    if lints.typen_pruefen {
        return out;
    }
    eine_pro_stelle(&mut out);
    out
}

/// Eine Meldung pro Stelle: liegt eine ganz in einer früheren (genaueren) Meldung derselben Zeile, fällt sie weg
pub(crate) fn eine_pro_stelle(out: &mut Vec<crate::backend::Problem>) {
    let mut belegt: HashMap<(String, usize), Vec<std::ops::Range<usize>>> = HashMap::new();
    out.retain(|p| {
        if p.end != p.line {
            return true;
        }
        let zeile = belegt.entry((p.path.clone(), p.line)).or_default();
        let frei = !zeile.iter().any(|c| c.start <= p.cols.start && p.cols.end <= c.end);
        zeile.push(p.cols.clone());
        frei
    });
}

/// Regeln, die mehr als die Zeile brauchen: Ausnahmen nach Lint-Name
fn besonders(name: &str, c: &regex::Captures, text: &str) -> bool {
    match name {
        "new_without_default" => text.contains("Default"),
        "len_without_is_empty" => text.contains("fn is_empty"),
        // wie Clippy: nur, wenn die Zahl bis zur letzten geschriebenen Stelle wirklich die Konstante ist
        "approx_constant" => {
            use std::f64::consts::*;
            let lit = c[0].trim_start_matches(|z: char| !z.is_ascii_digit());
            let stellen = lit.split_once('.').map_or(0, |(_, n)| n.len()) as i32;
            let wert: f64 = lit.parse().unwrap_or(0.0);
            let konstanten = [PI, TAU, E, SQRT_2, FRAC_1_SQRT_2, LN_2, LN_10, LOG2_E, LOG10_E, FRAC_PI_2, FRAC_PI_4, FRAC_2_PI, FRAC_1_PI, LOG2_10, LOG10_2, FRAC_PI_3, FRAC_PI_6, FRAC_PI_8, FRAC_2_SQRT_PI];
            !konstanten.iter().any(|k| (wert - k).abs() <= 10f64.powi(-stellen).max(4.0 * f64::EPSILON))
        }
        "unused_import_braces" => c.get(2).is_some_and(|n| n.as_str() == "self"),
        "wildcard_imports" => c.get(1).is_some_and(|p| p.as_str().ends_with("super") || p.as_str().contains("prelude")),
        _ => false,
    }
}

/// Eine Stil-Meldung, mit Ersatz (Text, sicher?) oder nur als Hinweis. Spalten in Zeichen.
pub(crate) fn meldung(path: &str, von: (usize, usize), bis: (usize, usize), msg: &str, help: String, fix: Option<(String, bool)>) -> crate::backend::Problem {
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
        code: None,
    }
}

/// Regeln über mehrere Zeilen. Geht von rustfmt-Form aus (eine Anweisung pro Zeile, Blöcke eingerückt);
/// alles andere wird einfach nicht erkannt.
fn mehrzeilig(path: &str, zeilen: &[(&str, String, bool)], lints: &Lints, out: &mut Vec<crate::backend::Problem>) {
    static LET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\s*)let (?:mut )?(\w+) = (.+);\s*$").unwrap());
    static IF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*?)\bif ([^{]+) \{\s*$").unwrap());
    static WHILE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\s*)while let Some\((\w+)\) = ([A-Za-z_][\w.]*)\.next\(\) \{\s*$").unwrap());
    static NUR: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("^{AUSDRUCK}$")).unwrap());
    static TAUSCH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^let (\w+) = ([A-Za-z_][\w.]*);$").unwrap());
    static ZUW: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([A-Za-z_][\w.]*) = ([A-Za-z_][\w.]*);$").unwrap());
    static ZUW_BOOL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([A-Za-z_][\w.]*) = (true|false);$").unwrap());
    static VEC_NEU: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^let mut (\w+)(?:: Vec<[^=]*>)? = (?:Vec::new\(\)|vec!\[\]);$").unwrap());
    static DEFAULT_NEU: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^let mut (\w+)(?:: [^=]+)? = (?:[A-Z][\w:]*::default\(\)|Default::default\(\));$").unwrap());
    static FELD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\w+)\.\w+ = [^=]").unwrap());
    static SPAET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^let (mut )?(\w+)(: [^=;]+)?;$").unwrap());
    static LET_MATCH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^let (\w+) = match .+ \{$").unwrap());
    static ARM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:Some|Ok)\((\w+)\) => (\w+),$").unwrap());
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
    // einmal pro Datei nachsehen, nicht pro Zeile: `aktiv` prüft auch Version und Gegenteile
    const MEHRZEILIG: [(&str, char); 20] = [
        ("collapsible_else_if", 'p'), ("collapsible_if", 's'), ("field_reassign_with_default", 's'), ("if_not_else", 'p'), ("implicit_saturating_sub", 's'),
        ("let_and_return", 's'), ("manual_assert", 'p'), ("manual_let_else", 'p'), ("manual_swap", 's'), ("manual_while_let_some", 's'),
        ("needless_bool", 's'), ("needless_bool_assign", 's'), ("needless_continue", 'p'), ("needless_else", 's'), ("needless_late_init", 's'),
        ("question_mark", 's'), ("redundant_else", 'p'), ("single_match", 's'), ("vec_init_then_push", 's'), ("while_let_on_iterator", 's'),
    ];
    let schalter: [bool; 20] = MEHRZEILIG.map(|(n, g)| lints.aktiv(n, g));
    let an = |name: &str, g: char| {
        let i = MEHRZEILIG.iter().position(|&m| m == (name, g)).expect("Regel fehlt in MEHRZEILIG");
        schalter[i]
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
        if let (true, Some(c), Some(a), Some(b)) = (an("let_and_return", 's'), LET.captures(code), a, b) {
            let attribut = (0..n).rev().find(|&j| !tr(j).is_empty()).is_some_and(|j| tr(j).starts_with("#["));
            if maske.matches(';').count() == 1 && !maske.contains(" else ") && !attribut && tr(a) == &c[2] && tr(b).starts_with('}') {
                let expr = c[3].to_owned();
                out.push(meldung(path, (n, c[1].len()), (a, breite(a)), "returning the result of a `let` binding from a block", format!("return the expression directly: `{expr}`"), Some((expr, false))));
            }
        }
        // if c {  true  } else {  false  }
        if let (true, Some(c), Some(a), Some(b)) = (an("needless_bool", 's'), IF.captures(maske), a, b) {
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
        if let (true, Some(c), Some(j)) = (an("while_let_on_iterator", 's'), WHILE.captures(maske), ende(n)) {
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
        if an("collapsible_else_if", 'p') && t == "} else {" {
            // direkt die nächste Zeile; steht ein Kommentar dazwischen, lässt Clippy es auch so
            if let Some(a) = a.filter(|&a| a == n + 1 && tr(a).starts_with("if ") && tr(a).ends_with('{')) {
                if let Some(k) = ende(a).and_then(weiter).filter(|&k| tr(k) == "}") {
                    out.push(meldung(path, (n, ein(n)), (k, breite(k)), "this `else { if .. }` block can be collapsed", String::new(), None));
                }
            }
        }
        // if a {  if b { … }  }  (ohne else)
        if an("collapsible_if", 's') && t.starts_with("if ") && t.ends_with('{') && !t.contains("let ") {
            if let Some(a) = a.filter(|&a| a == n + 1 && tr(a).starts_with("if ") && tr(a).ends_with('{') && !tr(a).contains("let ")) {
                if let Some(j) = ende(a).filter(|&j| (a + 1..=j).filter(|&x| !tr(x).is_empty() && ein(x) == ein(a)).all(|x| x == j && tr(x) == "}")) {
                    if let Some(k) = weiter(j).filter(|&k| tr(k) == "}" && ein(k) == ein(n)) {
                        out.push(meldung(path, (n, ein(n)), (k, breite(k)), "this `if` statement can be collapsed", String::new(), None));
                    }
                }
            }
        }
        // match mit einem echten Fall und `_ => {}`
        if an("single_match", 's') && t.starts_with("match ") && t.ends_with(" {") {
            if let (Some(a), Some(j)) = (a, ende(n)) {
                let arme: Vec<&str> = (a..j).filter(|&x| ein(x) == ein(a) && tr(x).contains("=>")).map(tr).collect();
                let leer = ["_ => {}", "_ => {},", "_ => ()", "_ => (),", "None => {}", "None => {},", "None => ()", "None => (),"];
                let attribut = (a..j).any(|x| ein(x) == ein(a) && tr(x).starts_with("#["));
                if arme.len() == 2 && !attribut && arme.iter().any(|x| leer.contains(x)) && !arme.iter().any(|x| x.contains(" if ")) {
                    out.push(meldung(path, (n, ein(n)), (j, breite(j)), "you seem to be trying to use `match` for destructuring a single pattern. Consider using `if let`", String::new(), None));
                }
            }
        }
        let tc = code.trim();
        let trc = |j: usize| zeilen[j].0.trim();
        let a1 = a.filter(|&a| a == n + 1 && !zeilen[a].2); // direkt die nächste Zeile, kein Kommentar dazwischen, kein Makro-Code
        let hinweis = |von: usize, bis: usize, msg: &str| meldung(path, (von, ein(von)), (bis, breite(bis)), msg, String::new(), None);
        let ersatz = |von: usize, bis: usize, msg: &str, neu: String, sicher: bool| meldung(path, (von, ein(von)), (bis, breite(bis)), msg, format!("try: `{neu}`"), Some((neu, sicher)));
        // let t = a;  a = b;  b = t;
        if let (true, Some(c), Some(a)) = (an("manual_swap", 's'), TAUSCH.captures(tc), a1) {
            if let (Some(x), Some(y)) = (ZUW.captures(trc(a)), zeilen.get(a + 1).and_then(|z| ZUW.captures(z.0.trim()))) {
                if x[1] == c[2] && y[1] == x[2] && y[2] == c[1] {
                    out.push(ersatz(n, a + 1, "this looks like you are swapping `a` and `b` manually", format!("std::mem::swap(&mut {}, &mut {});", &x[1], &x[2]), false));
                }
            }
        }
        // if x.is_none() {  return None;  }
        if let (true, Some(x), Some(a), Some(b)) = (an("question_mark", 's'), tc.strip_prefix("if ").and_then(|r| r.strip_suffix(".is_none() {")), a1, b) {
            if NUR.is_match(x) && tr(a) == "return None;" && tr(b) == "}" {
                out.push(ersatz(n, b, "this block may be rewritten with the `?` operator", format!("{x}.as_ref()?;"), false));
            }
        }
        // if c {  panic!(…);  }
        if let (true, Some(cond), Some(a), Some(b)) = (an("manual_assert", 'p'), tc.strip_prefix("if ").and_then(|r| r.strip_suffix(" {")), a1, b) {
            let args = trc(a).strip_prefix("panic!(").and_then(|r| r.strip_suffix(");"));
            if let (Some(args), false, 1, "}") = (args, cond.starts_with("let "), maske.matches('{').count(), tr(b)) {
                let neu = if args.is_empty() { format!("assert!(!({cond}));") } else { format!("assert!(!({cond}), {args});") };
                out.push(ersatz(n, b, "only a `panic!` in `if`-then statement", neu, true));
            }
        }
        // } else {  }
        if an("needless_else", 's') && t == "} else {" && a1.is_some_and(|a| tr(a) == "}") {
            out.push(ersatz(n, n + 1, "this `else` branch is empty", "}".to_owned(), true));
        }
        // continue;  als letzte Anweisung einer Schleife
        if an("needless_continue", 'p') && t == "continue;" {
            if let Some(a) = a.filter(|&a| tr(a) == "}" && ein(a) < ein(n)) {
                let kopf = (0..n).rev().find(|&j| !tr(j).is_empty() && ein(j) <= ein(a));
                if kopf.is_some_and(|j| ein(j) == ein(a) && ["for ", "while ", "loop "].iter().any(|k| tr(j).starts_with(k)) && tr(j).ends_with('{')) {
                    out.push(hinweis(n, n, "this `continue` expression is redundant"));
                }
            }
        }
        // let mut v = Vec::new();  v.push(…);
        if let (true, Some(c), Some(a)) = (an("vec_init_then_push", 's'), VEC_NEU.captures(tc), a1) {
            if trc(a).starts_with(&format!("{}.push(", &c[1])) {
                out.push(hinweis(n, a, "calls to `push` immediately after creation"));
            }
        }
        // let mut x = T::default();  x.feld = …;
        if let (true, Some(c), Some(a)) = (an("field_reassign_with_default", 's'), DEFAULT_NEU.captures(tc), a1) {
            if FELD.captures(trc(a)).is_some_and(|f| f[1] == c[1]) {
                out.push(hinweis(n, a, "field assignment outside of initializer for an instance created with Default::default()"));
            }
        }
        // if x > 0 {  x -= 1;  }
        if let (true, Some(a), Some(b)) = (an("implicit_saturating_sub", 's'), a1, b) {
            let x = tc.strip_prefix("if ").and_then(|r| r.strip_suffix(" > 0 {").or_else(|| r.strip_suffix(" != 0 {")));
            if let Some(x) = x.filter(|x| NUR.is_match(x) && trc(a) == format!("{x} -= 1;") && tr(b) == "}") {
                out.push(ersatz(n, b, "manual arithmetic check found", format!("{x} = {x}.saturating_sub(1);"), false));
            }
        }
        // while !v.is_empty() {  let x = v.pop().unwrap();
        if let (true, Some(v), Some(a)) = (an("manual_while_let_some", 's'), tc.strip_prefix("while !").and_then(|r| r.strip_suffix(".is_empty() {")), a1) {
            if NUR.is_match(v) && trc(a).starts_with("let ") && trc(a).ends_with(&format!(" = {v}.pop().unwrap();")) {
                out.push(hinweis(n, a, "you seem to be trying to pop elements from a `Vec` in a loop"));
            }
        }
        // if … {  return …;  } else {   (nicht nach `else if`: dann läuft der Zweig davor ins else-lose Ende weiter)
        if an("redundant_else", 'p') && (t.starts_with("return") && t.ends_with(';') || t == "break;" || t == "continue;") && a1.is_some_and(|a| tr(a) == "} else {") && n > 0 && trc(n - 1).starts_with("if ") && trc(n - 1).ends_with('{') {
            out.push(hinweis(n + 1, n + 1, "redundant else block"));
        }
        // let x;  x = …;
        if let (true, Some(c), Some(a)) = (an("needless_late_init", 's'), SPAET.captures(tc), a1) {
            let name = &c[2];
            if let Some(wert) = trc(a).strip_prefix(&format!("{name} = ")).and_then(|r| r.strip_suffix(';')).filter(|w| ein(a) == ein(n) && !w.contains(name)) {
                let neu = format!("let {}{name}{} = {wert};", c.get(1).map_or("", |m| m.as_str()), c.get(3).map_or("", |m| m.as_str()));
                out.push(ersatz(n, a, "unneeded late initialization", neu, true));
            }
        }
        // if !c { … } else { … }
        if an("if_not_else", 'p') && t.starts_with("if !") && t.ends_with('{') && !t.contains("let ") {
            if let Some(j) = (n + 1..zeilen.len()).find(|&j| !tr(j).is_empty() && ein(j) <= ein(n)).filter(|&j| tr(j) == "} else {") {
                out.push(hinweis(n, j, "unnecessary boolean `not` operation"));
            }
        }
        // if c {  x = true;  } else {  x = false;  }
        if let (true, Some(cond), Some(a), Some(b)) = (an("needless_bool_assign", 's'), tc.strip_prefix("if ").and_then(|r| r.strip_suffix(" {")), a1, b) {
            let d = weiter(b);
            let e = d.and_then(weiter);
            if let (Some(x), Some(y), Some(e), false) = (ZUW_BOOL.captures(trc(a)), d.and_then(|d| ZUW_BOOL.captures(trc(d))), e, cond.starts_with("let ")) {
                if tr(b) == "} else {" && tr(e) == "}" && x[1] == y[1] && x[2] != y[2] && maske.matches('{').count() == 1 {
                    let c = if &x[2] == "true" { cond.to_owned() } else if NUR.is_match(cond) { format!("!{cond}") } else { format!("!({cond})") };
                    out.push(ersatz(n, e, "this if-then-else expression assigns a bool literal", format!("{} = {c};", &x[1]), true));
                }
            }
        }
        // let x = match y {  Some(v) => v,  None => return …,  };
        if let (true, Some(_), Some(a), Some(b)) = (an("manual_let_else", 'p'), LET_MATCH.captures(tc), a1, b) {
            let arm = ARM.captures(trc(a)).filter(|m| m[1] == m[2]);
            let raus = ["None => return", "Err(_) => return", "None => continue", "None => break", "Err(_) => continue", "Err(_) => break"];
            if arm.is_some() && raus.iter().any(|r| trc(b).starts_with(r)) && weiter(b).is_some_and(|k| tr(k) == "};") {
                out.push(hinweis(n, n, "this could be rewritten as `let...else`"));
            }
        }
    }
}

/// Eine Stil-Regel: Muster, Meldung wie bei Clippy, deutsch, Ersatz, Merkmale.
struct Regel {
    re: Regex,
    name: &'static str,
    /// 's' Standard (immer an), 'p' streng (wie clippy::pedantic), 'r' Einschränkung (wie clippy::restriction, nur einzeln)
    gruppe: char,
    en: &'static str,
    neu: &'static str,
    merk: &'static str,
    /// ab welcher Rust-Version der Vorschlag kompiliert (wie Clippys `msrv`)
    ab: (u32, u32),
}

/// Ab welcher Rust-Version es das gibt, was eine Regel vorschlägt. Clippy schweigt bei älterer `rust-version`, wir auch.
fn ab_version(name: &str, vorschlag: &str) -> (u32, u32) {
    const API: [(&str, (u32, u32)); 21] = [
        ("is_some_and", (1, 70)), ("is_ok_and", (1, 70)), ("is_none_or", (1, 82)), ("abs_diff", (1, 60)), ("div_ceil", (1, 73)),
        ("is_multiple_of", (1, 87)), ("midpoint", (1, 85)), ("::BITS", (1, 53)), (".copied()", (1, 36)), ("into_keys", (1, 54)),
        ("into_values", (1, 54)), ("split_once", (1, 52)), ("matches!", (1, 42)), ("repeat_n", (1, 82)), (".clamp(", (1, 50)),
        ("as_deref", (1, 40)), ("then_some", (1, 62)), ("unsigned_abs", (1, 51)), ("rem_euclid", (1, 38)), ("ilog", (1, 67)), ("TAU", (1, 47)),
    ];
    let nach_name = match name {
        "uninlined_format_args" => (1, 58),
        "legacy_numeric_constants" => (1, 43),
        "manual_range_contains" => (1, 35),
        "map_unwrap_or" => (1, 41),
        "manual_let_else" => (1, 65),
        "allow_attributes" | "allow_attributes_without_reason" => (1, 81), // `#[expect]` und `reason =` gibt es erst ab 1.81
        _ => (1, 0),
    };
    API.iter().filter(|(a, _)| vorschlag.contains(a)).map(|&(_, v)| v).fold(nach_name, Ord::max)
}

/// `@` im Muster = einfacher Ausdruck wie `liste`, `self.werte` oder `a.b()` (Gruppe 1).
/// Merkmale: "!" Treffer muss für sich stehen, "?" nicht sicher (nur Hinweis, kein --fix), "=23" Gruppe 2 und 3 gleich
/// (mehrfach möglich), ">12" Zahl in Gruppe 1 größer als in Gruppe 2, "e" dahinter bindet nichts mehr, "k" nur Hinweis,
/// "i" nur in einem eigenen `impl Typ { … }`, "f" sicher trotz Aufruf
/// ohne Ersatz, "t" nicht in Traits und `impl … for` (dort ist die Signatur vorgegeben), "p"/"r" Gruppe streng/Einschränkung.
/// Für alle `@`-Regeln gilt außerdem: bei `self` nie (oft steckt man gerade in `is_empty()` selbst, das gäbe eine
/// Endlos-Rekursion), und endet `@` mit einem Methodenaufruf, ist der Typ unbekannt, also nur Hinweis.
pub(crate) const AUSDRUCK: &str = r"([A-Za-z_][\w.]*(?:\(\))?)";
include!("regeln.rs");

static REGELN: LazyLock<Vec<Regel>> = LazyLock::new(|| {
    REGELN_ROH
        .iter()
        .map(|&(name, m, en, de, neu, merk)| {
            let gruppe = ['p', 'r', 'n'].into_iter().find(|&g| merk.contains(g)).unwrap_or('s');
            let ab = ab_version(name, &format!("{neu} {de}"));
            Regel { re: Regex::new(&m.replace('@', AUSDRUCK)).unwrap(), name, gruppe, en, neu, merk, ab }
        })
        .collect()
});
/// Alle Muster auf einmal: pro Zeile ein Durchlauf, danach nur die Regeln, die wirklich passen
static ALLE: LazyLock<regex::RegexSet> = LazyLock::new(|| {
    regex::RegexSetBuilder::new(REGELN.iter().map(|r| r.re.as_str())).size_limit(256 << 20).dfa_size_limit(64 << 20).build().unwrap()
});

/// Welche Regeln laufen. Wie bei Clippy: Standard immer, `pedantic` (streng) und Einschränkungen nur auf Wunsch,
/// über `[lints.clippy]` in der Cargo.toml oder `#![warn(clippy::…)]` in main.rs/lib.rs.
#[derive(Default, Clone)]
pub struct Lints {
    pub streng: bool,
    pub einschraenkung: bool,
    /// wie `clippy::nursery`: noch nicht ausgereift, nur auf Wunsch
    pub nursery: bool,
    /// `clippy::all = "allow"`: auch die Standard-Regeln nur noch einzeln
    pub ohne_standard: bool,
    pub an: std::collections::HashSet<String>,
    pub aus: std::collections::HashSet<String>,
    /// `rust-version` aus der Cargo.toml: neuere Vorschläge fallen weg
    pub rust_version: Option<(u32, u32)>,
    /// danach prüft `neu::projekt` die Typen: dann dürfen Regeln, die einen sicheren Typ brauchen, Kandidaten melden
    #[cfg(neu)]
    pub typen_pruefen: bool,
}

impl Lints {
    fn kann(&self, ab: (u32, u32)) -> bool {
        self.rust_version.is_none_or(|v| v >= ab)
    }

    /// Wie bei Clippy gibt es Paare, die sich widersprechen (`0u8` ↔ `0_u8`). Sind beide über die Gruppe an,
    /// schweigen beide, sonst tauscht `--fix` bei jedem Lauf hin und her. Wer eine davon einzeln anschaltet, bekommt die.
    pub(crate) fn aktiv(&self, name: &str, gruppe: char) -> bool {
        const GEGENTEILE: [(&str, &str); 2] = [("separated_literal_suffix", "unseparated_literal_suffix"), ("pub_with_shorthand", "pub_without_shorthand")];
        let partner = GEGENTEILE.iter().find_map(|&(a, b)| if a == name { Some(b) } else if b == name { Some(a) } else { None });
        self.grundsaetzlich(name, gruppe) && partner.is_none_or(|p| !self.grundsaetzlich(p, gruppe) || self.an.contains(name) && !self.an.contains(p))
    }

    fn grundsaetzlich(&self, name: &str, gruppe: char) -> bool {
        self.kann(ab_version(name, ""))
            && !self.aus.contains(name)
            && match gruppe {
                'p' => self.streng || self.an.contains(name),
                'r' => self.einschraenkung || self.an.contains(name),
                'n' => self.nursery || self.an.contains(name),
                _ => !self.ohne_standard || self.an.contains(name),
            }
    }

    fn setze(&mut self, name: &str, an: bool) {
        let name = name.trim().trim_start_matches("clippy::").replace('-', "_");
        match name.as_str() {
            "pedantic" => self.streng = an,
            "restriction" => self.einschraenkung = an,
            "nursery" => self.nursery = an,
            "all" => self.ohne_standard = !an,
            _ if an => {
                self.aus.remove(&name);
                self.an.insert(name);
            }
            _ => {
                self.an.remove(&name);
                self.aus.insert(name);
            }
        }
    }

    /// Liest `[lints.clippy]` / `[workspace.lints.clippy]` aus der Cargo.toml und `#![warn/deny/allow(clippy::…)]`
    /// aus src/main.rs und src/lib.rs.
    pub fn aus_projekt(root: &Path) -> Lints {
        let mut l = Lints::default();
        if let Ok(toml) = std::fs::read_to_string(root.join("Cargo.toml")) {
            let mut drin = false;
            for zeile in toml.lines().map(str::trim) {
                if zeile.starts_with('[') {
                    // auch `[lints.rust]`: manche Regeln sind inzwischen Teil von Rust selbst (`while_true`, `double_negations` …)
                    drin = ["[lints.clippy]", "[workspace.lints.clippy]", "[lints.rust]", "[workspace.lints.rust]"].contains(&zeile);
                } else if let Some(v) = zeile.strip_prefix("rust-version").and_then(|r| r.trim_start().strip_prefix('=')) {
                    let mut teile = v.trim().trim_matches('"').split('.').map(|z| z.parse::<u32>().ok());
                    if let (Some(Some(a)), Some(Some(b))) = (teile.next(), teile.next()) {
                        l.rust_version = Some((a, b));
                    }
                } else if let Some((name, wert)) = zeile.split_once('=').filter(|_| drin) {
                    l.setze(name.trim().trim_matches('"'), !wert.contains("allow"));
                }
            }
        }
        for datei in ["src/main.rs", "src/lib.rs"] {
            if let Ok(text) = std::fs::read_to_string(root.join(datei)) {
                l.attribute(&text);
            }
        }
        l
    }

    /// `#![warn(clippy::…)]`, `#![allow(clippy::…)]` … aus einem Quelltext übernehmen
    fn attribute(&mut self, text: &str) {
        // innere Attribute der Datei stehen ganz oben, vor dem ersten Code (nach Kommentaren und `//!`-Doku)
        let mut ende = 0;
        let mut im_attribut = false;
        let mut im_kommentar = false; // `/*! … */`-Doku: die Zeilen darin fangen nicht immer mit `*` an
        for zeile in text.split_inclusive('\n') {
            let t = zeile.trim();
            if im_kommentar || t.starts_with("/*") {
                im_kommentar = !t.contains("*/");
            } else if im_attribut || t.starts_with("#![") {
                im_attribut = !t.split("//").next().unwrap_or("").trim_end().ends_with(']');
            } else if !(t.is_empty() || t.starts_with("//") || t.starts_with("/*") || t.starts_with('*')) {
                break;
            }
            ende += zeile.len();
        }
        let text = &text[..ende];
        static ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#!\[(warn|deny|forbid|allow|expect)\(([^\]]*)\)\]").unwrap());
        for c in ATTR.captures_iter(text) {
            for name in c[2].split(',') {
                self.setze(name, &c[1] != "allow" && &c[1] != "expect");
            }
        }
    }
}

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

/// Gegenstück zu `deutsch`: die eigenen deutschen Tipps auf Englisch
pub fn englisch(text: &str) -> String {
    englisch::tipp(text)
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
            (r"^this looks like you are swapping `a` and `b` manually$", "Tauschen von Hand: `std::mem::swap(&mut a, &mut b)`"),
            (r"^this `continue` expression is redundant$", "`continue` am Ende der Schleife ist unnötig"),
            (r"^calls to `push` immediately after creation$", "Erst leer anlegen, dann `push`: gleich `vec![…]` schreiben"),
            (r"^field assignment outside of initializer for an instance created with Default::default\(\)$", "Erst `default()`, dann Felder setzen: besser `T { feld: …, ..Default::default() }`"),
            (r"^you seem to be trying to pop elements from a `Vec` in a loop$", "Kürzer: `while let Some(x) = v.pop()`"),
            (r"^redundant else block$", "`else` nach `return`/`break` ist unnötig: den Inhalt einfach danach schreiben"),
            (r"^unneeded late initialization$", "Erst `let x;`, dann `x = …`: gleich `let x = …;`"),
            (r"^this if-then-else expression assigns a bool literal$", "`if c { x = true } else { x = false }` ist einfach `x = c`"),
            (r"^this could be rewritten as `let\.\.\.else`$", "Kürzer: `let Some(x) = … else { return … };`"),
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
    let de = REGELN_ROH
        .iter()
        .find(|r| r.2 == msg)
        .map(|r| r.3.to_owned())
        .or_else(|| MUSTER.iter().find(|(re, _)| re.is_match(msg)).map(|(re, de)| re.replace(msg, *de).into_owned()));
    #[cfg(neu)]
    let de = de.or_else(|| crate::neu::deutsch(msg));
    de
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn test_wissen() -> Wissen {
        // eigener Ordner pro Test: parallele Tests würden sich die Dateien sonst halb überschreiben
        let name = std::thread::current().name().unwrap_or("x").replace("::", "_");
        let dir = std::env::temp_dir().join("syntax_analyse_test").join(name).join("_daten"); // Vault = Ordner darüber, pro Test eigener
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
        // Vault-Ordner liegt eine Ebene über _daten: hier ist das der Elternordner des Testordners
        std::fs::write(
            dir.join("index.json"),
            r#"{"notizen":{"t/E0382.md":{"art":"fehlercode","pfad":"E0382","kurz":"Wert nach dem Verschieben benutzt."},
                           "t/E0499.md":{"art":"fehlercode","pfad":"E0499","kurz":"Zweimal veränderbar geliehen."},
                           "t/Vec.md":{"art":"typ","pfad":"Vec","kurz":"Liste"}}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(dir.parent().unwrap().join("t")).unwrap();
        std::fs::write(dir.parent().unwrap().join("t/E0382.md"), "# E0382\n\n## Erklärung\n\nDer Wert wurde verschoben.\n\n## Wichtige Punkte\n\n- x\n").unwrap();
        Wissen::laden(&dir).unwrap()
    }

    #[test]
    fn crates_und_eigener_code() {
        let w = test_wissen();
        let text = |line: &str| w.zeile(line).into_iter().map(|h| format!("{}: {}", h.code, h.text)).collect::<Vec<_>>();
        let hat = |line: &str, teil: &str| assert!(text(line).iter().any(|t| t.contains(teil)), "{line}: {:?}", text(line));
        hat("#[tokio::main]", "async-Laufzeit");
        hat("tokio::spawn(async move { x().await });", "tokio::spawn: startet eine async-Aufgabe");
        hat("let mut shard = Shard::new(ShardId::ONE, token, intents);", "Discord-Gateway");
        hat("let intents = Intents::GUILDS | Intents::MESSAGE_CONTENT;", "Discord-Ereignisse");
        hat("#[derive(Serialize, Deserialize, Default)]", "#[derive(Deserialize)]");
        hat("#[serde(default)]", "#[serde]");
        hat("    pub counter: u32,", "Feld `counter` vom Typ `u32`");
        hat("        http: Http::new(&token),", "setzt das Feld `http`");
        hat("    modules::setup(&ctx);", "ruft `setup` aus `modules` auf");
        hat("    save_json(DATA_FILE, &data);", "ruft die Funktion `save_json` auf");
        hat("    entry.counter += 1;", "`entry.counter` zählt etwas dazu");
        hat("    \"GUILD_CREATE\" => {", "Fall `\"GUILD_CREATE\"` im match");
        hat("let Some(g) = cache.get(id) else { return };", "Muster `Some(…)`");
        hat("let v = vec.iter().find(|x| **x > 1);", ".find(): ");
        // Std bleibt vorne: bekannte Methode wird nicht zu "ruft die Methode … auf"
        assert!(!text("v.push(1);").iter().any(|t| t.contains("ruft die Methode")));
        assert!(!text("#[derive(Debug)]").iter().any(|t| t.contains("ruft die Funktion")), "Attribute sind keine Aufrufe");
        assert!(!text("if (a) { b }").iter().any(|t| t.contains("`if`")));
    }

    #[test]
    fn jeder_text_hat_englisch() {
        let alle = CRATES.iter().map(|c| c.1).chain(MAKROS.iter().map(|m| m.1)).chain(VERBEN.iter().chain(SCHLUESSELWOERTER).chain(VARIANTEN).map(|v| v.1));
        let fehlt: Vec<&str> = alle.filter(|t| englisch::en(t) == *t).collect();
        assert!(fehlt.is_empty(), "{fehlt:?}");
        // kein deutsches Wort in den englischen Erklärungen, auch nicht in den gebauten Sätzen
        let w = Wissen { englisch: true, ..Wissen::laden(Path::new("gibt-es-nicht-xyz")).unwrap_or_else(|_| test_wissen()) };
        let code = "use a::b;\npub fn f() {\nlet mut x = Vec::new();\nlet Some(y) = x else { return };\nx += 1; x -= 1; x *= 2; x /= 2;\nstruct S {\nn: u8,\nm: foo(),\nimpl S {\nx = 5;\n1 => 2,\nc::d(); C::new(); C::default(); e(); x.eigenes();\nfs::write(\"a.txt\", x)?;\nSelf { a }\nconst A: u8 = 1;\nmod m;";
        let hs: Vec<Hinweis> = code.lines().flat_map(|l| w.zeile(l)).collect();
        let text = hs.iter().map(|h| h.text.clone()).chain(w.block_aus(&hs)).collect::<Vec<_>>().join("\n");
        for wort in ["ruft", "legt", "holt", "gibt", "definiert", "Feld", "baut", "setzt", "erstellt", "Fall", "Pfad", "und", "Dieser", "zählt", "teilt", "schreibt", "wenn", "der", "die", "das"] {
            assert!(!Regex::new(&format!(r"\b{wort}\b")).unwrap().is_match(&text), "{wort}: {text}");
        }
        assert!(text.contains("creates the mutable variable `x`") && text.contains("This block "), "{text}");
    }

    #[test]
    fn jeder_tipp_hat_englisch() {
        let deutsch = Regex::new(r"[äöüÄÖÜß]|\b(statt|ist|sind|nehmen|besser|der|die|das|und|oder|mit|ohne|auf|gibt|wert|nicht|für|bei|einfach)\b").unwrap();
        #[cfg_attr(not(neu), allow(unused_mut))]
        let mut tipps: Vec<String> = REGELN_ROH.iter().map(|r| r.3.to_owned()).collect();
        #[cfg(neu)]
        tipps.extend(["push", "Push"].iter().flat_map(|n| crate::neu::hilfe(&format!("cannot find function `{n}` in this scope"))).chain(crate::neu::TYP_REGELN.iter().map(|r| r.4.to_owned())));
        let offen: Vec<_> = tipps.iter().filter(|t| englisch(t) == **t || deutsch.is_match(&englisch(t))).collect();
        assert!(offen.is_empty(), "{offen:#?}");
        assert_eq!(englisch("Kürzer: `a..b` statt `a..=b - 1`"), "Shorter: `a..b` instead of `a..=b - 1`");
        assert_eq!(englisch("mismatched types"), "mismatched types");
    }

    #[test]
    fn fehlercodes_aus_dem_vault() {
        let w = test_wissen();
        assert_eq!(w.fehlercode("E0382"), Some(("Wert nach dem Verschieben benutzt.", "Der Wert wurde verschoben.")));
        // Notiz-Datei fehlt: dann die Kurzfassung als Erklärung
        assert_eq!(w.fehlercode("E0499"), Some(("Zweimal veränderbar geliehen.", "Zweimal veränderbar geliehen.")));
        assert_eq!(w.fehlercode("Vec"), None, "nur Fehlercode-Notizen");
        assert_eq!(w.fehlercode("E9999"), None);
        assert!(!w.eingebaut, "Ordner da: der Ordner zählt");
    }

    #[test]
    fn eingebaute_datenbank_wenn_ordner_fehlt() {
        let w = Wissen::laden(Path::new("gibt-es-nicht-xyz"));
        if EIN_METHODEN.is_empty() {
            assert!(w.is_err(), "ohne Vault beim Bauen bleibt es beim Fehler");
        } else {
            let w = w.unwrap();
            assert!(w.eingebaut && w.methoden > 1000 && w.fehlercode("E0382").is_some());
        }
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
            ("let ok = c >= b'a' && c <= b'z';", "let ok = c.is_ascii_lowercase();"),
            ("let n = s.find(\"x\").is_some();", "let n = s.contains(\"x\");"),
            ("let t = format!(\"{}\", x);", "let t = x.to_string();"),
            (".filter(|n| if let &Thread(_) = n { true } else { false });", ".filter(|n| matches!(n, &Thread(_)));"), // str::find mit Text: contains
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
        for hinweis in ["if a.b == a.b {", "let f = x.expect(&format!(\"{} {}\", y, z));"] {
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
            "let t = format!(\"{} {}\", a, b);",        // zwei Platzhalter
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
        assert_eq!(p.iter().map(|p| (p.line, p.fixes[0].edits[0].text.as_str())).collect::<Vec<_>>(), [(1, "r\"y == None\""), (4, "q.is_none()"), (5, "s.is_empty()")]);
        // Funde aus 36.000 fremden Dateien: hier darf --fix nichts ändern
        for bleibt in [
            "fn is_empty(&self) -> bool { self.len() == 0 }",       // wäre Endlos-Rekursion
            "fn is_err(&self) -> bool { !self.is_ok() }",           // dito
            "if status == false.into() {",                          // kein bool-Literal
            "if result == false as Boolean {",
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
            "/*!\nDoku ohne Sternchen\n*/\n\n#![allow(clippy::len_zero)]\nfn f(v: &[u8]) -> bool { v.len() == 0 }",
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
            assert!(deutsch(r.2).is_some(), "keine Übersetzung: {}", r.2);
        }
        assert!(REGELN_ROH.len() >= 400, "{}", REGELN_ROH.len());
        // gleiche Meldung = gleicher deutscher Text, sonst zeigt die Übersetzung den Text einer anderen Regel
        let gruppe_klebt = Regex::new(r"\$\d+[A-Za-z_]").unwrap();
        for r in REGELN_ROH {
            assert_eq!(deutsch(r.2).as_deref(), Some(r.3), "{}: {}", r.0, r.2);
            // `$1abc` liest der Ersatz als Gruppe namens "1abc" (leer): dafür `${1}abc`
            assert!(!gruppe_klebt.is_match(r.4), "{}: {}", r.0, r.4);
        }
        let _ = &*ALLE; // alle Muster müssen zusammen bauen
        assert_eq!(deutsch("called `.nth(0)` on a `std::iter::Iterator`, when `.next()` is equivalent").unwrap(), "`.nth(0)` ist einfach `.next()`");
    }

    /// Meldet die Regel `name` (Streng/Einschränkung einzeln eingeschaltet) etwas in `text`?
    fn trifft(name: &str, text: &str) -> bool {
        let mut l = Lints::default();
        l.an.insert(name.to_owned());
        let ens: Vec<&str> = REGELN_ROH.iter().filter(|r| r.0 == name).map(|r| r.2).collect();
        stil_mit("a.rs", text, &l).iter().any(|p| ens.contains(&p.msg.as_str()))
    }

    #[test]
    fn jede_regel_hat_ein_beispiel() {
        #[rustfmt::skip]
        let beispiele = [
            ("len_zero", "let a = v.len() == 0;"), ("comparison_to_empty", "let a = s == \"\";"), ("manual_string_new", "let s = String::from(\"\");"),
            ("bool_comparison", "let a = x == true;"), ("needless_bool", "let a = if x { true } else { false };"), ("nonminimal_bool", "let a = !x.is_some();"),
            ("partialeq_to_none", "let a = x == None;"), ("redundant_pattern_matching", "if let Some(_) = x {"), ("unwrap_or_default", "let a = x.unwrap_or(Vec::new());"),
            ("ok_expect", "let a = x.ok().expect(\"m\");"), ("iter_nth_zero", "let a = it.nth(0);"), ("filter_next", "let a = it.filter(|x| f(x)).next();"),
            ("map_flatten", "let a = it.map(|x| f(x)).flatten();"), ("search_is_some", "let a = it.find(|x| f(x)).is_some();"), ("needless_collect", "let a = it.collect::<Vec<_>>().len();"),
            ("iter_count", "let a = v.iter().count();"), ("map_clone", "let a = v.iter().map(|x| x.clone());"), ("map_identity", "let a = it.map(|x| x);"),
            ("iter_skip_zero", "let a = it.skip(0);"), ("useless_format", "let a = format!(\"abc\");"), ("bytes_count_to_len", "let a = s.bytes().count();"),
            ("needless_as_bytes", "let a = s.as_bytes().len();"), ("trim_split_whitespace", "let a = s.trim().split_whitespace();"), ("chars_next_cmp", "let a = s.chars().next() == Some('a');"),
            ("chars_last_cmp", "let a = s.chars().last() == Some('a');"), ("single_char_add_str", "s.push_str(\"a\");"), ("redundant_clone", "let a = x.clone().clone();"),
            ("println_empty_string", "println!(\"\");"), ("print_with_newline", "print!(\"a\\n\");"), ("assign_op_pattern", "    i = i + 1;"),
            ("mem_replace_option_with_none", "let a = std::mem::replace(&mut x, None);"), ("mem_replace_with_default", "let a = std::mem::replace(&mut x, Vec::new());"),
            ("redundant_field_names", "let p = P { x: x, y };"), ("redundant_static_lifetimes", "const S: &'static str = \"a\";"), ("manual_range_contains", "let a = x >= 1 && x < 5;"),
            ("bool_assert_comparison", "assert_eq!(a, true);"), ("writeln_empty_string", "writeln!(f, \"\")?;"), ("is_digit_ascii_radix", "let a = c.is_digit(10);"),
            ("option_as_ref_deref", "let a = o.as_ref().map(String::as_str);"), ("filter_map_identity", "let a = it.filter_map(|x| x);"), ("flat_map_identity", "let a = it.flat_map(|x| x);"),
            ("eq_op", "let a = x == x;"), ("expect_fun_call", "let a = x.expect(&format!(\"m {}\", y));"), ("manual_contains", "let a = v.iter().any(|x| *x == y);"),
            ("unnecessary_map_or", "let a = o.map_or(false, |x| x > 1);"), ("redundant_closure", "let a = o.map(|x| Foo::new(x));"),
            ("identity_op", "let a = x + 0;"), ("erasing_op", "let a = x * 0;"), ("modulo_one", "let a = x % 1;"), ("int_plus_one", "let a = x >= y + 1;"),
            ("neg_multiply", "let a = x * -1;"), ("invalid_nan_comparisons", "let a = x == f64::NAN;"), ("zero_divided_by_zero", "let a = 0.0 / 0.0;"),
            ("legacy_numeric_constants", "let a = std::u32::MAX;"), ("approx_constant", "let a = 3.14;"), ("zero_ptr", "let p = 0 as *const u8;"),
            ("cmp_null", "let a = p == std::ptr::null();"), ("char_lit_as_u8", "let a = 'a' as u8;"), ("unnecessary_cast", "let a = 1 as u32;"),
            ("double_negations", "let a = --x;"), ("manual_bits", "let a = std::mem::size_of::<u32>() * 8;"), ("duration_subsec", "let a = d.subsec_nanos() / 1_000_000;"),
            ("implicit_saturating_sub", "let a = if x > 0 { x - 1 } else { 0 };"), ("manual_clamp", "let a = x.max(0).min(9);"), ("overly_complex_bool_expr", "let a = x && false;"),
            ("while_true", "while true {"), ("empty_loop", "loop {}"), ("needless_else", "if a { b() } else {}"),
            ("collapsible_else_if", "if a { b() } else { if c { d() } }"), ("if_same_then_else", "let a = if c { 1 } else { 1 };"),
            ("match_like_matches_macro", "let a = match x { E::A | E::B => true, _ => false };"), ("unnecessary_unwrap", "if x.is_some() { x.unwrap() }"),
            ("manual_unwrap_or", "let a = if let Some(v) = x { v } else { 0 };"), ("question_mark", "if x.is_none() { return None; }"),
            ("bind_instead_of_map", "let a = o.and_then(|x| Some(x + 1));"), ("option_map_or_none", "let a = o.map_or(None, f);"),
            ("unnecessary_lazy_evaluations", "let a = o.unwrap_or_else(|| 0);"), ("or_fun_call", "let a = o.unwrap_or(format!(\"x{}\", y));"),
            ("unnecessary_literal_unwrap", "let a = Some(1).unwrap();"), ("and_then_identity", "let a = o.and_then(|x| x);"),
            ("box_default", "let a = Box::new(Default::default());"), ("result_unit_err", "pub fn f(a: u8) -> Result<u8, ()> {"),
            ("iter_skip_next", "let a = v.iter().skip(2).next();"), ("iter_nth", "let a = v.iter().nth(2);"), ("double_ended_iterator_last", "let a = s.chars().last();"),
            ("manual_next_back", "let a = s.chars().rev().next();"), ("useless_conversion", "let a = s.chars().into_iter();"), ("into_iter_on_ref", "let a = (&v).into_iter();"),
            ("iter_cloned_collect", "let a = v.iter().cloned().collect::<Vec<_>>();"), ("suspicious_map", "let a = it.map(|x| x + 1).count();"),
            ("unnecessary_sort_by", "v.sort_by(|a, b| a.cmp(b));"), ("unnecessary_min_or_max", "let a = it.max_by(|a, b| a.cmp(b));"), ("unnecessary_fold", "let a = it.fold(0, |a, b| a + b);"),
            ("manual_str_repeat", "let a = std::iter::repeat(\"ab\").take(3).collect::<String>();"), ("manual_repeat_n", "let a = std::iter::repeat(x).take(3);"),
            ("lines_filter_map_ok", "let a = r.lines().flatten();"), ("option_filter_map", "let a = it.filter(|x| x.is_some()).map(|x| x.unwrap());"),
            ("result_filter_map", "let a = it.filter_map(Result::ok);"), ("iter_kv_map", "let a = m.iter().map(|(k, _)| k);"), ("for_kv_map", "for (k, _) in &m {"),
            ("unused_enumerate_index", "for (_, x) in v.iter().enumerate() {"), ("get_first", "let a = v.get(0);"), ("get_last_with_len", "let a = v.get(v.len() - 1);"),
            ("bytes_nth", "let a = s.bytes().nth(3);"), ("needless_splitn", "let a = s.splitn(2, ',').next();"), ("manual_split_once", "let a = s.splitn(2, ',').nth(1);"),
            ("to_digit_is_some", "let a = c.to_digit(10).is_some();"), ("manual_is_ascii_check", "let a = c >= 'a' && c <= 'z';"),
            ("manual_ignore_case_cmp", "let a = x.to_ascii_lowercase() == y.to_ascii_lowercase();"), ("cmp_owned", "let a = x.to_string() == \"a\";"),
            ("redundant_as_str", "let a = s.as_str().is_empty();"), ("unnecessary_to_owned", "let a = v.clone().len();"), ("drain_collect", "let a = v.drain(..).collect();"),
            ("extend_with_drain", "a.extend(b.drain(..));"), ("vec_resize_to_zero", "v.resize(0, 5);"), ("iterator_step_by_zero", "let a = (0..9).step_by(0);"),
            ("chunks_by_zero", "let a = v.chunks(0);"), ("reversed_empty_ranges", "for i in 9..0 {"), ("single_element_loop", "for x in [y] {"),
            ("for_loops_over_fallibles", "for x in Some(y) {"), ("print_literal", "println!(\"{}\", \"abc\");"), ("write_literal", "write!(f, \"{}\", \"abc\")?;"),
            ("write_with_newline", "write!(f, \"abc\\n\")?;"), ("uninlined_format_args", "println!(\"a {}\", name);"), ("format_in_format_args", "println!(\"{}\", format!(\"a{}\", b));"),
            ("to_string_in_format_args", "println!(\"{}\", x.to_string());"), ("manual_trim", "let a = s.trim_start().trim_end();"), ("excessive_precision", "let a = 0.123456789012345678;"),
            ("mixed_case_hex_literals", "let a = 0xAbCd;"), ("zero_prefixed_literal", "let a = 0123;"), ("box_collection", "struct A { v: Box<Vec<u8>> }"),
            ("vec_box", "struct A { v: Vec<Box<Foo>> }"), ("redundant_allocation", "struct A { v: Rc<Box<Foo>> }"), ("arc_with_non_send_sync", "let a = Arc::new(RefCell::new(1));"),
            ("let_underscore_lock", "let _ = m.lock();"), ("dropping_references", "drop(&x);"), ("forgetting_references", "std::mem::forget(&x);"), ("uninit_assumed_init", "let a = std::mem::uninitialized();"),
            ("dangling_pointers_from_temporaries", "let p = CString::new(\"a\").unwrap().as_ptr();"), ("deref_addrof", "let a = *&x;"),
            ("suspicious_open_options", "let f = OpenOptions::new().write(true).create(true).open(p);"), ("join_absolute_paths", "let p = Path::new(\"a\").join(\"/b\");"),
            ("from_over_into", "impl Into<B> for A {"), ("to_string_trait_impl", "impl ToString for A {"), ("should_implement_trait", "impl A {\n    pub fn next(&mut self) -> Option<u8> {\n        None\n    }\n}"),
            ("wrong_self_convention", "    fn into_x(&self) -> u8 {"), ("mut_from_ref", "    fn get(&self) -> &mut u8 {"), ("partialeq_ne_impl", "    fn ne(&self, other: &Self) -> bool {"),
            ("new_without_default", "    pub fn new() -> Self {"), ("len_without_is_empty", "    pub fn len(&self) -> usize {"), ("unused_unit", "fn f() -> () {"),
            ("let_unit_value", "let a = ();"), ("self_assignment", "    x = x;"), ("unused_import_braces", "use std::io::{Read};"),
            ("unexpected_cfgs", "#[cfg(linux)]"), ("deprecated_cfg_attr", "#[cfg_attr(rustfmt, rustfmt_skip)]"), ("assertions_on_constants", "assert!(false);"),
            // streng
            ("single_char_pattern", "let a = s.split(\",\");"), ("needless_raw_string_hashes", "let a = r#\"abc\"#;"), ("case_sensitive_file_extension_comparisons", "let a = p.ends_with(\".rs\");"),
            ("str_split_at_newline", "let a = s.trim().split('\\n');"), ("unnecessary_join", "let a = it.collect::<Vec<String>>().join(\"\");"), ("filter_map_next", "let a = it.filter_map(|x| f(x)).next();"),
            ("map_unwrap_or", "let a = o.map(|x| x + 1).unwrap_or(0);"), ("explicit_iter_loop", "for x in v.iter() {"), ("explicit_into_iter_loop", "for x in v.into_iter() {"),
            ("range_plus_one", "for i in 0..n + 1 {"), ("range_minus_one", "for i in 0..=n - 1 {"), ("unnested_or_patterns", "Some(1) | Some(2) => {}"),
            ("if_not_else", "let a = if !c { 1 } else { 2 };"), ("bool_to_int_with_if", "let a = if c { 1 } else { 0 };"), ("match_bool", "let a = match c { true => 1, false => 2 };"),
            ("manual_assert", "    if x { panic!(\"m\"); }"), ("default_trait_access", "let a: A = Default::default();"), ("from_iter_instead_of_collect", "let a = Vec::from_iter(it);"),
            ("inline_always", "#[inline(always)]"), ("macro_use_imports", "#[macro_use]"), ("should_panic_without_expect", "#[should_panic]"), ("ignore_without_reason", "#[ignore]"),
            ("wildcard_imports", "use std::io::*;"), ("linkedlist", "let a: LinkedList<u8> = x;"), ("option_option", "let a: Option<Option<u8>> = x;"), ("ref_option", "fn f(a: &Option<u8>) {}"),
            ("mut_mut", "fn f(a: &mut &mut u8) {}"), ("borrow_as_ptr", "let p = &x as *const u8;"), ("ptr_as_ptr", "let p = q as *const u8;"), ("empty_enums", "enum Leer {}"),
            ("explicit_deref_methods", "let a = x.deref();"), ("manual_instant_elapsed", "let a = Instant::now() - start;"), ("manual_is_power_of_two", "let a = x.count_ones() == 1;"),
            ("unreadable_literal", "let a = 1000000;"), ("assigning_clones", "    a = b.clone();"), ("needless_for_each", "v.iter().for_each(|x| f(x));"),
            ("naive_bytecount", "let n = v.iter().filter(|&&c| c == b'a').count();"), ("cast_lossless", "let a = x as f64;"),
            // Einschränkungen
            ("unwrap_used", "let a = x.unwrap();"), ("expect_used", "let a = x.expect(\"m\");"), ("panic", "panic!(\"m\");"), ("todo", "todo!()"), ("unimplemented", "unimplemented!()"),
            ("unreachable", "unreachable!()"), ("dbg_macro", "dbg!(x);"), ("print_stdout", "println!(\"a\");"), ("print_stderr", "eprintln!(\"a\");"), ("exit", "std::process::exit(1);"),
            ("mem_forget", "std::mem::forget(x);"), ("get_unwrap", "let a = v.get(1).unwrap();"), ("use_debug", "println!(\"{:?}\", a.b);"), ("wildcard_enum_match_arm", "    _ => 0,"),
            ("let_underscore_untyped", "let _ = f();"), ("str_to_string", "let a = \"x\".to_string();"), ("rc_buffer", "let a: Rc<String> = x;"), ("rc_mutex", "let a: Rc<Mutex<u8>> = x;"),
            ("mutex_atomic", "let a: Mutex<bool> = x;"), ("mutex_integer", "let a: Mutex<u32> = x;"), ("create_dir", "std::fs::create_dir(p)?;"), ("filetype_is_file", "let a = m.file_type().is_file();"),
            ("std_instead_of_core", "use std::fmt;"), ("try_err", "Err(e)?;"), ("format_push_string", "s.push_str(&format!(\"{}\", x));"), ("impl_trait_in_params", "fn f(a: impl Read) {}"),
            ("map_err_ignore", "let a = r.map_err(|_| E);"), ("missing_assert_message", "assert!(x);"), ("pub_use", "pub use a::b;"), ("question_mark_used", "let a = f()?;"),
            ("ref_patterns", "let ref a = x;"), ("separated_literal_suffix", "let a = 1_u32;"), ("unseparated_literal_suffix", "let a = 1u32;"), ("empty_structs_with_brackets", "struct A {}"),
            ("allow_attributes", "#[allow(dead_code)]"), ("allow_attributes_without_reason", "#[expect(dead_code)]"), ("big_endian_bytes", "let a = x.to_be_bytes();"),
            ("host_endian_bytes", "let a = x.to_ne_bytes();"), ("little_endian_bytes", "let a = x.to_le_bytes();"), ("needless_raw_strings", "let a = r\"abc\";"),
            ("unnecessary_self_imports", "use std::io::{self};"), ("unused_result_ok", "let _ = f().ok();"), ("if_then_some_else_none", "let a = if c { Some(1) } else { None };"),
            ("string_add", "let c = a + &b;"), ("verbose_file_reads", "f.read_to_string(&mut s)?;"), ("as_conversions", "let a = x as u8;"), ("single_char_lifetime_names", "fn f<'a>(x: &'a str) {}"),
            ("assertions_on_result_states", "assert!(r.is_ok());"), ("deref_by_slicing", "let a = &v[..];"), ("empty_drop", "impl Drop for A { fn drop(&mut self) {} }"),
            ("error_impl_error", "impl std::error::Error for Error {}"), ("min_ident_chars", "let a = 1;"), ("modulo_arithmetic", "let a = x % y;"), ("pub_with_shorthand", "pub(crate) fn f() {}"),
            ("pub_without_shorthand", "pub(in crate) fn f() {}"), ("string_lit_chars_any", "let a = \"ab\".chars().any(|c| c == x);"), ("suspicious_xor_used_as_pow", "let a = 2 ^ 3;"),
            ("cfg_not_test", "#[cfg(not(test))]"), ("map_with_unused_argument_over_ranges", "let a = (0..n).map(|_| f());"), ("field_scoped_visibility_modifiers", "    pub(crate) x: u8,"),
            ("absolute_paths", "let a = std::collections::hash_map::Entry::Vacant;"), ("indexing_slicing", "let a = v[1];"),
        ];
        let mut fehlt: Vec<&str> = REGELN_ROH.iter().map(|r| r.0).filter(|n| !beispiele.iter().any(|b| b.0 == *n)).collect();
        fehlt.dedup();
        assert!(fehlt.is_empty(), "ohne Beispiel: {fehlt:?}");
        let stumm: Vec<_> = beispiele.iter().filter(|(n, t)| !trifft(n, t)).collect();
        assert!(stumm.is_empty(), "meldet sich nicht: {stumm:#?}");
        // Streng, Nursery und Einschränkungen sind ohne Einstellung aus
        // wie im echten Clippy: `nonminimal_bool` ist pedantic, `search_is_some` nursery
        for (n, t) in [("unwrap_used", "let a = x.unwrap();"), ("explicit_iter_loop", "for x in v.iter() {"), ("nonminimal_bool", "let a = !x.is_none();"), ("search_is_some", "let a = v.iter().find(|x| f(x)).is_some();")] {
            assert!(!stil_mit("a.rs", t, &Lints::default()).iter().any(|p| REGELN_ROH.iter().any(|r| r.0 == n && r.2 == p.msg)), "{n} ist an");
        }
    }

    #[test]
    fn lints_aus_cargo_toml() {
        let dir = std::env::temp_dir().join(format!("syntax-lints-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"x\"\n\n[lints.clippy]\npedantic = { level = \"warn\", priority = -1 }\nunwrap-used = \"deny\"\nlen_zero = \"allow\"\n\n[lints.rust]\nunsafe_code = \"warn\"\n").unwrap();
        std::fs::write(dir.join("src/main.rs"), "#![warn(clippy::dbg_macro, clippy::todo)]\n#![allow(clippy::needless_return)]\nfn main() {}\n").unwrap();
        let l = Lints::aus_projekt(&dir);
        std::fs::remove_dir_all(&dir).ok();
        assert!(l.streng && !l.einschraenkung);
        for an in ["unwrap_used", "dbg_macro", "todo"] {
            assert!(l.aktiv(an, 'r'), "{an}");
        }
        assert!(!l.aktiv("len_zero", 's') && !l.aktiv("needless_return", 's') && !l.aktiv("panic", 'r'));
        assert!(stil_mit("a.rs", "let a = v.len() == 0;", &l).is_empty());
    }

    #[test]
    fn bool_vergleich_mit_aufruf() {
        for (alt, neu) in [
            ("println!(\"{}\", r.is_err() == true);", "println!(\"{}\", r.is_err());"),
            ("let a = st.starts_with(\"a\") == true;", "let a = st.starts_with(\"a\");"),
            ("if v.contains(&x) == false {", "if !v.contains(&x) {"),
            ("let a = std::fs::exists(p).unwrap() != true;", "let a = !std::fs::exists(p).unwrap();"),
        ] {
            let p = stil("a.rs", alt);
            let f = p.iter().flat_map(|p| &p.fixes).find(|f| f.sure).unwrap_or_else(|| panic!("{alt}: {:?}", p.iter().map(|p| (&p.msg, p.fixes.len())).collect::<Vec<_>>()));
            let e = &f.edits[0];
            assert_eq!(format!("{}{}{}", &alt[..e.col], e.text, &alt[e.end_col..]), neu);
        }
        // mitten in einer Kette oder hinter `&`: nicht anfassen
        assert!(!trifft("bool_comparison", "let a = x.f(1).g(2) + h == true;"));
        assert!(!trifft("bool_comparison", "let a = &f(x) == true;"));
    }

    #[test]
    fn ausgeschaltet_heisst_aus() {
        let leer = |text: &str, lints: &Lints| stil_mit("a.rs", text, lints).is_empty();
        let d = Lints::default();
        // `#![allow(clippy::…)]` oben in irgendeiner Datei, auch über mehrere Zeilen
        assert!(leer("#![allow(clippy::bool_assert_comparison)]\nfn t() {\n    assert_eq!(f(), true);\n}", &d));
        assert!(leer("#![allow(\n    clippy::needless_return,\n    clippy::ptr_arg\n)]\nfn f(v: &Vec<u8>) -> usize {\n    return v.len();\n}", &d));
        // die alten Sonderregeln hören auch auf `allow` aus der Cargo.toml
        let mut aus = Lints::default();
        for n in ["let_and_return", "needless_bool", "collapsible_if", "collapsible_else_if", "single_match", "while_let_on_iterator", "ptr_arg", "needless_return"] {
            aus.setze(n, false);
        }
        let alt = "fn f(s: &String) -> bool {\n    let x = 1;\n    x\n}\nfn g(a: bool) -> bool {\n    if a {\n        true\n    } else {\n        false\n    }\n}\nfn h() {\n    if a {\n        if b {\n            c();\n        }\n    }\n    match x {\n        Some(y) => f(y),\n        _ => {}\n    }\n    return;\n}";
        assert!(!leer(alt, &d));
        assert!(leer(alt, &aus), "{:?}", stil_mit("a.rs", alt, &aus).iter().map(|p| &p.msg).collect::<Vec<_>>());
        assert!(leer("//! Doku\n#![allow(clippy::len_zero)] // weil\n#![warn(missing_docs)]\nfn f() {\n    let a = v.len() == 0;\n}", &d));
        // widersprüchliche Paare: beide über `restriction` an heißt beide still, einzeln angeschaltet gewinnt
        let alle = Lints { einschraenkung: true, ..Default::default() };
        let suffix = |l: &Lints| stil_mit("a.rs", "let a = 0u8;\nlet b = 0_u8;", l).iter().filter(|p| p.msg.contains("suffix")).count();
        assert_eq!(suffix(&alle), 0);
        let mut eine = alle.clone();
        eine.setze("clippy::separated_literal_suffix", true);
        assert_eq!(suffix(&eine), 1);
        assert!(leer("#![allow(clippy::all)]\nfn f() -> bool {\n    let a = v.len() == 0;\n    a\n}", &d));
        assert!(!leer("#![allow(clippy::all)]\n#![warn(clippy::len_zero)]\nlet a = v.len() == 0;", &d));
        let p = stil("a.rs", "mod m {\n    #![allow(clippy::len_zero)]\n    fn f() {\n        let a = v.len() == 0;\n    }\n}\nlet b = w.len() == 0;");
        assert_eq!(p.iter().map(|p| p.line).collect::<Vec<_>>(), [6]);
        // rust-version: was es da noch nicht gab, wird nicht vorgeschlagen
        let alt = Lints { rust_version: Some((1, 63)), ..Default::default() };
        let neu = Lints { rust_version: Some((1, 90)), ..Default::default() };
        for text in ["let a = o.map_or(false, |x| x > 1);", "println!(\"{}\", x);"] {
            assert!(!leer(text, &d) && !leer(text, &neu), "{text}");
        }
        assert!(leer("let a = o.map_or(false, |x| x > 1);", &alt));
        assert!(!leer("let a = v.len() == 0;", &alt));
        let dir = std::env::temp_dir().join(format!("syntax-msrv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"x\"\nrust-version = \"1.56.1\"\n").unwrap();
        let l = Lints::aus_projekt(&dir);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(l.rust_version, Some((1, 56)));
        // im Rumpf von macro_rules! ist nichts echtes Rust
        assert!(leer("macro_rules! m {\n    ($c:expr) => {\n        if size_of::<usize>() > 2 {\n            if $c > 9 {\n                panic!();\n            }\n        }\n    };\n}", &d));
    }

    #[test]
    fn korpus_fallen() {
        // Fehlalarme aus 40.912 fremden Dateien, jeweils die Regel, die sich hier nicht melden darf
        for (name, text) in [
            ("reversed_empty_ranges", "-32768..=32767 => {"),
            ("reversed_empty_ranges", "debug_assert!((-4095..0).contains(&x));"),
            ("zero_prefixed_literal", "assert_eq!(dtoa(2.9802322387695312e-08), s);"),
            ("approx_constant", "assert_eq!(f_log(x), 0.693147179455250308807056);"),
            ("double_negations", ".arg(arg!(--model <PATH> \"pfad\"))"),
            ("let_underscore_lock", "let _ = self.trace.lock().insert(dump);"),
            ("dropping_references", "    fn drop(&mut self) {"),
            ("into_iter_on_ref", "let s = scan(&root).into_iter().collect();"),
            ("format_in_format_args", "add(format!(\"fn {n}\"), format!(\"Funktion {n}\"));"),
            ("manual_clamp", "let d = qx.max(qy).min(0.0);"),
            ("absolute_paths", "let s = \"std::a::b::c\";"),
            ("should_implement_trait", "pub fn from_str(text: &str) -> Option<Color> {"),
            ("should_implement_trait", "impl FromStr for A {\n    pub fn from_str(s: &str) -> Result<A, E> {\n        x()\n    }\n}"),
            ("wildcard_imports", "pub use selector::*;"),
            ("double_negations", "if a == \"--help\" {"),
            ("excessive_precision", "let x = -0.000000000000011582640453292664;"),
        ] {
            assert!(!trifft(name, text), "{name}: {text}");
        }
        assert!(!trifft("redundant_else", "if a {\n    x();\n} else if b {\n    return 1;\n} else {\n    y();\n}"));
        assert!(trifft("approx_constant", "let w = d * (3.141592654 / 180.0);"));
        // Umlaute und andere Schriften gehen durch den ASCII-Vorfilter und werden trotzdem gefunden
        assert!(trifft("len_zero", "let größe = wörter.len() == 0;"));
        assert!(trifft("useless_format", "let s = format!(\"뇔\");"));
        assert!(trifft("approx_constant", "const LN2: f64 = 0.6931471805599453;"));
    }

    #[test]
    fn neue_korrekturen() {
        let faelle = [
            ("let a = x + 0;", "let a = x;"),
            ("if n >= m + 1 {", "if n > m {"),
            ("let a = y * -1;", "let a = -y;"),
            ("if x == f64::NAN {", "if x.is_nan() {"),
            ("let m = std::u32::MAX;", "let m = u32::MAX;"),
            ("let m = i64::max_value();", "let m = i64::MAX;"),
            ("let b = 'a' as u8;", "let b = b'a';"),
            ("let a = true && ok;", "let a = ok;"),
            ("while true {", "loop {"),
            ("if a { b() } else {}", "if a { b() }"),
            ("if a { b() } else { if c { d() } }", "if a { b() } else if c { d() }"),
            ("let a = match x { Some(_) => true, None => false };", "let a = x.is_some();"),
            ("let a = match k { K::A | K::B => true, _ => false };", "let a = matches!(k, K::A | K::B);"),
            ("let a = o.and_then(|x| Some(x + 1));", "let a = o.map(|x| x + 1);"),
            ("let a = o.unwrap_or_else(|| 0);", "let a = o.unwrap_or(0);"),
            ("let a = c.then(|| \"ja\");", "let a = c.then_some(\"ja\");"),
            ("let a = o.unwrap_or(format!(\"x{}\", y));", "let a = o.unwrap_or_else(|| format!(\"x{}\", y));"),
            ("let a = r.ok().is_some();", "let a = r.is_ok();"),
            ("let a = Some(1).unwrap();", "let a = 1;"),
            ("let a = v.iter().skip(2).next();", "let a = v.iter().nth(2);"),
            ("let a = s.chars().rev().next();", "let a = s.chars().next_back();"),
            ("let a = s.chars().into_iter();", "let a = s.chars();"),
            ("v.sort_by(|a, b| a.cmp(b));", "v.sort();"),
            ("for l in r.lines().flatten() {", "for l in r.lines().map_while(Result::ok) {"),
            ("let a = o.map(|x| Some(x));", "let a = o.map(Some);"),
            ("let a = it.filter(|x| x.is_some()).map(|x| x.unwrap());", "let a = it.flatten();"),
            ("for (_, x) in v.iter().enumerate() {", "for x in v.iter() {"),
            ("let a = s.splitn(2, ',').next();", "let a = s.split(',').next();"),
            ("let a = s.find(':').is_some();", "let a = s.contains(':');"),
            ("let a = c.to_digit(10).is_some();", "let a = c.is_ascii_digit();"),
            ("let a = c >= 'A' && c <= 'Z';", "let a = c.is_ascii_uppercase();"),
            ("let a = ('0'..='9').contains(&c);", "let a = c.is_ascii_digit();"),
            ("let a = s.trim_start().trim_end();", "let a = s.trim();"),
            ("println!(\"{}\", \"abc\");", "println!(\"abc\");"),
            ("write!(f, \"abc\\n\")?;", "writeln!(f, \"abc\")?;"),
            ("println!(\"a {} b\", name);", "println!(\"a {name} b\");"),
            ("println!(\"{:?}\", liste);", "println!(\"{liste:?}\");"),
            ("writeln!(f, \"x = {}\", x)?;", "writeln!(f, \"x = {x}\")?;"),
            ("fn f() -> () {", "fn f() {"),
            ("#[cfg(linux)]", "#[cfg(target_os = \"linux\")]"),
            ("#[cfg(not(macos))]", "#[cfg(not(target_os = \"macos\"))]"),
            ("assert!(false, \"kaputt\");", "panic!(\"kaputt\");"),
            ("assert_ne!(a, true);", "assert!(!(a));"),
            ("let a = *&x;", "let a = x;"),
            ("let a = !true;", "let a = false;"),
        ];
        for (alt, neu) in faelle {
            assert_eq!(korrigiert(alt), neu, "{alt}");
        }
        // Fallen: darf nicht geändert werden
        for bleibt in [
            "let a = x + 0.5;",                  // keine Null
            "let a = b * x + 0;",                // davor bindet `*`, also unsicher
            "let a = 10 + x;",                   // 10, nicht 0
            "for x in [0; 5] {",                 // Array mit fünf Elementen
            "use std::io::{self};",              // self braucht die Klammern
            "let r = 1.5..3.0;",                 // Kommazahlen
            "println!(\"{}\", self.name);",      // Feld kann nicht in den Text
            "let a = x.max(y);",
            "let a = format!(\"{} {}\", a, b);",
        ] {
            assert_eq!(korrigiert(bleibt), bleibt, "darf nicht geändert werden");
        }
    }

    #[test]
    fn neue_mehrzeilige_regeln() {
        let alle = Lints { streng: true, ..Default::default() };
        let mit = |t: &str| {
            let p = stil_mit("a.rs", t, &alle);
            let e: Vec<_> = p.iter().filter_map(|p| p.fixes.first().filter(|f| f.sure)).map(|f| &f.edits[0]).collect();
            (p.iter().map(|p| p.msg.clone()).collect::<Vec<_>>(), crate::backend::apply_edits(t, &e))
        };
        let (m, _) = mit("fn f() {\n    let t = a;\n    a = b;\n    b = t;\n}");
        assert!(m.iter().any(|m| m.contains("swapping")), "{m:?}");
        let (_, neu) = mit("fn f() {\n    if x {\n        panic!(\"weg\");\n    }\n}");
        assert_eq!(neu, "fn f() {\n    assert!(!(x), \"weg\");\n}");
        let (_, neu) = mit("fn f() {\n    if a {\n        b();\n    } else {\n    }\n}");
        assert_eq!(neu, "fn f() {\n    if a {\n        b();\n    }\n}");
        let (_, neu) = mit("fn f() {\n    let x;\n    x = 5;\n}");
        assert_eq!(neu, "fn f() {\n    let x = 5;\n}");
        let (_, neu) = mit("fn f() {\n    if a > b {\n        gross = true;\n    } else {\n        gross = false;\n    }\n}");
        assert_eq!(neu, "fn f() {\n    gross = a > b;\n}");
        let (_, neu) = mit("fn f() {\n    tu();\n    return;\n}");
        assert_eq!(neu, "fn f() {\n    tu();\n}");
        for (text, teil) in [
            ("fn f() {\n    for x in v {\n        g(x);\n        continue;\n    }\n}", "continue"),
            ("fn f() {\n    let mut v = Vec::new();\n    v.push(1);\n}", "push"),
            ("fn f() {\n    let mut c = Conf::default();\n    c.name = n;\n}", "Default::default"),
            ("fn f() {\n    while !v.is_empty() {\n        let x = v.pop().unwrap();\n    }\n}", "pop"),
            ("fn f() {\n    if x {\n        return 1;\n    } else {\n        g();\n    }\n}", "redundant else"),
            ("fn f() {\n    if !x {\n        a();\n    } else {\n        b();\n    }\n}", "`not`"),
            ("fn f() {\n    let v = match o {\n        Some(v) => v,\n        None => return,\n    };\n}", "let...else"),
            ("fn f() -> Option<u8> {\n    if x.is_none() {\n        return None;\n    }\n    x\n}", "`?`"),
            ("fn f() {\n    if n > 0 {\n        n -= 1;\n    }\n}", "arithmetic"),
        ] {
            let (m, _) = mit(text);
            assert!(m.iter().any(|m| m.contains(teil)), "{teil}: {m:?}");
        }
        // Fallen
        for still in [
            "fn f() {\n    if a {\n        b();\n    } else {\n        // später\n    }\n}", // Kommentar im else
            "fn f() {\n    let t = a;\n    a = b;\n    b = c;\n}",                          // kein Tausch
            "fn f() {\n    let x;\n    if c {\n        x = 1;\n    }\n}",                   // nicht direkt danach
            "fn f() -> u8 {\n    for x in v {\n        if x {\n            continue;\n        }\n    }\n}",
        ] {
            let (m, _) = mit(still);
            assert!(m.is_empty(), "{still}: {m:?}");
        }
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
