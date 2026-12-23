//! Sprach-Plugins: Farben, Vorschläge, Einrücken, Starten und Fehlersuche für alles, was nicht Rust ist.
//! Ein Plugin ist eine JSON-Datei (Ordner `plugins/`) auf syntax-editor.app; geladen wird sie erst, wenn man sie haben will.
//! So bleibt die .exe klein, und neue Regeln brauchen kein Update von Syntax. Hier steht nur, was alle Sprachen gemeinsam haben.
use crate::backend::{self, Msg, Problem, Wake};
use crate::update;
use crate::Tok;
use eframe::egui::Color32;
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeSet, HashSet};
use std::io::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

/// Aufbau der Plugin-Dateien, den dieses Syntax versteht. Plugins mit höherer Nummer brauchen erst ein Update von Syntax.
const FORMAT: u64 = 1;

/// Was im Verzeichnis (`index.json`) und im Plugin selbst steht
#[derive(Clone)]
pub struct Kopf {
    pub name: String,
    info: [String; 2], // deutsch, englisch
    pub icon: String,
    pub farbe: Color32,
    pub version: u64,
    /// false: das Plugin ist für ein neueres Syntax gemacht
    pub passt: bool,
    endungen: Vec<String>,
}

pub struct Sprache {
    pub kopf: Kopf,
    datei: PathBuf,
    art: String,            // "html" und "css" brauchen eigene Farbregeln, sonst leer
    kommentar: String,      // bis Zeilenende, leer = gibt es nicht
    block: Option<(String, String)>,
    lang: Vec<(String, String)>, // Texte über mehrere Zeilen: (Anfang, Ende)
    kurz: String,           // Anführungszeichen für Texte in einer Zeile
    vorsilbe: String,       // Zeichen, die mit dem Wort dahinter ein Schlüsselwort sind: `@wraps`, `#include`
    wortzeichen: String,    // gehört außer Buchstaben, Ziffern und `_` zu Namen
    tiefer_nach: String,    // danach rückt Enter ein, zusätzlich zu offenen Klammern
    woerter: String,
    eingebaut: String,
    start: String,          // Befehl vor dem Dateinamen, leer = kein Start
    umgebung: Vec<String>,  // gibt es das im Projekt, startet es statt des ersten Worts von `start`
    /// Programm mit Argumenten: bekommt den Text der Datei und antwortet mit `[{"msg", "zeile", "von", "bis", "fehler"}]`
    pruefer: Vec<String>,
    meldungen: Vec<(Regex, String)>, // Meldung des Prüfers → Deutsch
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

fn texte(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().map(text).collect()
}

fn paar(v: &Value) -> Option<(String, String)> {
    let (a, b) = (v[0].as_str()?, v[1].as_str()?);
    (!a.is_empty() && !b.is_empty()).then(|| (a.to_owned(), b.to_owned()))
}

impl Kopf {
    fn aus(v: &Value) -> Option<Kopf> {
        let farbe = v["farbe"].as_str().and_then(|f| u32::from_str_radix(f.strip_prefix('#')?, 16).ok()).unwrap_or(0x80_8080);
        Some(Kopf {
            name: v["name"].as_str().filter(|n| !n.is_empty())?.to_owned(),
            info: [text(&v["info"]), text(&v["info_en"])],
            icon: text(&v["icon"]),
            farbe: crate::hex(farbe),
            version: v["version"].as_u64()?,
            passt: v["format"].as_u64()? <= FORMAT,
            endungen: texte(&v["endungen"]),
        })
    }

    pub fn info(&self) -> &str {
        &self.info[usize::from(crate::english())]
    }

    fn kann(&self, name: &str) -> bool {
        name.rsplit_once('.').is_some_and(|(_, e)| self.endungen.iter().any(|x| x == e))
    }
}

impl Sprache {
    pub fn zustaendig(&self, name: &str) -> bool {
        self.kopf.kann(name)
    }

    fn aus(inhalt: &str, datei: &Path) -> Option<Sprache> {
        let v: Value = serde_json::from_str(inhalt).ok()?;
        Some(Sprache {
            kopf: Kopf::aus(&v).filter(|k| k.passt)?,
            datei: datei.to_owned(),
            art: text(&v["art"]),
            kommentar: text(&v["kommentar"]),
            block: paar(&v["block"]),
            lang: v["lang"].as_array().into_iter().flatten().filter_map(paar).collect(),
            kurz: text(&v["kurz"]),
            vorsilbe: text(&v["vorsilbe"]),
            wortzeichen: text(&v["wortzeichen"]),
            tiefer_nach: text(&v["tiefer_nach"]),
            woerter: text(&v["woerter"]),
            eingebaut: text(&v["eingebaut"]),
            start: text(&v["start"]),
            umgebung: texte(&v["umgebung"]),
            pruefer: texte(&v["pruefer"]),
            meldungen: v["meldungen"].as_array().into_iter().flatten().filter_map(|m| Some((Regex::new(&format!("^(?:{})$", m[0].as_str()?)).ok()?, text(&m[1])))).collect(),
        })
    }
}

/// Installierte Plugins
static DA: RwLock<Vec<Arc<Sprache>>> = RwLock::new(Vec::new());

pub fn installiert() -> Vec<Arc<Sprache>> {
    DA.read().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Liest alle Plugins aus `dir`. Kaputte Dateien zählen als nicht installiert.
pub fn einlesen(dir: &Path) {
    let mut dateien: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    dateien.sort();
    let neu = dateien.iter().filter_map(|p| Sprache::aus(&std::fs::read_to_string(p).ok()?, p).map(Arc::new)).collect();
    *DA.write().unwrap_or_else(PoisonError::into_inner) = neu;
}

/// Installiertes Plugin für diese Datei
pub fn fuer(name: &str) -> Option<Arc<Sprache>> {
    DA.read().unwrap_or_else(PoisonError::into_inner).iter().find(|s| s.kopf.kann(name)).cloned()
}

/// Ein Plugin auf dem Server
#[derive(Clone)]
pub struct Angebot {
    pub kopf: Kopf,
    pub kb: u64,
    datei: String,
    sha256: String,
}

#[derive(Default)]
struct Stand {
    liste: Vec<Angebot>,
    sucht: bool,
    laedt: HashSet<String>,
    fehler: Option<String>,
}

/// Verzeichnis und laufende Downloads; Hintergrund-Threads schreiben hinein, die Oberfläche liest.
#[derive(Clone, Default)]
pub struct Laden(Arc<Mutex<Stand>>);

impl Laden {
    fn mit<R>(&self, tu: impl FnOnce(&mut Stand) -> R) -> R {
        tu(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn liste(&self) -> Vec<Angebot> {
        self.mit(|s| s.liste.clone())
    }

    pub fn sucht(&self) -> bool {
        self.mit(|s| s.sucht)
    }

    pub fn laedt(&self, name: &str) -> bool {
        self.mit(|s| s.laedt.contains(name))
    }

    pub fn fehler(&self) -> Option<String> {
        self.mit(|s| s.fehler.clone())
    }

    /// Plugin vom Server, das zu dieser Datei passt und noch fehlt
    pub fn fehlt(&self, name: &str) -> Option<Angebot> {
        if fuer(name).is_some() {
            return None;
        }
        self.mit(|s| s.liste.iter().find(|a| a.kopf.passt && a.kopf.kann(name)).cloned())
    }

    /// Holt das Verzeichnis im Hintergrund. `leise`: beim Start, ohne Internet kommt dann keine Fehlermeldung.
    pub fn suchen(&self, leise: bool, wake: Wake) {
        if self.mit(|s| std::mem::replace(&mut s.sucht, true)) {
            return;
        }
        let ich = self.clone();
        std::thread::spawn(move || {
            let neu = verzeichnis(&update::seite());
            ich.mit(|s| {
                s.sucht = false;
                match neu {
                    Ok(liste) => (s.liste, s.fehler) = (liste, None),
                    Err(e) if !leise => s.fehler = Some(e),
                    Err(_) => {}
                }
            });
            wake();
        });
    }

    /// Lädt ein Plugin nach `dir` und schaltet es ein; danach kommt `Msg::PluginDa`.
    pub fn holen(&self, a: Angebot, dir: PathBuf, tx: Sender<Msg>, wake: Wake) {
        if !self.mit(|s| s.laedt.insert(a.kopf.name.clone())) {
            return;
        }
        let ich = self.clone();
        std::thread::spawn(move || {
            let ergebnis = lade(&update::seite(), &a, &dir);
            einlesen(&dir);
            ich.mit(|s| {
                s.laedt.remove(&a.kopf.name);
                s.fehler = ergebnis.err();
            });
            let _ = tx.send(Msg::PluginDa);
            wake();
        });
    }

    pub fn entfernen(&self, s: &Sprache, dir: &Path) {
        let fehler = std::fs::remove_file(&s.datei).err().map(|e| e.to_string());
        self.mit(|st| st.fehler = fehler);
        einlesen(dir);
    }
}

fn verzeichnis(seite: &str) -> Result<Vec<Angebot>, String> {
    let text = update::curl(&["--max-time", "20", "--max-filesize", "1048576", &format!("{seite}/plugins/index.json")])?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("index.json: {e}"))?;
    let liste = v.as_array().ok_or("index.json ist unvollständig")?;
    Ok(liste.iter().filter_map(|v| {
        // der Name landet in Adresse und Pfad: nur ein einfacher Dateiname
        let datei = v["datei"].as_str().filter(|d| d.strip_suffix(".json").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')))?;
        let sha256 = v["sha256"].as_str().filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))?;
        Some(Angebot { kopf: Kopf::aus(v)?, kb: v["groesse"].as_u64()?.div_ceil(1024), datei: datei.to_owned(), sha256: sha256.to_ascii_lowercase() })
    }).collect())
}

fn lade(seite: &str, a: &Angebot, dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let (ziel, neu) = (dir.join(&a.datei), dir.join(format!("{}.neu", a.datei)));
    // Prüfsumme in der Adresse: der Zwischenspeicher von Cloudflare hat sonst noch die alte Fassung
    let url = format!("{seite}/plugins/{}?v={}", a.datei, a.sha256);
    let ergebnis = update::curl(&["--max-time", "300", "--max-filesize", "52428800", "-o", &neu.to_string_lossy(), &url]).and_then(|_| {
        if update::sha256(&neu)? != a.sha256 {
            return Err("die Prüfsumme passt nicht, das Plugin wurde nicht installiert".to_owned());
        }
        let inhalt = std::fs::read_to_string(&neu).map_err(|e| e.to_string())?;
        Sprache::aus(&inhalt, &ziel).ok_or("das Plugin ist kaputt oder braucht ein neueres Syntax")?;
        std::fs::rename(&neu, &ziel).map_err(|e| e.to_string())
    });
    if ergebnis.is_err() {
        let _ = std::fs::remove_file(&neu); // das alte Plugin bleibt, wie es war
    }
    ergebnis
}

fn wort_zeichen(s: &Sprache, z: char) -> bool {
    z.is_alphanumeric() || z == '_' || s.wortzeichen.contains(z)
}

fn enthaelt(liste: &str, wort: &str) -> bool {
    liste.split(' ').any(|w| w == wort)
}

/// Bis hinter `ende`; fehlt es, bis zum Schluss
fn bis(rest: &str, ab: usize, ende: &str) -> usize {
    rest[ab..].find(ende).map_or(rest.len(), |k| ab + k + ende.len())
}

/// Länge eines Textes ab dem Anführungszeichen: bis zum schließenden, sonst bis Zeilenende
fn text_laenge(rest: &str) -> usize {
    let zu = rest.chars().next();
    let mut esc = false;
    for (k, z) in rest.char_indices().skip(1) {
        match z {
            _ if esc => esc = false,
            '\\' => esc = true,
            '\n' => return k,
            _ if Some(z) == zu => return k + z.len_utf8(),
            _ => {}
        }
    }
    rest.len()
}

/// Zerlegt den ganzen Text lückenlos in farbige Stücke.
/// shortcut: JavaScript-Regex wie `/"/` gilt als Text bis Zeilenende, nur die Farbe ist dann falsch
pub fn zerlegen(s: &Sprache, text: &str) -> Vec<(Range<usize>, Tok)> {
    if s.art == "html" {
        return html(text);
    }
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(c) = text[i..].chars().next() {
        let rest = &text[i..];
        let wort_ende = |ab: usize| rest[ab..].find(|z| !wort_zeichen(s, z)).map_or(rest.len(), |k| ab + k);
        let (len, tok) = if let Some((auf, zu)) = s.block.as_ref().filter(|b| rest.starts_with(&b.0)) {
            (bis(rest, auf.len(), zu), Tok::Comment)
        } else if !s.kommentar.is_empty() && rest.starts_with(&s.kommentar) {
            (rest.find('\n').unwrap_or(rest.len()), Tok::Comment)
        } else if let Some((auf, zu)) = s.lang.iter().find(|l| rest.starts_with(&l.0)) {
            (bis(rest, auf.len(), zu), Tok::Str)
        } else if s.kurz.contains(c) {
            (text_laenge(rest), Tok::Str)
        } else if c.is_ascii_digit() || s.art == "css" && c == '#' && rest[1..].starts_with(|z: char| z.is_ascii_hexdigit()) {
            let ende = wort_ende(1);
            let komma = rest[ende..].strip_prefix('.').is_some_and(|r| r.starts_with(|z: char| z.is_ascii_digit()));
            (if komma { wort_ende(ende + 1) } else { ende }, Tok::Num)
        } else if s.vorsilbe.contains(c) && rest[1..].starts_with(char::is_alphabetic) {
            (wort_ende(1), Tok::Keyword)
        } else if wort_zeichen(s, c) && c != '-' {
            let ende = wort_ende(0);
            let wort = &rest[..ende];
            let tok = if enthaelt(&s.woerter, wort) {
                Tok::Keyword
            } else if rest[ende..].starts_with('(') || s.art == "css" && enthaelt(&s.eingebaut, wort) {
                Tok::Func
            } else if c.is_uppercase() || enthaelt(&s.eingebaut, wort) {
                Tok::Type
            } else {
                Tok::Ident
            };
            (ende, tok)
        } else {
            (c.len_utf8(), Tok::Plain)
        };
        out.push((i..i + len, tok));
        i += len;
    }
    out
}

fn html(text: &str) -> Vec<(Range<usize>, Tok)> {
    let mut out = Vec::new();
    let mut i = 0;
    let mut tag: Option<&str> = None; // Name des Tags, in dem wir gerade sind
    while let Some(c) = text[i..].chars().next() {
        let rest = &text[i..];
        let name_ende = |ab: usize| rest[ab..].find(|z: char| !z.is_alphanumeric() && z != '-' && z != '_' && z != ':').map_or(rest.len(), |k| ab + k);
        let (len, tok) = if rest.starts_with("<!--") {
            (bis(rest, 4, "-->"), Tok::Comment)
        } else if tag.is_none() {
            let ab = if rest.starts_with("</") || rest.starts_with("<!") { 2 } else { 1 };
            if c == '<' && rest[ab..].starts_with(char::is_alphabetic) {
                let ende = name_ende(ab);
                tag = Some(&rest[1..ende]);
                (ende, Tok::Keyword)
            } else {
                (rest[c.len_utf8()..].find('<').map_or(rest.len(), |k| k + c.len_utf8()), Tok::Plain)
            }
        } else if c == '>' {
            // <script> und <style>: der Inhalt bis zum schließenden Tag ist eine eigene Sprache
            let innen = match tag.take() {
                Some("script") => Some(("x.js", "</script")),
                Some("style") => Some(("x.css", "</style")),
                _ => None,
            };
            if let Some((sprache, ende)) = innen {
                out.push((i..i + 1, Tok::Keyword));
                let von = i + 1;
                let bis = text[von..].find(ende).map_or(text.len(), |k| von + k);
                match fuer(sprache) {
                    Some(s) => out.extend(zerlegen(&s, &text[von..bis]).into_iter().map(|(r, t)| (r.start + von..r.end + von, t))),
                    None => out.push((von..bis, Tok::Plain)), // Plugin nicht installiert
                }
                i = bis;
                continue;
            }
            (1, Tok::Keyword)
        } else if c == '"' || c == '\'' {
            (bis(rest, 1, &rest[..1]), Tok::Str)
        } else if c.is_alphabetic() {
            (name_ende(0), Tok::Type)
        } else {
            (c.len_utf8(), Tok::Plain)
        };
        out.push((i..i + len, tok));
        i += len;
    }
    out
}

/// Vorschläge für das Wort vor `b` (Byte): Schlüsselwörter, Eingebautes und Namen aus der Datei.
/// Gibt es das Wort so schon, kommt nichts: sonst würde Enter am Zeilenende einen anderen Namen einsetzen.
pub fn vorschlaege(s: &Sprache, text: &str, b: usize, max: usize) -> Vec<(String, String, bool)> {
    let anfang = text[..b].char_indices().rev().take_while(|(_, z)| wort_zeichen(s, *z)).last().map_or(b, |(i, _)| i);
    let wort = &text[anfang..b];
    if wort.chars().count() < 2 {
        return Vec::new();
    }
    let teile = zerlegen(s, text);
    let ist_wort = |t: Tok| matches!(t, Tok::Ident | Tok::Keyword | Tok::Type | Tok::Func);
    // nicht in Kommentaren, Texten und Zahlen
    if !teile.iter().any(|(r, t)| r.contains(&anfang) && ist_wort(*t)) {
        return Vec::new();
    }
    let namen: BTreeSet<&str> = teile.iter().filter(|(r, t)| ist_wort(*t) && !r.contains(&anfang)).map(|(r, _)| text[r.clone()].trim_start_matches(['<', '/', '!', '@', '#'])).collect();
    let feld = text[..anfang].ends_with('.');
    let mut out: Vec<(String, String, bool)> = Vec::new();
    // nach einem Punkt passen keine Schlüsselwörter
    let listen = if feld { [("", ""), ("", "")] } else { [(s.woerter.as_str(), "Schlüsselwort"), (s.eingebaut.as_str(), "eingebaut")] };
    if namen.contains(wort) || listen.iter().any(|(l, _)| enthaelt(l, wort)) {
        return Vec::new();
    }
    let alle = namen.iter().map(|n| (*n, "aus dieser Datei")).chain(listen.iter().flat_map(|(l, art)| l.split(' ').map(move |w| (w, *art))));
    for (n, art) in alle {
        if n.starts_with(wort) && !out.iter().any(|o| o.0 == n) {
            out.push((n.to_owned(), crate::tr(art).to_owned(), false));
        }
    }
    out.truncate(max);
    out
}

/// Enter: neue Zeile mit derselben Einrückung, nach einer offenen Klammer oder `:` (Python) eine Stufe tiefer.
/// Steht der Cursor zwischen `{` und `}`, rutscht die schließende Klammer in ihre eigene Zeile.
/// `von..bis` ist die Auswahl in Zeichen, zurück kommt der neue Cursor.
#[cfg_attr(not(neu), allow(dead_code))] // die Tastenabfrage steckt in den neu-Teilen
pub fn enter(s: &Sprache, text: &mut String, von: usize, bis: usize) -> usize {
    let byte = |c: usize| text.char_indices().nth(c).map_or(text.len(), |(i, _)| i);
    let (a, b) = (byte(von), byte(bis));
    let zeile = &text[text[..a].rfind('\n').map_or(0, |k| k + 1)..a];
    let rand: String = zeile.chars().take_while(|z| *z == ' ' || *z == '\t').collect();
    let stufe = if rand.contains('\t') { "\t" } else { "    " };
    // `:` oder Klammer in einem Kommentar zählt nicht
    let code: String = zerlegen(s, zeile).into_iter().filter(|(_, t)| *t != Tok::Comment).map(|(r, _)| &zeile[r]).collect();
    let letztes = code.trim_end().chars().next_back();
    let tiefer = matches!(letztes, Some('{' | '[' | '(')) || letztes.is_some_and(|z| s.tiefer_nach.contains(z));
    let klammer_zu = tiefer && matches!((letztes, text[b..].chars().next()), (Some('{'), Some('}')) | (Some('['), Some(']')) | (Some('('), Some(')')));
    let neu = format!("\n{rand}{}", if tiefer { stufe } else { "" });
    let cursor = von + neu.chars().count();
    let danach = if klammer_zu { format!("\n{rand}") } else { String::new() };
    text.replace_range(a..b, &format!("{neu}{danach}"));
    cursor
}

/// Tab: Leerzeichen bis zur nächsten Viererstelle, wie es in Python üblich ist. Ist die Zeile mit Tabs eingerückt, bleibt es ein Tab.
#[cfg_attr(not(neu), allow(dead_code))] // die Tastenabfrage steckt in den neu-Teilen
pub fn tab(text: &mut String, c: usize) -> usize {
    let a = text.char_indices().nth(c).map_or(text.len(), |(i, _)| i);
    let zeile = &text[text[..a].rfind('\n').map_or(0, |k| k + 1)..a];
    let neu = if zeile.starts_with('\t') { "\t".to_owned() } else { " ".repeat(4 - zeile.chars().count() % 4) };
    text.insert_str(a, &neu);
    c + neu.len()
}

/// Befehl, der `datei` startet. Python nimmt die virtuelle Umgebung des Projekts, wenn es eine gibt.
pub fn start(s: &Sprache, root: &Path, datei: &Path) -> Option<String> {
    let (programm, args) = s.start.split_once(' ').unwrap_or((&s.start, ""));
    if programm.is_empty() {
        return None;
    }
    let umgebung = datei.ancestors().skip(1).take_while(|d| d.starts_with(root)).flat_map(|d| s.umgebung.iter().map(move |u| d.join(u))).find(|p| p.is_file());
    let programm = umgebung.map_or(programm.to_owned(), |p| format!("\"{}\"", p.display()));
    Some(format!("{} \"{}\"", format!("{programm} {args}").trim_end(), datei.display()))
}

/// Lässt den Prüfer des Plugins im Hintergrund über eine Datei gehen, das Ergebnis kommt als `Msg::Plugin`.
/// Ohne Prüfer oder ohne die Sprache auf dem PC kommt nichts: lieber schweigen als raten.
/// shortcut: nimmt das installierte Python, nicht die venv: beim Öffnen eines fremden Ordners soll nichts daraus laufen
pub fn pruefen(name: &str, pfad: String, text: String, tx: Sender<Msg>, wake: Wake) {
    let Some(s) = fuer(name).filter(|s| !s.pruefer.is_empty()) else { return };
    std::thread::spawn(move || {
        if let Some(probleme) = fehler(&s, &pfad, &text) {
            let _ = tx.send(Msg::Plugin(pfad, text, probleme));
            wake();
        }
    });
}

/// None: es ließ sich nicht prüfen. Leer: alles gut.
fn fehler(s: &Sprache, pfad: &str, text: &str) -> Option<Vec<Problem>> {
    let (programm, args) = s.pruefer.split_first()?;
    let mut kind = backend::command(programm).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    // der Prüfer liest erst alles und antwortet dann: hier kann nichts aufeinander warten
    kind.stdin.take()?.write_all(text.as_bytes()).ok()?;
    let out = kind.wait_with_output().ok()?;
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    v.as_array()?.iter().map(|p| {
        let line = p["zeile"].as_u64()?.checked_sub(1)? as usize;
        Some(Problem {
            path: pfad.to_owned(),
            line,
            end: line,
            cols: p["von"].as_u64()? as usize..p["bis"].as_u64()? as usize,
            msg: p["msg"].as_str()?.to_owned(),
            help: Vec::new(),
            is_error: p["fehler"].as_bool()?,
            fixes: Vec::new(),
            code: None,
        })
    }).collect()
}

/// Meldung eines Prüfers auf Deutsch, None = unbekannt (dann bleibt es beim Original)
pub fn deutsch(msg: &str) -> Option<String> {
    let da = DA.read().unwrap_or_else(PoisonError::into_inner);
    let (re, neu) = da.iter().flat_map(|s| &s.meldungen).find(|(re, _)| re.is_match(msg))?;
    Some(re.replace(msg, neu).into_owned())
}

/// Die Plugins aus dem Projekt, damit die Tests ohne Internet laufen
#[cfg(test)]
pub fn fuer_tests() {
    static EINMAL: std::sync::Once = std::sync::Once::new();
    EINMAL.call_once(|| einlesen(&Path::new(env!("CARGO_MANIFEST_DIR")).join("plugins")));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprache(name: &str) -> Arc<Sprache> {
        fuer_tests();
        installiert().into_iter().find(|s| s.kopf.name == name).unwrap()
    }

    fn farben(name: &str, text: &str) -> Vec<(String, Tok)> {
        let teile = zerlegen(&sprache(name), text);
        assert_eq!(teile.iter().map(|(r, _)| &text[r.clone()]).collect::<String>(), text, "lückenlos");
        teile.into_iter().map(|(r, t)| (text[r].to_owned(), t)).collect()
    }

    #[test]
    fn farben_je_sprache() {
        for (name, text, stueck, tok) in [
            ("Python", "x = 1 # don't", "# don't", Tok::Comment),
            ("Python", "\"\"\"a\n'b\"\"\"\ndef f():", "\"\"\"a\n'b\"\"\"", Tok::Str),
            ("Python", "\"\"\"a\n'b\"\"\"\ndef f():", "def", Tok::Keyword),
            ("Python", "a = 'offen\nif x:", "if", Tok::Keyword),
            ("Python", "a = 'it\\'s' + b", "'it\\'s'", Tok::Str),
            ("Python", "@app.get\ndef ä(): pass", "@app", Tok::Keyword),
            ("JavaScript", "`a\n${b}` // ü", "`a\n${b}`", Tok::Str),
            ("JavaScript", "let $x = 1.5;", "1.5", Tok::Num),
            ("CSS", "a { background-color: #fff; }", "background-color", Tok::Func),
            ("CSS", "a { background-color: #fff; }", "#fff", Tok::Num),
            ("Lua", "--[[ a\nb ]] local x", "--[[ a\nb ]]", Tok::Comment),
            ("Lua", "-- a\nlocal x", "local", Tok::Keyword),
            ("C / C++", "#include <a.h>\nint x;", "#include", Tok::Keyword),
            ("HTML", "<p class=\"a\">don't</p>", "\"a\"", Tok::Str),
            ("HTML", "<script>if (a<b) { let c = 1 }</script><p>", "let", Tok::Keyword),
            ("HTML", "<script>if (a<b) { let c = 1 }</script><p>", "<p", Tok::Keyword),
        ] {
            assert!(farben(name, text).contains(&(stueck.to_owned(), tok)), "{name}: {text}");
        }
        // unfertiger Code: nichts stürzt ab, nichts geht verloren
        for s in installiert() {
            for text in ["\"", "'ä", "/*", "--[[", "\"\"\"", "<", "</", "<!", "<a b='", "<script>", "`ü", "#", "@", "\\", "1.", "ß"] {
                farben(&s.kopf.name, text);
            }
        }
    }

    #[test]
    fn plugin_dateien_sind_vollstaendig() {
        fuer_tests();
        let da = installiert();
        let dateien = std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("plugins")).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "json")).count();
        assert_eq!(da.len(), dateien, "jede Datei lässt sich lesen");
        let endungen: Vec<_> = da.iter().flat_map(|s| &s.kopf.endungen).collect();
        assert_eq!(endungen.iter().collect::<BTreeSet<_>>().len(), endungen.len(), "Endung doppelt");
        for s in &da {
            let v: Value = serde_json::from_str(&std::fs::read_to_string(&s.datei).unwrap()).unwrap();
            assert!(["info", "info_en", "icon", "farbe"].iter().all(|k| v[k].as_str().is_some_and(|t| !t.is_empty())), "{}", s.kopf.name);
            assert_eq!(v["meldungen"].as_array().map_or(0, Vec::len), s.meldungen.len(), "{}: kaputtes Muster", s.kopf.name);
        }
    }

    #[test]
    #[cfg(windows)]
    fn vom_server_laden() {
        let dir = std::env::temp_dir().join(format!("syntax-plugins-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let (server, ziel) = (dir.join("server/plugins"), dir.join("ziel"));
        std::fs::create_dir_all(&server).unwrap();
        let seite = format!("file:///{}", dir.join("server").to_string_lossy().replace('\\', "/"));
        assert!(verzeichnis(&seite).is_err(), "kein Verzeichnis");
        let plugin = |version: u32, format: u32| format!(r##"{{"format":{format},"version":{version},"name":"X","info":"a","info_en":"b","endungen":["x"],"farbe":"#102030"}}"##);
        let anbieten = |inhalt: &str, datei: &str, format: u32| {
            std::fs::write(server.join("x.json"), inhalt).unwrap();
            let sha = update::sha256(&server.join("x.json")).unwrap();
            let kopf = plugin(1, format);
            std::fs::write(server.join("index.json"), format!(r#"[{},"datei":"{datei}","groesse":1500,"sha256":"{sha}"}}]"#, kopf.trim_end_matches('}'))).unwrap();
            verzeichnis(&seite).unwrap()
        };
        assert!(anbieten("{}", "../x.json", 1).is_empty(), "Pfade im Dateinamen gibt es nicht");
        assert!(!anbieten("{}", "x.json", 2)[0].kopf.passt, "für ein neueres Syntax");
        let a = anbieten(&plugin(1, 1), "x.json", 1).remove(0);
        assert_eq!((a.kb, a.kopf.kann("a.x"), a.kopf.kann("x")), (2, true, false));
        lade(&seite, &a, &ziel).unwrap();
        assert_eq!(std::fs::read_to_string(ziel.join("x.json")).unwrap(), plugin(1, 1));
        // falsche Prüfsumme oder kaputte Datei: das alte Plugin bleibt
        std::fs::write(server.join("x.json"), plugin(2, 1)).unwrap();
        assert!(lade(&seite, &a, &ziel).is_err());
        let kaputt = anbieten("{", "x.json", 1).remove(0);
        assert!(lade(&seite, &kaputt, &ziel).is_err());
        assert_eq!(std::fs::read_to_string(ziel.join("x.json")).unwrap(), plugin(1, 1));
        assert_eq!(std::fs::read_dir(&ziel).unwrap().count(), 1, "keine halben Downloads");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn einruecken() {
        let tippen = |name: &str, text: &str| {
            let c = text.chars().position(|z| z == '|').unwrap();
            let mut t = text.replacen('|', "", 1);
            let c = enter(&sprache(name), &mut t, c, c);
            t.insert(t.char_indices().nth(c).map_or(t.len(), |(i, _)| i), '|');
            t
        };
        assert_eq!(tippen("Python", "def ä():|"), "def ä():\n    |");
        assert_eq!(tippen("Python", "    if x:  # so|\ny"), "    if x:  # so\n        |\ny");
        assert_eq!(tippen("Python", "    x = 1  # a:|"), "    x = 1  # a:\n    |");
        assert_eq!(tippen("Python", "\tif x:|"), "\tif x:\n\t\t|");
        assert_eq!(tippen("JavaScript", "  f() {|}"), "  f() {\n      |\n  }");
        assert_eq!(tippen("JavaScript", "a:|"), "a:\n|");
        let mut t = "ab".to_owned();
        assert_eq!((tab(&mut t, 2), t.as_str()), (4, "ab  "));
    }

    #[test]
    fn vorschlaege_aus_datei_und_sprache() {
        let v = |text: &str| vorschlaege(&sprache("Python"), text, text.len(), 8).into_iter().map(|v| v.0).collect::<Vec<_>>();
        assert_eq!(v("spieler_name = 1\nspi"), ["spieler_name"]);
        assert_eq!(v("whi"), ["while"]);
        assert!(v("name = 1\nnamen = 2\nname").is_empty(), "fertiges Wort: Enter soll eine neue Zeile machen");
        assert!(v("# whi").is_empty() && v("x = 'whi").is_empty() && v("w").is_empty());
        assert!(v("x.whi").is_empty(), "kein Schlüsselwort nach einem Punkt");
    }

    #[test]
    fn python_startet_in_der_venv() {
        let dir = std::env::temp_dir().join(format!("syntax-venv-{}", std::process::id()));
        let (py, datei) = (dir.join("venv/Scripts"), dir.join("src/a b.py"));
        let befehl = || start(&sprache("Python"), &dir, &datei).unwrap();
        assert!(befehl().starts_with("python -X utf8 -u \"") && befehl().ends_with("a b.py\""));
        std::fs::create_dir_all(&py).unwrap();
        std::fs::write(py.join("python.exe"), "").unwrap();
        assert!(befehl().starts_with('"') && befehl().contains("python.exe\" -X utf8 -u \""));
        assert!(start(&sprache("CSS"), &dir, &datei).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Braucht Python; ohne prüft Syntax nichts und der Test auch nicht
    #[test]
    fn python_syntaxfehler() {
        let python = sprache("Python");
        let Some(gut) = fehler(&python, "a.py", "print('ä')\n") else { return };
        assert!(gut.is_empty());
        let p = |text: &str| fehler(&python, "a.py", text).unwrap().remove(0);
        let klammer = p("x = 1\näö = (1, 2\n");
        assert_eq!((klammer.line, klammer.cols.start, deutsch(&klammer.msg).unwrap().as_str()), (1, 5, "`(` wird nie geschlossen"));
        for text in ["if x\n    y", "def f():\npass", "x = 'a", "  x = 1", "x = 1)", "return 1", "if x:\n        a\n    b", "a = [1 2]", "break"] {
            let p = p(text);
            assert!(deutsch(&p.msg).is_some(), "{}", p.msg);
        }
    }
}
